//! Actual Service-issued Session leases; never the legacy fixture adapter.
use super::*;

fn fixture() -> (tempfile::TempDir, Service, Session, UnixStream) {
    let outer = tempfile::tempdir().unwrap();
    let root = outer.path().join("root");
    private_directory(&root).unwrap();
    let service = Service::bind(&root, &outer.path().join("s")).unwrap();
    let (channel, peer) = UnixStream::pair().unwrap();
    let mut session = Session::create_with_lifetime(
        &root,
        peer_credentials(&channel).unwrap(),
        None,
        service.lifetime_owner.lease().unwrap(),
    )
    .unwrap();
    session.writer_channel = Some(channel);
    (outer, service, session, peer)
}
fn request() -> Request {
    Request {
        version: PROTOCOL_VERSION,
        command: "SESSION".into(),
        arguments: vec![],
        structured: true,
    }
}
fn jobs(root: &Path) -> usize {
    fs::read_dir(root.join(".jobs")).unwrap().count()
}

#[test]
fn signoff_never_retires_a_borrowed_job_or_replays_after_a_late_release() {
    let (_outer, _service, mut session, _peer) = fixture();
    session.terminal_namespace = Some(signoff::Namespace::capture(&session).unwrap());
    let mut writer = session
        .writer_snapshot(Arc::new(AtomicBool::new(false)))
        .unwrap();
    let catalog = std::sync::RwLock::new(());
    let path = session.context.qtemp.clone();
    assert!(signoff::retire(&mut session, &catalog).is_err());
    assert!(signoff::retire(&mut writer, &catalog).is_err());
    drop(writer);
    assert!(signoff::retire(&mut session, &catalog).is_err());
    drop(session);
    assert!(path.is_dir());
}

#[test]
fn a_preexisting_retirement_directory_is_never_replaced() {
    let (_outer, service, mut session, _peer) = fixture();
    session.terminal_namespace = Some(signoff::Namespace::capture(&session).unwrap());
    let collision = service
        .root
        .join(".jobs")
        .join(format!(".signoff-{}", session.job_id));
    fs::create_dir(&collision).unwrap();
    assert!(signoff::retire(&mut session, &std::sync::RwLock::new(())).is_err());
    assert!(session.context.qtemp.is_dir());
    assert!(collision.is_dir());
}

