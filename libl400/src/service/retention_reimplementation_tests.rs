//! Prepared RetainOnly regression cases; not execution or lifetime evidence.
use super::*;
use std::sync::atomic::AtomicBool;

fn fixture() -> (tempfile::TempDir, tempfile::TempDir, Service, Session) {
    let root = tempfile::tempdir().unwrap();
    let sockets = tempfile::tempdir().unwrap();
    let service = Service::bind(root.path(), &sockets.path().join("runtime.sock")).unwrap();
    let (socket, _peer) = UnixStream::pair().unwrap();
    let session = Session::create(root.path(), peer_credentials(&socket).unwrap(), None).unwrap();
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
    let metadata = fs::symlink_metadata(&path).unwrap();
    let identity = (metadata.dev(), metadata.ino());
    drop(session);
    assert!(directory.is_dir());
    preserved(&path, identity);
}

#[test]
fn actual_writer_snapshot_and_last_session_drop_do_not_authorize_retirement() {
    let (_root, _sockets, _service, mut session) = fixture();
    let (stream, _peer) = UnixStream::pair().unwrap();
    session.writer_channel = Some(stream);
    let snapshot = session.writer_snapshot(Arc::new(AtomicBool::new(false))).unwrap();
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
        assert_eq!(fs::read_dir(root.path().join(".catalog-audit")).unwrap().count(), 0);
    }
}

#[test]
fn startup_retains_orphan_staging_instead_of_deleting_it() {
    let root = tempfile::tempdir().unwrap();
    filesystem::initialize_retaining(root.path()).unwrap();
    let stage = root.path().join(".catalog-stage/0123456789abcdef0123456789abcdef");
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
    let error = Service::bind(root.path(), &sockets.path().join("runtime.sock")).err().unwrap();
    assert!(error.to_string().contains("automatic replay and deletion disabled"));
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
    assert_eq!(fs::read_dir(root.path().join(".catalog-pending")).unwrap().count(), 0);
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
