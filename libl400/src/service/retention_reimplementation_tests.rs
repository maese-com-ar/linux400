//! Prepared RetainOnly regression cases; not execution or lifetime evidence.
use super::*;
use std::sync::atomic::AtomicBool;

fn fixture() -> (tempfile::TempDir, tempfile::TempDir, Service, Session) {
    let root = tempfile::tempdir().unwrap();
    let sockets = tempfile::tempdir().unwrap();
    let service = Service::bind(root.path(), &sockets.path().join("runtime.sock")).unwrap();
    let (socket, _peer) = UnixStream::pair().unwrap();
    let session = Session::create_with_lifetime(
        root.path(),
        peer_credentials(&socket).unwrap(),
        None,
        service.lifetime_owner.lease().unwrap(),
    )
    .unwrap();
    (root, sockets, service, session)
}
fn marker(session: &Session) -> PathBuf {
    let path = session.context.qtemp.join("retained-source");
    fs::write(&path, b"synthetic retained bytes").unwrap();
    path
}
fn preserved(path: &Path, identity: (u64, u64)) {
    let metadata = fs::symlink_metadata(path).unwrap();
    assert_eq!((metadata.dev(), metadata.ino()), identity);
    assert_eq!(fs::read(path).unwrap(), b"synthetic retained bytes");
}

#[test]
fn ordinary_session_drop_preserves_namespace_identity_and_source_bytes() {
    let (_root, _sockets, _service, session) = fixture();
    let path = marker(&session);
    let directory = session.directory.clone();
    let namespace_metadata = fs::symlink_metadata(&directory).unwrap();
    let namespace_identity = (namespace_metadata.dev(), namespace_metadata.ino());
    let qtemp = session.context.qtemp.clone();
    let qtemp_metadata = fs::symlink_metadata(&qtemp).unwrap();
    let qtemp_identity = (qtemp_metadata.dev(), qtemp_metadata.ino());
    let metadata = fs::symlink_metadata(&path).unwrap();
    let identity = (metadata.dev(), metadata.ino());
    drop(session);
    assert!(directory.is_dir());
    let namespace_after = fs::symlink_metadata(&directory).unwrap();
    assert_eq!(
        (namespace_after.dev(), namespace_after.ino()),
        namespace_identity
    );
    let qtemp_after = fs::symlink_metadata(&qtemp).unwrap();
    assert_eq!((qtemp_after.dev(), qtemp_after.ino()), qtemp_identity);
    preserved(&path, identity);
}

#[test]
fn ordinary_session_drop_keeps_live_sled_backend_in_the_real_cache() {
    let (_root, _sockets, _service, session) = fixture();
    let directory = session.directory.clone();
    let path = session.context.qtemp.join("retained-sled");
    let database = crate::storage::open_sled_db(&path).unwrap();
    database.insert(b"before", b"synthetic original").unwrap();
    drop(session);
    // If Drop evicts the cache while this real backend is alive, a second
    // sled::open cannot obtain its lock. Reopening through the product cache
    // must reuse that backend and observe writes through both references.
    let cached = crate::storage::open_sled_db(&path).unwrap();
    assert_eq!(
        cached.get(b"before").unwrap().as_deref(),
        Some(&b"synthetic original"[..])
    );
    cached.insert(b"after", b"synthetic shared").unwrap();
    assert_eq!(
        database.get(b"after").unwrap().as_deref(),
        Some(&b"synthetic shared"[..])
    );
    drop(cached);
    drop(database);
    // Explicit fixture-only cleanup after every local backend reference dies;
    // this is not namespace retirement or a production Drop obligation.
    crate::storage::close_sled_under(&directory).unwrap();
}

#[test]
fn retained_intent_refusal_preserves_stale_socket_before_transport_probe() {
    let root = tempfile::tempdir().unwrap();
    let sockets = tempfile::tempdir().unwrap();
    private_directory(&root.path().join(".catalog-pending")).unwrap();
    let record = root.path().join(".catalog-pending/original.json");
    fs::write(&record, b"synthetic retained bytes").unwrap();
    let record_metadata = fs::symlink_metadata(&record).unwrap();
    let socket = sockets.path().join("runtime.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let socket_metadata = fs::symlink_metadata(&socket).unwrap();
    drop(listener);
    let error = Service::bind(root.path(), &socket).err().unwrap();
    assert!(
        error
            .to_string()
            .contains("automatic replay and deletion disabled")
    );
    let socket_after = fs::symlink_metadata(&socket).unwrap();
    assert_eq!(
        (socket_after.dev(), socket_after.ino()),
        (socket_metadata.dev(), socket_metadata.ino())
    );
    preserved(&record, (record_metadata.dev(), record_metadata.ino()));
    assert!(root.path().join(".runtime.lock").is_file());
    for absent in [
        ".jobs",
        ".scheduler",
        ".messages",
        ".catalog-audit",
        ".catalog-stage",
    ] {
        assert!(!root.path().join(absent).exists());
    }
}

#[test]
fn actual_writer_snapshot_and_last_session_drop_do_not_authorize_retirement() {
    let (_root, _sockets, _service, mut session) = fixture();
    let (stream, _peer) = UnixStream::pair().unwrap();
    session.writer_channel = Some(stream);
    let snapshot = session
        .writer_snapshot(Arc::new(AtomicBool::new(false)))
        .unwrap();
    let path = marker(&session);
    let metadata = fs::symlink_metadata(&path).unwrap();
    let identity = (metadata.dev(), metadata.ino());
    drop(session);
    preserved(&path, identity);
    drop(snapshot);
    preserved(&path, identity);
}

#[test]
fn unwind_does_not_turn_ordinary_session_drop_into_namespace_deletion() {
    let (_root, _sockets, _service, session) = fixture();
    let path = marker(&session);
    let metadata = fs::symlink_metadata(&path).unwrap();
    let identity = (metadata.dev(), metadata.ino());
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        let _session = session;
        panic!("synthetic owning Session unwind");
    }));
    assert!(result.is_err());
    preserved(&path, identity);
}