#[test]
fn actual_session_retains_original_lock_and_namespace_after_service_drop() {
    let (_outer, service, mut session, _peer) = fixture();
    let root = service.root.clone();
    let marker = session.context.qtemp.join("keep");
    fs::write(&marker, b"synthetic retained bytes").unwrap();
    drop(service);
    assert_eq!(session.execute(request()).code, "CPF9898");
    assert_eq!(
        lock_catalog_root(&root).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    drop(session);
    assert!(lock_catalog_root(&root).is_ok());
    assert_eq!(fs::read(marker).unwrap(), b"synthetic retained bytes");
}

#[test]
fn nested_snapshots_keep_lease_without_shutting_down_surviving_duplicates() {
    let (_outer, service, session, mut peer) = fixture();
    let root = service.root.clone();
    let first = session
        .writer_snapshot(Arc::new(AtomicBool::new(false)))
        .unwrap();
    let nested = first
        .writer_snapshot(Arc::new(AtomicBool::new(false)))
        .unwrap();
    drop(service);
    drop(session);
    drop(first);
    peer.set_nonblocking(true).unwrap();
    assert_eq!(
        peer.read(&mut [0u8; 1]).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    assert!(nested.writer_live().is_err());
    assert_eq!(
        lock_catalog_root(&root).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    drop(nested);
    assert!(lock_catalog_root(&root).is_ok());
    assert_eq!(peer.read(&mut [0u8; 1]).unwrap(), 0);
}

#[test]
fn closed_owner_denies_constructor_before_creating_another_namespace() {
    let (_outer, service, session, _peer) = fixture();
    let root = service.root.clone();
    let count = jobs(&root);
    let lease = session.lifetime.clone();
    drop(service);
    assert!(Session::create_with_lifetime(&root, session.peer, None, lease).is_err());
    assert_eq!(jobs(&root), count);
}

#[test]
fn foreign_root_denies_constructor_without_poisoning_original_owner() {
    let (_outer, service, session, _peer) = fixture();
    let (_other, foreign, _other_session, _other_peer) = fixture();
    let count = jobs(&foreign.root);
    assert!(
        Session::create_with_lifetime(
            &foreign.root,
            session.peer,
            None,
            service.lifetime_owner.lease().unwrap()
        )
        .is_err()
    );
    assert_eq!(jobs(&foreign.root), count);
    assert!(session.writer_live().is_ok());
}

#[test]
fn cancelled_creation_leaves_no_new_namespace_and_owner_stays_live() {
    let (_outer, service, session, _peer) = fixture();
    let count = jobs(&service.root);
    let lease = service.lifetime_owner.lease().unwrap();
    crate::cancellation::scope(Arc::new(AtomicBool::new(true)), || {
        assert!(Session::create_with_lifetime(&service.root, session.peer, None, lease).is_err());
        assert!(
            session
                .writer_snapshot(Arc::new(AtomicBool::new(false)))
                .is_err()
        );
    });
    assert_eq!(jobs(&service.root), count);
    assert!(session.writer_live().is_ok());
}

#[test]
fn observed_root_substitution_permanently_denies_session_and_snapshot() {
    let (outer, service, mut session, _peer) = fixture();
    let retained = outer.path().join("original");
    fs::rename(&service.root, &retained).unwrap();
    private_directory(&service.root).unwrap();
    assert!(
        session
            .writer_snapshot(Arc::new(AtomicBool::new(false)))
            .is_err()
    );
    fs::rename(&service.root, outer.path().join("substitution")).unwrap();
    fs::rename(retained, &service.root).unwrap();
    assert_eq!(session.execute(request()).code, "CPF9898");
}

#[test]
fn observed_lock_substitution_permanently_denies_session_use() {
    use std::os::unix::fs::OpenOptionsExt;
    let (_outer, service, mut session, _peer) = fixture();
    let path = service.root.join(".runtime.lock");
    let original = service.root.join("original-lock");
    fs::rename(&path, &original).unwrap();
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .unwrap();
    assert!(session.writer_live().is_err());
    fs::rename(&path, service.root.join("replacement-lock")).unwrap();
    fs::rename(original, path).unwrap();
    assert_eq!(session.execute(request()).code, "CPF9898");
}

#[test]
fn constructor_io_error_releases_its_lease_and_preserves_prior_session() {
    let (_outer, service, session, _peer) = fixture();
    let path = service.root.join(".jobs");
    let original = service.root.join("retained-jobs");
    fs::rename(&path, &original).unwrap();
    fs::write(&path, b"synthetic directory blocker").unwrap();
    assert!(
        Session::create_with_lifetime(
            &service.root,
            session.peer,
            None,
            service.lifetime_owner.lease().unwrap()
        )
        .is_err()
    );
    fs::rename(&path, service.root.join("retained-blocker")).unwrap();
    fs::rename(original, path).unwrap();
    assert!(session.writer_live().is_ok());
    assert_eq!(jobs(&service.root), 1);
}

#[test]
fn snapshot_rejects_parent_stop_and_owner_loss_before_cloning() {
    let (_outer, service, mut session, _peer) = fixture();
    let stop = Arc::new(AtomicBool::new(true));
    session.writer_stop = Some(stop.clone());
    assert!(
        session
            .writer_snapshot(Arc::new(AtomicBool::new(false)))
            .is_err()
    );
    stop.store(false, Ordering::Release);
    drop(service);
    assert!(
        session
            .writer_snapshot(Arc::new(AtomicBool::new(false)))
            .is_err()
    );
}

#[test]
fn nested_snapshot_observes_a_parent_stop_requested_after_cloning() {
    let (_outer, _service, session, _peer) = fixture();
    let stop = Arc::new(AtomicBool::new(false));
    let parent = session.writer_snapshot(stop.clone()).unwrap();
    let nested = parent
        .writer_snapshot(Arc::new(AtomicBool::new(false)))
        .unwrap();
    stop.store(true, Ordering::Release);
    assert!(nested.writer_live().is_err());
}

#[test]
fn owning_session_unwind_does_not_release_a_surviving_snapshot_lease() {
    let (_outer, service, session, _peer) = fixture();
    let root = service.root.clone();
    let snapshot = session
        .writer_snapshot(Arc::new(AtomicBool::new(false)))
        .unwrap();
    drop(service);
    assert!(
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            let _session = session;
            panic!("synthetic Session unwind");
        }))
        .is_err()
    );
    assert_eq!(
        lock_catalog_root(&root).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    drop(snapshot);
    assert!(lock_catalog_root(&root).is_ok());
}

#[test]
fn snapshot_transfer_to_another_thread_keeps_lock_until_observed_drop() {
    let (_outer, service, session, _peer) = fixture();
    let root = service.root.clone();
    let snapshot = session
        .writer_snapshot(Arc::new(AtomicBool::new(false)))
        .unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || {
        rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(snapshot.writer_live().is_err());
        drop(snapshot);
    });
    drop(session);
    drop(service);
    assert_eq!(
        lock_catalog_root(&root).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    tx.send(()).unwrap();
    worker.join().unwrap();
    assert!(lock_catalog_root(&root).is_ok());
}

#[test]
fn actual_dispatch_refuses_owner_loss_before_command_effects() {
    let (_outer, service, mut session, _peer) = fixture();
    drop(service);
    let response = execute_request(&mut session, request(), &std::sync::RwLock::new(()), None);
    assert_eq!(response.code, "CPF9898");
    assert!(response.message.contains("owner closed"));
}

#[test]
fn revoked_dispatch_does_not_append_real_interactive_history() {
    fn contents(root: &Path, result: &mut std::collections::BTreeMap<PathBuf, Vec<u8>>) {
        for entry in fs::read_dir(root).unwrap() {
            let entry = entry.unwrap();
            let kind = entry.file_type().unwrap();
            if kind.is_dir() {
                contents(&entry.path(), result);
            } else if kind.is_file() {
                result.insert(entry.path(), fs::read(entry.path()).unwrap());
            }
        }
    }
    let (_outer, service, mut session, _peer) = fixture();
    service.interactive_log.start(&session).unwrap();
    session.interactive_log = Some(service.interactive_log.clone());
    let root = service.root.clone();
    drop(service);
    let mut before = std::collections::BTreeMap::new();
    contents(&root, &mut before);
    let response = execute_request(&mut session, request(), &std::sync::RwLock::new(()), None);
    assert_eq!(response.code, "CPF9898");
    let mut after = std::collections::BTreeMap::new();
    contents(&root, &mut after);
    assert_eq!(after, before);
}
