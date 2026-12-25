use super::*;
use std::ffi::OsStr;
use std::os::unix::fs::PermissionsExt;

#[test]
fn open_existing_never_creates_or_repairs() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("absent");
    assert!(BdbHandle::open(&path, false).is_err());
    assert!(!path.exists());
    let malformed = root.path().join("foreign");
    std::fs::write(&malformed, b"unrelated data").unwrap();
    assert!(BdbHandle::open(&malformed, false).is_err());
    assert_eq!(std::fs::read(&malformed).unwrap(), b"unrelated data");
    assert!(matches!(
        BdbHandle::open(Path::new(OsStr::from_bytes(b"bad\0name")), true),
        Err(BdbError::InvalidPath)
    ));
}

#[test]
fn missing_keys_and_empty_cursor_are_distinct_from_database_errors() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("empty");
    let db = BdbHandle::open(&path, true).unwrap();
    assert_eq!(path.metadata().unwrap().permissions().mode() & 0o077, 0);
    assert!(matches!(db.get(b"missing"), Err(BdbError::NotFound)));
    assert!(matches!(db.delete(b"missing"), Err(BdbError::NotFound)));
    assert!(matches!(check(libc::EIO), Err(BdbError::DbCode(libc::EIO))));
    assert!(db.read_all().unwrap().is_empty());
    assert_eq!(db.last_key().unwrap(), None);
    assert_eq!(db.pop_first().unwrap(), None);
}

#[test]
fn reopened_tree_updates_existing_binary_records_and_pops_in_key_order() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join(OsStr::from_bytes(b"queue\xff"));
    {
        let db = BdbHandle::open(&path, true).unwrap();
        db.put(b"z", b"last").unwrap();
        db.put(b"a\0", b"replace").unwrap();
        db.put(b"mid", b"").unwrap();
    }
    {
        let db = BdbHandle::open(&path, false).unwrap();
        assert_eq!(db.get(b"mid").unwrap(), b"");
        db.put(b"a\0", b"a\0b").unwrap();
        db.put(b"extra", b"removed").unwrap();
        db.delete(b"extra").unwrap();
        assert_eq!(
            db.read_all().unwrap(),
            vec![
                (b"a\0".to_vec(), b"a\0b".to_vec()),
                (b"mid".to_vec(), Vec::new()),
                (b"z".to_vec(), b"last".to_vec()),
            ]
        );
        assert_eq!(db.last_key().unwrap(), Some(b"z".to_vec()));
        assert_eq!(db.pop_first().unwrap(), Some(b"a\0b".to_vec()));
    }
    let db = BdbHandle::open(&path, false).unwrap();
    assert_eq!(db.pop_first().unwrap(), Some(Vec::new()));
    assert_eq!(db.pop_first().unwrap(), Some(b"last".to_vec()));
    assert!(db.read_all().unwrap().is_empty());
    assert_eq!(db.last_key().unwrap(), None);
}

#[test]
fn empty_values_never_form_a_slice_from_null_and_lengths_never_wrap() {
    let mut data = Buffer::default();
    assert!(data.copy().unwrap().is_empty());
    data.size = 1;
    assert!(matches!(data.copy(), Err(BdbError::InvalidLength)));
    assert_eq!(length(u32::MAX as usize).unwrap(), u32::MAX);
    #[cfg(target_pointer_width = "64")]
    assert!(matches!(
        length(u32::MAX as usize + 1),
        Err(BdbError::InvalidLength)
    ));
}

#[test]
fn shared_tree_serializes_production_and_competing_fifo_pops() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("shared");
    let db = std::sync::Arc::new(BdbHandle::open(&path, true).unwrap());
    let gate = std::sync::Arc::new(std::sync::Barrier::new(4));
    let writes = (0..4u32)
        .map(|worker| {
            let db = db.clone();
            let gate = gate.clone();
            std::thread::spawn(move || {
                gate.wait();
                for n in 0..12 {
                    let bytes = (worker * 12 + n).to_be_bytes();
                    db.put(&bytes, &bytes).unwrap();
                    assert_eq!(db.get(&bytes).unwrap(), bytes);
                }
            })
        })
        .collect::<Vec<_>>();
    for task in writes {
        task.join().unwrap();
    }
    let readers = (0..4)
        .map(|_| {
            let db = db.clone();
            let gate = gate.clone();
            std::thread::spawn(move || {
                gate.wait();
                let mut entries = Vec::new();
                while let Some(data) = db.pop_first().unwrap() {
                    entries.push(u32::from_be_bytes(data.try_into().unwrap()));
                }
                assert!(entries.windows(2).all(|items| items[0] < items[1]));
                entries
            })
        })
        .collect::<Vec<_>>();
    let mut observed = readers
        .into_iter()
        .flat_map(|task| task.join().unwrap())
        .collect::<Vec<_>>();
    observed.sort_unstable();
    assert_eq!(observed, (0..48).collect::<Vec<_>>());
    drop(db);
    assert!(
        BdbHandle::open(&path, false)
            .unwrap()
            .read_all()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn multiple_openers_observe_updates_and_deletes_and_release_exclusion_on_last_close() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("records");
    let alias = root.path().join("alias");
    let first = BdbHandle::open(&path, true).unwrap();
    first.put(b"original", b"before").unwrap();
    assert!(BdbHandle::open(&path, true).is_err());
    std::fs::hard_link(&path, &alias).unwrap();
    let next = BdbHandle::open(&alias, false).unwrap();
    assert_eq!(next.get(b"original").unwrap(), b"before");
    first.delete(b"original").unwrap();
    assert!(matches!(next.get(b"original"), Err(BdbError::NotFound)));
    next.put(b"replacement", b"after").unwrap();
    assert_eq!(first.get(b"replacement").unwrap(), b"after");
    drop(next);
    let independent = std::fs::File::open(&path).unwrap();
    assert!(matches!(
        independent.try_lock(),
        Err(std::fs::TryLockError::WouldBlock)
    ));
    drop(first);
    independent.try_lock().unwrap();
    assert!(matches!(
        BdbHandle::open(&path, false),
        Err(BdbError::Owner)
    ));
    drop(independent);
    let reopened = BdbHandle::open(&path, false).unwrap();
    assert_eq!(
        reopened.read_all().unwrap(),
        vec![(b"replacement".to_vec(), b"after".to_vec())]
    );
}

#[test]
fn opening_a_read_only_tree_cannot_turn_a_read_into_a_write() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("records");
    let db = BdbHandle::open(&path, true).unwrap();
    db.put(b"k", b"value").unwrap();
    drop(db);
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o400)).unwrap();
    let locked = BdbHandle::open(&path, false).unwrap();
    assert_eq!(locked.get(b"k").unwrap(), b"value");
    if std::fs::OpenOptions::new().write(true).open(&path).is_err() {
        assert!(locked.pop_first().is_err());
        assert!(locked.put(b"k", b"replacement").is_err());
        assert_eq!(locked.get(b"k").unwrap(), b"value");
    }
}

#[test]
fn unwinding_an_operation_prevents_unverified_reuse() {
    let root = tempfile::tempdir().unwrap();
    let db = BdbHandle::open(&root.path().join("uncertain"), true).unwrap();
    assert!(
        std::panic::catch_unwind(|| {
            let _exclusive = db.lock().unwrap();
            panic!("simulated exit while a cursor can be owned");
        })
        .is_err()
    );
    assert!(matches!(db.get(b"k"), Err(BdbError::Poisoned)));
    assert!(matches!(db.put(b"k", b"v"), Err(BdbError::Poisoned)));
}