#[test]
fn claimed_session_drop_preserves_original_namespace_without_retry() {
    let (_root, _sockets, _service, mut session) = fixture();
    let path = marker(&session);
    let metadata = fs::symlink_metadata(&path).unwrap();
    let identity = (metadata.dev(), metadata.ino());
    session.end_cleanup_claimed = true;
    drop(session);
    preserved(&path, identity);
}

#[test]
fn startup_retains_temporary_and_malformed_catalog_records_without_replay() {
    for name in [".l400-own.tmp", "unknown.json"] {
        let root = tempfile::tempdir().unwrap();
        filesystem::initialize_retaining(root.path()).unwrap();
        let path = root.path().join(".catalog-pending").join(name);
        fs::write(&path, b"synthetic retained bytes").unwrap();
        let metadata = fs::symlink_metadata(&path).unwrap();
        let identity = (metadata.dev(), metadata.ino());
        for _ in 0..2 {
            assert!(filesystem::initialize_retaining(root.path()).is_err());
            preserved(&path, identity);
        }
        assert_eq!(
            fs::read_dir(root.path().join(".catalog-audit"))
                .unwrap()
                .count(),
            0
        );
    }
}

#[test]
fn startup_retains_orphan_staging_instead_of_deleting_it() {
    let root = tempfile::tempdir().unwrap();
    filesystem::initialize_retaining(root.path()).unwrap();
    let stage = root
        .path()
        .join(".catalog-stage/0123456789abcdef0123456789abcdef");
    private_directory(&stage).unwrap();
    let path = stage.join("payload");
    fs::write(&path, b"synthetic retained bytes").unwrap();
    let metadata = fs::symlink_metadata(&path).unwrap();
    let identity = (metadata.dev(), metadata.ino());
    for _ in 0..2 {
        assert!(filesystem::initialize_retaining(root.path()).is_err());
        preserved(&path, identity);
    }
}

#[test]
fn actual_service_constructor_refuses_retained_intent_before_manager_open() {
    let root = tempfile::tempdir().unwrap();
    let sockets = tempfile::tempdir().unwrap();
    filesystem::initialize_retaining(root.path()).unwrap();
    let path = root.path().join(".catalog-pending/original.json");
    fs::write(&path, b"synthetic retained bytes").unwrap();
    let metadata = fs::symlink_metadata(&path).unwrap();
    let identity = (metadata.dev(), metadata.ino());
    let error = Service::bind(root.path(), &sockets.path().join("runtime.sock"))
        .err()
        .unwrap();
    assert!(
        error
            .to_string()
            .contains("automatic replay and deletion disabled")
    );
    preserved(&path, identity);
    assert!(!root.path().join(".scheduler").exists());
    assert!(!root.path().join(".messages").exists());
    assert!(!sockets.path().join("runtime.sock").exists());
}

#[test]
fn empty_startup_keeps_prior_audit_bytes_without_treating_them_as_authority() {
    let root = tempfile::tempdir().unwrap();
    filesystem::initialize_retaining(root.path()).unwrap();
    let path = root.path().join(".catalog-audit/original.json");
    fs::write(&path, b"synthetic retained bytes").unwrap();
    let metadata = fs::symlink_metadata(&path).unwrap();
    let identity = (metadata.dev(), metadata.ino());
    filesystem::initialize_retaining(root.path()).unwrap();
    preserved(&path, identity);
    assert_eq!(
        fs::read_dir(root.path().join(".catalog-pending"))
            .unwrap()
            .count(),
        0
    );
}

#[test]
fn changed_catalog_directory_is_rejected_without_following_its_symlink() {
    let root = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let path = other.path().join("payload");
    fs::write(&path, b"synthetic retained bytes").unwrap();
    let metadata = fs::symlink_metadata(&path).unwrap();
    let identity = (metadata.dev(), metadata.ino());
    std::os::unix::fs::symlink(other.path(), root.path().join(".catalog-pending")).unwrap();
    assert!(filesystem::initialize_retaining(root.path()).is_err());
    preserved(&path, identity);
    assert_eq!(fs::read_dir(other.path()).unwrap().count(), 1);
}
