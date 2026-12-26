//! Actual Service -> Toolchain ownership, no compiler/SQL/worker execution.
use super::*;
use crate::service::{Service, Session, lock_catalog_root, private_directory};
use std::sync::{Arc, atomic::AtomicBool};

fn fixture() -> (tempfile::TempDir, Service, Session) {
    let outer = tempfile::tempdir().unwrap();
    let root = outer.path().join("catalog");
    private_directory(&root).unwrap();
    let tools = outer.path().join("tools");
    private_directory(&tools).unwrap();
    // A regular-file configuration fixture, never used as a linked archive.
    fs::write(tools.join("libl400.a"), b"synthetic config path only").unwrap();
    let config = outer.path().join("toolchain.json");
    fs::write(
        &config,
        serde_json::to_vec(&serde_json::json!({"library_directory":tools})).unwrap(),
    )
    .unwrap();
    let service = Service::bind(&root, &outer.path().join("s"))
        .unwrap()
        .with_toolchain(&config)
        .unwrap();
    let (socket, _peer) = std::os::unix::net::UnixStream::pair().unwrap();
    let session = Session::create_with_lifetime(
        &root,
        crate::service::peer_credentials(&socket).unwrap(),
        None,
        service.lifetime_owner.lease().unwrap(),
    )
    .unwrap();
    (outer, service, session)
}

#[test]
fn real_toolchain_reaches_parser_only_while_original_owner_is_live() {
    let (_outer, service, session) = fixture();
    let tool = service.toolchain.as_ref().unwrap();
    assert!(tool.lease.check_root(&session.context.root).is_ok());
    let response = tool.execute(&session, "CRTCLPGM", "");
    assert_eq!(response.code, "CPF0001");
    assert!(response.message.contains("PGM is required"));
}

#[test]
fn surviving_arc_clones_retain_lock_but_cannot_admit_after_service_drop() {
    let (_outer, service, session) = fixture();
    let root = service.root.clone();
    let first = service.toolchain.as_ref().unwrap().clone();
    let last = first.clone();
    drop(service);
    assert!(
        first
            .execute(&session, "CRTCLPGM", "")
            .message
            .contains("owner closed")
    );
    assert_eq!(
        lock_catalog_root(&root).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    drop(first);
    assert_eq!(
        lock_catalog_root(&root).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    drop(session); // Session itself is not yet a lifetime-qualified consumer.
    drop(last);
    assert!(lock_catalog_root(&root).is_ok());
}

#[test]
fn revoked_run_is_rejected_before_tempfiles_or_external_processes() {
    let (outer, service, session) = fixture();
    let tool = service.toolchain.as_ref().unwrap().clone();
    drop(service);
    let error = tool
        .run(
            &outer.path().join("not-a-compiler"),
            "c",
            CompileInputs::program("synthetic", &[], "*FREE"),
            session.peer,
            Duration::from_secs(1),
        )
        .unwrap_err();
    assert!(error.to_string().contains("owner closed"));
    assert!(!outer.path().join("not-a-compiler").exists());
}

#[test]
fn cancelled_admission_does_not_revoke_the_global_owner() {
    let (_outer, service, session) = fixture();
    let tool = service.toolchain.as_ref().unwrap();
    crate::cancellation::scope(Arc::new(AtomicBool::new(true)), || {
        let response = tool.execute(&session, "CRTCLPGM", "");
        assert!(response.message.contains("Lifetime operation cancelled"));
    });
    assert!(tool.lease.check().is_ok());
}

#[test]
fn foreign_session_root_cannot_borrow_another_toolchain_authority() {
    let (_outer, service, _session) = fixture();
    let (_other, _other_service, foreign) = fixture();
    let tool = service.toolchain.as_ref().unwrap();
    assert!(
        tool.execute(&foreign, "CRTCLPGM", "")
            .message
            .contains("another lifetime root")
    );
    assert!(tool.lease.check().is_ok());
}

#[test]
fn replacing_and_restoring_root_never_revives_original_authority() {
    let (outer, service, session) = fixture();
    let root = service.root.clone();
    let original = outer.path().join("retained-original");
    fs::rename(&root, &original).unwrap();
    private_directory(&root).unwrap();
    let tool = service.toolchain.as_ref().unwrap();
    assert!(
        tool.execute(&session, "CRTCLPGM", "")
            .message
            .contains("root changed")
    );
    fs::rename(&root, outer.path().join("retained-substitution")).unwrap();
    fs::rename(&original, &root).unwrap();
    assert!(
        tool.lease
            .check()
            .unwrap_err()
            .to_string()
            .contains("owner closed")
    );
}

#[test]
fn replacing_and_restoring_lock_never_revives_original_authority() {
    let (_outer, service, session) = fixture();
    let path = service.root.join(".runtime.lock");
    let retained = service.root.join("retained-lock");
    fs::rename(&path, &retained).unwrap();
    let replacement = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .unwrap();
    drop(replacement);
    let tool = service.toolchain.as_ref().unwrap();
    assert!(
        tool.execute(&session, "CRTCLPGM", "")
            .message
            .contains("lock changed")
    );
    fs::rename(&path, service.root.join("retained-substitution")).unwrap();
    fs::rename(&retained, &path).unwrap();
    assert!(
        tool.lease
            .check()
            .unwrap_err()
            .to_string()
            .contains("owner closed")
    );
}

#[test]
fn failed_real_constructor_releases_locals_but_keeps_surviving_consumer_lock() {
    let (outer, service, session) = fixture();
    let root = service.root.clone();
    let tool = service.toolchain.as_ref().unwrap().clone();
    let bad = outer.path().join("bad.json");
    fs::write(&bad, b"{}").unwrap();
    assert!(service.with_toolchain(&bad).is_err());
    assert!(tool.lease.check().is_err());
    assert_eq!(
        lock_catalog_root(&root).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    drop(session);
    drop(tool);
    assert!(lock_catalog_root(&root).is_ok());
}

#[test]
fn serialized_configuration_cannot_import_a_lease() {
    let (outer, service, _session) = fixture();
    let config = outer.path().join("forged.json");
    fs::write(&config, serde_json::to_vec(&serde_json::json!({
        "library_directory":outer.path().join("tools"), "lease":{"uid":unsafe {libc::geteuid()},"open":true}
    })).unwrap()).unwrap();
    assert!(Toolchain::load(&config, &service.lifetime_owner).is_err());
    assert!(service.toolchain.as_ref().unwrap().lease.check().is_ok());
}

#[test]
fn thread_transfer_and_unwind_release_last_real_toolchain_reference() {
    let (_outer, service, session) = fixture();
    let root = service.root.clone();
    let tool = service.toolchain.as_ref().unwrap().clone();
    let (tx, rx) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || {
        rx.recv_timeout(Duration::from_secs(2)).unwrap();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            assert!(tool.lease.check().is_err());
            let _tool = tool;
            panic!("synthetic Toolchain unwind");
        }));
        assert!(result.is_err());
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
