//! Authenticated ordinary routing in private fixtures; no recover/global dispatcher.
use super::*;
struct Fixture {
    root: tempfile::TempDir,
    manager: Manager,
    session: Session,
    catalog: RwLock<()>,
}
fn fixture() -> Fixture {
    let root = tempfile::tempdir().unwrap();
    crate::bootstrap_l400_root(root.path()).unwrap();
    for name in [".jobs", ".catalog-pending"] {
        super::super::private_directory(&root.path().join(name)).unwrap();
    }
    let session = Session::create(
        root.path(),
        super::super::PeerCredentials {
            pid: std::process::id() as i32,
            uid: unsafe { libc::geteuid() },
            gid: unsafe { libc::getegid() },
        },
        None,
    )
    .unwrap();
    let (daemon, _) = crate::identity::named_account("DAEMON").unwrap().unwrap();
    assert_ne!(daemon, session.peer.uid);
    for name in ["SOURCE", "DEST"] {
        let path = root.path().join("QGPL").join(name);
        std::fs::write(&path, []).unwrap();
        crate::context::with_context(&session.context, || {
            crate::catalog_object(&path, "*OUTQ", Some("OUTQ"), None)
        })
        .unwrap();
        xattr::set(&path, object::L400_OWNER_ATTR, b"DAEMON").unwrap();
        xattr::set(
            &path,
            object::L400_OWNER_UID_ATTR,
            daemon.to_string().as_bytes(),
        )
        .unwrap();
        rights(&path, &session, L400Authority::Change);
    }
    let manager = Manager::new(root.path());
    Fixture {
        root,
        manager,
        session,
        catalog: RwLock::new(()),
    }
}
fn rights(path: &Path, s: &Session, right: L400Authority) {
    auth::set_object_authorities(
        path,
        &[
            (s.context.identity.profile.clone(), right),
            ("*PUBLIC".into(), L400Authority::Exclude),
        ]
        .into(),
    )
    .unwrap();
}
fn run(f: &Fixture, command: &str, args: &str) -> io::Result<Response> {
    f.manager
        .execute(&f.session, command, args, &f.catalog, None)
}
fn admit(f: &Fixture) {
    run(
        f,
        "L400SPOOL",
        "OUTQ(QGPL/SOURCE) KEY(original) NAME(REPORT) TEXT('exact content')",
    )
    .unwrap();
}
fn state(f: &Fixture) -> Vec<u8> {
    std::fs::read(f.root.path().join(".spool/state.json")).unwrap()
}
#[test]
fn retention_rechecks_authority_and_preserves_ordinary_list_and_content_protocol() {
    let f = fixture();
    admit(&f);
    let detail = "SPLF(1) DETAIL(*RETENTION)";
    let first = run(&f, "DSPSPLF", detail).unwrap();
    assert_eq!(
        first.tables[0].rows[0],
        [Some("1".into()), None, Some("*NO".into())]
    );
    let listed = run(&f, "WRKSPLF", "SPLF(1)").unwrap();
    let original = run(&f, "DSPSPLF", "SPLF(1)").unwrap();
    let updated = run(&f, "CHGSPLFA", "SPLF(1) RTNDAYS(7)").unwrap();
    assert_eq!(updated.tables[0].rows[0][2].as_deref(), Some("*YES"));
    let deadline = updated.tables[0].rows[0][1]
        .as_ref()
        .unwrap()
        .parse::<i64>()
        .unwrap();
    assert!(
        (604790..=604800).contains(&(deadline - crate::scheduler::calendar::utc_now().unwrap()))
    );
    let protected = state(&f);
    for bad in [
        "RTNDAYS(0)",
        "RTNDAYS(-1)",
        "RTNDAYS(3651)",
        "RTNDAYS(07)",
        "RTNDAYS(6)",
        "RTNDAYS(20) OUTQ(QGPL/DEST)",
        "RTNDAYS(20) STATUS(*READY)",
    ] {
        assert!(
            run(&f, "CHGSPLFA", &format!("SPLF(1) {bad}")).is_err(),
            "{bad}"
        );
    }
    assert!(run(&f, "DLTSPLF", "SPLF(1) CONFIRM(*YES)").is_err());
    assert!(run(&f, "DSPSPLF", "SPLF(1) DETAIL(*ANY)").is_err());
    let path = f.root.path().join("QGPL/SOURCE");
    rights(&path, &f.session, L400Authority::Use);
    assert!(run(&f, "CHGSPLFA", "SPLF(1) RTNDAYS(9)").is_err());
    assert_eq!(
        run(&f, "DSPSPLF", detail).unwrap().tables[0].rows,
        updated.tables[0].rows
    );
    assert_eq!(
        run(&f, "WRKSPLF", "SPLF(1)").unwrap().tables[0].rows,
        listed.tables[0].rows
    );
    assert_eq!(
        run(&f, "DSPSPLF", "SPLF(1)").unwrap().tables[0].rows,
        original.tables[0].rows
    );
    rights(&path, &f.session, L400Authority::Exclude);
    assert!(run(&f, "DSPSPLF", detail).is_err());
    assert_eq!(protected, state(&f));
}
#[test]
fn authorized_route_is_visible_in_both_queue_views_and_original_key_stays_deduplicated() {
    let f = fixture();
    admit(&f);
    run(&f, "HLDSPOOL", "SPLF(1)").unwrap();
    let original = f
        .manager
        .store
        .lock()
        .unwrap()
        .as_ref()
        .unwrap()
        .file(1)
        .unwrap()
        .clone();
    let response = run(&f, "CHGSPLFA", "SPLF(1) OUTQ(QGPL/DEST)").unwrap();
    assert_eq!(response.code, "CPF0000");
    let row = &response.tables[0].rows[0];
    assert_eq!(row[6].as_deref(), Some("QGPL/DEST"));
    assert_eq!(row[8].as_deref(), Some("Held"));
    assert!(
        run(&f, "WRKSPLF", "OUTQ(QGPL/SOURCE)").unwrap().tables[0]
            .rows
            .is_empty()
    );
    assert_eq!(
        run(&f, "WRKSPLF", "OUTQ(QGPL/DEST)").unwrap().tables[0]
            .rows
            .len(),
        1
    );
    assert_eq!(
        run(&f, "DSPSPLF", "SPLF(1)").unwrap().tables[0].rows[0][1].as_deref(),
        Some("exact content")
    );
    admit(&f);
    let storage = f.manager.store.lock().unwrap();
    let store = storage.as_ref().unwrap();
    assert_eq!(store.files().unwrap().len(), 1);
    let mut expected = original;
    expected.queue = row[7].clone().unwrap();
    assert_eq!(store.file(1).unwrap(), &expected);
}
#[test]
fn routing_rechecks_both_current_authorities_and_catalog_identity_before_mutation() {
    let f = fixture();
    admit(&f);
    let before = state(&f);
    for name in ["DEST", "SOURCE"] {
        let path = f.root.path().join("QGPL").join(name);
        rights(&path, &f.session, L400Authority::Use);
        assert!(run(&f, "CHGSPLFA", "SPLF(1) OUTQ(QGPL/DEST)").is_err());
        assert_eq!(state(&f), before);
        rights(&path, &f.session, L400Authority::Change);
    }
    let source = f.root.path().join("QGPL/SOURCE");
    let id = xattr::get(&source, object::L400_ID_ATTR).unwrap().unwrap();
    xattr::set(&source, object::L400_ID_ATTR, b"replacement-source").unwrap();
    assert!(run(&f, "CHGSPLFA", "SPLF(1) OUTQ(QGPL/DEST)").is_err());
    assert_eq!(state(&f), before);
    xattr::set(&source, object::L400_ID_ATTR, &id).unwrap();
    // Duplicate ID/name binding cannot adopt the source queue as another destination.
    xattr::set(f.root.path().join("QGPL/DEST"), object::L400_ID_ATTR, &id).unwrap();
    assert!(run(&f, "CHGSPLFA", "SPLF(1) OUTQ(QGPL/DEST)").is_err());
    assert_eq!(state(&f), before);
}
#[test]
fn unsupported_or_ambiguous_routing_never_changes_output_or_registers_a_destination() {
    let f = fixture();
    admit(&f);
    let before = state(&f);
    for args in [
        "SPLF(1)",
        "SPLF(1) STATUS(*HELD) OUTQ(QGPL/DEST)",
        "SPLF(1) OUTQ('')",
        "SPLF(1) OUTQ(QGPL/MISSING)",
        "SPLF(1) OUTQ(DEST)",
        "SPLF(1) OUTQ(*LIBL/DEST)",
        "SPLF(1) OUTQ(QGPL/DEST) OWNER(ROOT)",
        "SPLF(0) OUTQ(QGPL/DEST)",
    ] {
        assert!(run(&f, "CHGSPLFA", args).is_err(), "{args}");
        assert_eq!(state(&f), before);
    }
    run(&f, "CHGSPLFA", "SPLF(1) STATUS(*HELD)").unwrap();
    run(&f, "CHGSPLFA", "SPLF(1) STATUS(*READY)").unwrap();
    run(&f, "DLTSPLF", "SPLF(1) CONFIRM(*YES)").unwrap();
    let cancelled = state(&f);
    assert!(run(&f, "CHGSPLFA", "SPLF(1) OUTQ(QGPL/DEST)").is_err());
    assert_eq!(state(&f), cancelled);
}
#[test]
fn changing_another_producers_queue_requires_all_on_current_source_and_never_changes_owner() {
    let f = fixture();
    admit(&f);
    // A distinct producer is a data fixture, never another OS identity/process.
    let mut storage = f.manager.store.lock().unwrap();
    let store = storage.as_mut().unwrap();
    let q = store
        .queue(&store.file(1).unwrap().queue)
        .unwrap()
        .unwrap()
        .identity
        .clone();
    let mut actor = store.file(1).unwrap().source.clone();
    actor.uid = 65534;
    actor.profile = "SYNTHETIC".into();
    let other = store
        .admit(q, actor, "other", "OTHER", "other payload", false)
        .unwrap();
    drop(storage);
    let before = state(&f);
    assert!(
        run(
            &f,
            "CHGSPLFA",
            &format!("SPLF({}) OUTQ(QGPL/DEST)", other.number)
        )
        .is_err()
    );
    assert_eq!(state(&f), before);
    rights(
        &f.root.path().join("QGPL/SOURCE"),
        &f.session,
        L400Authority::All,
    );
    run(
        &f,
        "CHGSPLFA",
        &format!("SPLF({}) OUTQ(QGPL/DEST)", other.number),
    )
    .unwrap();
    let storage = f.manager.store.lock().unwrap();
    let moved = storage.as_ref().unwrap().file(other.number).unwrap();
    assert_eq!(moved.source, other.source);
    assert_eq!(moved.admission_queue, other.admission_queue);
}
#[test]
fn repeated_original_key_cannot_disclose_destination_after_current_authority_is_revoked() {
    let f = fixture();
    admit(&f);
    run(&f, "CHGSPLFA", "SPLF(1) OUTQ(QGPL/DEST)").unwrap();
    let before = state(&f);
    rights(
        &f.root.path().join("QGPL/DEST"),
        &f.session,
        L400Authority::Exclude,
    );
    assert!(
        run(
            &f,
            "L400SPOOL",
            "OUTQ(QGPL/SOURCE) KEY(original) NAME(REPORT) TEXT('exact content')"
        )
        .is_err()
    );
    assert!(run(&f, "DSPSPLF", "SPLF(1)").is_err());
    assert_eq!(state(&f), before);
    rights(
        &f.root.path().join("QGPL/DEST"),
        &f.session,
        L400Authority::Use,
    );
    // Read authority permits confirmation of the existing effect; never readmit,
    // reroute or grant authority to the new destination.
    admit(&f);
    assert_eq!(state(&f), before);
}
