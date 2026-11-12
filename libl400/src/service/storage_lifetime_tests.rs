//! Real Service/Session and global sled-cache owners in new disposable roots.
use super::*;
use crate::storage::{open_sled_db, with_runtime_lifetime};
mod handles;

struct Fixture {
    outer: tempfile::TempDir,
    service: Option<Service>,
    session: Option<Session>,
    root: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let outer = tempfile::tempdir().unwrap();
        let root = outer.path().join("root");
        private_directory(&root).unwrap();
        let service = Service::bind(&root, &outer.path().join("s")).unwrap();
        let (channel, _peer) = UnixStream::pair().unwrap();
        let session = Session::create_with_lifetime(
            &root,
            peer_credentials(&channel).unwrap(),
            None,
            service.lifetime_owner.lease().unwrap(),
        )
        .unwrap();
        Self {
            outer,
            root,
            service: Some(service),
            session: Some(session),
        }
    }
    fn lease(&self) -> lifetime::Lease {
        self.session.as_ref().unwrap().lifetime.clone()
    }
    fn path(&self) -> PathBuf {
        self.session.as_ref().unwrap().context.qtemp.join("STORE")
    }
    fn open(&self) -> crate::storage::SledDb {
        with_runtime_lifetime(&self.lease(), || open_sled_db(&self.path()))
            .unwrap()
            .unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.session.take();
        self.service.take();
        // Explicit local cache teardown only after each test has dropped its Db.
        // This is not runtime namespace retirement or complete-reference evidence.
        crate::storage::close_sled_under(&self.root).unwrap();
    }
}
fn request(command: &str, raw: &str) -> Request {
    Request {
        version: PROTOCOL_VERSION,
        command: command.into(),
        arguments: crate::cl::tokenize(raw).unwrap(),
        structured: true,
    }
}

#[test]
fn actual_session_command_binds_real_pf_cache_to_original_owner() {
    let mut f = Fixture::new();
    let response = f
        .session
        .as_mut()
        .unwrap()
        .execute(request("CRTPF", "FILE(QTEMP/ROWS) RCDLEN(32)"));
    assert_eq!(response.code, "CPF0000", "{response:?}");
    let path = f.session.as_ref().unwrap().context.qtemp.join("ROWS");
    assert!(
        open_sled_db(&path).is_err(),
        "bound cache cannot be adopted without original scope"
    );
    let db = with_runtime_lifetime(&f.lease(), || open_sled_db(&path))
        .unwrap()
        .unwrap();
    assert!(
        db.tree_names()
            .unwrap()
            .iter()
            .any(|n| n.as_ref() == b"PF_MEMBER")
    );
}

#[test]
fn actual_cache_survives_session_and_retains_lock_after_owner_closes() {
    let mut f = Fixture::new();
    let path = f.path();
    let db = f.open();
    db.insert(b"before", b"retained").unwrap();
    drop(db);
    f.session.take();
    f.service.take();
    assert_eq!(
        lock_catalog_root(&f.root).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    assert!(open_sled_db(&path).is_err());
    crate::storage::close_sled_under(&f.root).unwrap();
    assert!(lock_catalog_root(&f.root).is_ok());
    let reopened = open_sled_db(&path).unwrap();
    assert_eq!(
        reopened.get(b"before").unwrap().as_deref(),
        Some(&b"retained"[..])
    );
}

#[test]
fn raw_cache_entry_cannot_be_adopted_by_an_original_lease() {
    let f = Fixture::new();
    let path = f.path();
    let raw = open_sled_db(&path).unwrap();
    raw.insert(b"original", b"unaltered").unwrap();
    assert!(
        with_runtime_lifetime(&f.lease(), || open_sled_db(&path))
            .unwrap()
            .is_err()
    );
    assert_eq!(
        raw.get(b"original").unwrap().as_deref(),
        Some(&b"unaltered"[..])
    );
}

#[test]
fn bound_cache_refuses_scope_absence_without_replacing_backend() {
    let f = Fixture::new();
    let db = f.open();
    db.insert(b"one", b"same").unwrap();
    assert!(open_sled_db(&f.path()).is_err());
    let second = f.open();
    assert_eq!(second.get(b"one").unwrap().as_deref(), Some(&b"same"[..]));
}

#[test]
fn foreign_root_refuses_open_without_creating_storage() {
    let f = Fixture::new();
    let foreign = Fixture::new();
    assert!(
        with_runtime_lifetime(&f.lease(), || open_sled_db(&foreign.path()))
            .unwrap()
            .is_err()
    );
    assert!(!foreign.path().exists());
}

#[test]
fn cancellation_refuses_scope_without_creating_entry_or_revoking_owner() {
    let f = Fixture::new();
    crate::cancellation::scope(Arc::new(AtomicBool::new(true)), || {
        assert!(with_runtime_lifetime(&f.lease(), || open_sled_db(&f.path())).is_err());
    });
    assert!(!f.path().exists());
    drop(f.open());
}

#[test]
fn cloned_issued_lease_crosses_thread_without_deriving_authority() {
    let f = Fixture::new();
    let lease = f.lease();
    let path = f.path();
    std::thread::spawn(move || {
        with_runtime_lifetime(&lease, || {
            open_sled_db(&path)
                .unwrap()
                .insert(b"thread", b"owned")
                .unwrap();
        })
        .unwrap()
    })
    .join()
    .unwrap();
    assert_eq!(
        f.open().get(b"thread").unwrap().as_deref(),
        Some(&b"owned"[..])
    );
}

#[test]
fn nested_scope_unwind_restores_previous_original_then_absence() {
    let f = Fixture::new();
    let foreign = Fixture::new();
    with_runtime_lifetime(&f.lease(), || {
        assert!(
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                with_runtime_lifetime(&foreign.lease(), || {
                    drop(foreign.open());
                    panic!("synthetic scoped unwind");
                })
                .unwrap();
            }))
            .is_err()
        );
        drop(open_sled_db(&f.path()).unwrap());
        assert!(open_sled_db(&foreign.path()).is_err());
    })
    .unwrap();
    assert!(open_sled_db(&f.path()).is_err());
}

#[test]
fn root_replacement_revokes_cache_admission_even_after_restoration() {
    let f = Fixture::new();
    drop(f.open());
    let retained = f.outer.path().join("retained");
    fs::rename(&f.root, &retained).unwrap();
    private_directory(&f.root).unwrap();
    assert!(with_runtime_lifetime(&f.lease(), || open_sled_db(&f.path())).is_err());
    fs::remove_dir(&f.root).unwrap();
    fs::rename(retained, &f.root).unwrap();
    assert!(with_runtime_lifetime(&f.lease(), || open_sled_db(&f.path())).is_err());
}

#[test]
fn lock_replacement_revokes_cache_admission() {
    let f = Fixture::new();
    drop(f.open());
    let lock = f.root.join(".runtime.lock");
    fs::rename(&lock, f.root.join("original.lock")).unwrap();
    use std::os::unix::fs::OpenOptionsExt;
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(lock)
        .unwrap();
    assert!(with_runtime_lifetime(&f.lease(), || open_sled_db(&f.path())).is_err());
}

#[test]
fn changed_storage_directory_is_rejected_against_original_descriptor() {
    let f = Fixture::new();
    let db = f.open();
    db.insert(b"old", b"kept").unwrap();
    let retained = f.path().with_extension("retained");
    fs::rename(f.path(), &retained).unwrap();
    fs::create_dir(f.path()).unwrap();
    assert!(
        with_runtime_lifetime(&f.lease(), || open_sled_db(&f.path()))
            .unwrap()
            .is_err()
    );
    assert!(db.get(b"old").is_err());
    fs::remove_dir(f.path()).unwrap();
    fs::rename(retained, f.path()).unwrap();
    assert!(db.get(b"old").is_err(), "identity revocation is sticky");
    drop(db);
    crate::storage::close_sled_under(&f.root).unwrap();
    assert_eq!(f.open().get(b"old").unwrap().as_deref(), Some(&b"kept"[..]));
}

#[test]
fn two_sessions_share_original_cache_after_first_session_drop() {
    let mut f = Fixture::new();
    let (channel, _peer) = UnixStream::pair().unwrap();
    let second = Session::create_with_lifetime(
        &f.root,
        peer_credentials(&channel).unwrap(),
        None,
        f.lease(),
    )
    .unwrap();
    let path = f.path();
    drop(f.open());
    f.session.take();
    let db = with_runtime_lifetime(&second.lifetime, || open_sled_db(&path))
        .unwrap()
        .unwrap();
    db.insert(b"second", b"same owner").unwrap();
    assert_eq!(
        lock_catalog_root(&f.root).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
}

#[test]
fn failed_backend_open_does_not_leak_a_new_cache_lease() {
    let mut f = Fixture::new();
    fs::write(f.path(), b"not a sled directory").unwrap();
    assert!(
        with_runtime_lifetime(&f.lease(), || open_sled_db(&f.path()))
            .unwrap()
            .is_err()
    );
    f.session.take();
    f.service.take();
    assert!(lock_catalog_root(&f.root).is_ok());
}

#[test]
fn concurrent_openers_reuse_one_live_original_backend() {
    let f = Fixture::new();
    let barrier = Arc::new(std::sync::Barrier::new(3));
    let handles = (0u32..2)
        .map(|number| {
            let barrier = barrier.clone();
            let lease = f.lease();
            let path = f.path();
            std::thread::spawn(move || {
                barrier.wait();
                with_runtime_lifetime(&lease, || {
                    open_sled_db(&path)
                        .unwrap()
                        .insert(number.to_be_bytes(), b"live")
                        .unwrap();
                })
                .unwrap();
            })
        })
        .collect::<Vec<_>>();
    barrier.wait();
    for handle in handles {
        handle.join().unwrap();
    }
    assert_eq!(f.open().len().unwrap(), 2);
}

#[test]
fn standalone_relative_path_reuses_existing_cache_semantics() {
    // A new relative fixture, without changing the process working directory.
    let directory = tempfile::tempdir_in(".").unwrap();
    let path = directory.path().join("STORE");
    let db = open_sled_db(&path).unwrap();
    db.insert(b"first", b"same").unwrap();
    let second = open_sled_db(&path).unwrap();
    assert_eq!(second.get(b"first").unwrap().as_deref(), Some(&b"same"[..]));
    drop(second);
    drop(db);
    crate::storage::close_sled_under(directory.path()).unwrap();
}

#[test]
fn canonical_alias_cannot_bypass_bound_cache_scope() {
    let f = Fixture::new();
    drop(f.open());
    let alias = f.outer.path().join("alias");
    std::os::unix::fs::symlink(&f.root, &alias).unwrap();
    let path = alias.join(f.path().strip_prefix(&f.root).unwrap());
    assert!(open_sled_db(&path).is_err());
    drop(
        with_runtime_lifetime(&f.lease(), || open_sled_db(&path))
            .unwrap()
            .unwrap(),
    );
}
