//! Fresh private queues, real NSS/authorities; no recovery, worker or history.
use super::*;
fn fixture() -> (
    tempfile::TempDir,
    Arc<Manager>,
    Session,
    Session,
    RwLock<()>,
) {
    let root = tempfile::tempdir().unwrap();
    crate::bootstrap_l400_root(root.path()).unwrap();
    super::super::super::private_directory(&root.path().join(".jobs")).unwrap();
    super::super::super::private_directory(&root.path().join(".catalog-pending")).unwrap();
    let peer = super::super::super::PeerCredentials {
        pid: std::process::id() as i32,
        uid: unsafe { libc::geteuid() },
        gid: unsafe { libc::getegid() },
    };
    let sender = Session::create(root.path(), peer, None).unwrap();
    let operator = Session::create(root.path(), peer, None).unwrap();
    let queue = root.path().join("QSYS/FIXMSG");
    std::fs::write(&queue, []).unwrap();
    crate::context::with_context(&sender.context, || {
        crate::catalog_object(
            &queue,
            "*MSGQ",
            Some("MSGQ"),
            Some("isolated message fixture"),
        )
    })
    .unwrap();
    let manager = Manager::open(root.path()).unwrap();
    (root, manager, sender, operator, RwLock::new(()))
}
fn send(manager: &Manager, session: &Session, catalog: &RwLock<()>, arguments: &str) -> u64 {
    manager
        .execute(
            session,
            "SNDPGMMSG",
            &format!("TOMSGQ(QSYS/FIXMSG) KEY(fixture-send) {arguments}"),
            catalog,
            None,
        )
        .unwrap()
        .tables[0]
        .rows[0][0]
        .as_ref()
        .unwrap()
        .parse()
        .unwrap()
}
fn query(
    manager: &Manager,
    session: &Session,
    catalog: &RwLock<()>,
    number: u64,
) -> io::Result<Response> {
    manager.execute(
        session,
        "L400DSPMDE",
        &format!("MSGQ(QSYS/FIXMSG) MSGKEY({number})"),
        catalog,
        None,
    )
}
#[test]
fn reads_sender_reply_ack_and_original_severity_without_any_persistence_change() {
    let (root, manager, sender, operator, catalog) = fixture();
    let n = send(
        &manager,
        &sender,
        &catalog,
        "MSGTYPE(*INQ) SEV(70) MSG('operator decision')",
    );
    let path = root.path().join(".messages/state.json");
    let before = std::fs::read(&path).unwrap();
    let r = query(&manager, &operator, &catalog, n).unwrap();
    assert_eq!(r.tables.len(), 2);
    assert_eq!(r.tables[1].rows.len(), 1);
    assert_eq!(r.tables[1].rows[0][1].as_deref(), Some("SEND"));
    assert_eq!(r.tables[1].rows[0][6].as_ref(), Some(&sender.job_id));
    assert_eq!(std::fs::read(&path).unwrap(), before);
    manager
        .execute(
            &operator,
            "SNDRPY",
            &format!("MSGQ(QSYS/FIXMSG) MSGKEY({n}) KEY(reply-fixture) RPY(approved)"),
            &catalog,
            None,
        )
        .unwrap();
    manager
        .execute(
            &operator,
            "L400ACKMSG",
            &format!("MSGQ(QSYS/FIXMSG) MSGKEY({n}) KEY(ack-fixture)"),
            &catalog,
            None,
        )
        .unwrap();
    let before = std::fs::read(&path).unwrap();
    let r = query(&manager, &sender, &catalog, n).unwrap();
    assert_eq!(
        r.tables[1]
            .rows
            .iter()
            .map(|r| r[1].as_deref().unwrap())
            .collect::<Vec<_>>(),
        ["SEND", "REPLY", "ACK"]
    );
    assert!(
        r.tables[1]
            .rows
            .iter()
            .all(|r| r[3].as_deref() == Some("70"))
    );
    assert_eq!(r.tables[1].rows[1][6].as_ref(), Some(&operator.job_id));
    assert_eq!(r.tables[1].rows[2][6].as_ref(), Some(&operator.job_id));
    assert!(r.tables[1].rows[0][10].is_none() && r.tables[1].rows[1][10].is_none());
    assert!(r.tables[1].rows[2][10].is_some());
    let plain = manager
        .execute(
            &sender,
            "DSPMSG",
            &format!("MSGQ(QSYS/FIXMSG) MSGKEY({n})"),
            &catalog,
            None,
        )
        .unwrap();
    assert_eq!(
        serde_json::to_value(&r.tables[0]).unwrap(),
        serde_json::to_value(&plain.tables[0]).unwrap()
    );
    assert_eq!(std::fs::read(&path).unwrap(), before);
}
#[test]
fn captured_msgf_origin_is_not_resolved_as_current_definition() {
    for arguments in [false, true] {
        let (root, manager, sender, operator, catalog) = fixture();
        // Captured-source fixture only, not a CRTMSGF/catalog transaction test.
        let definition = root.path().join("QSYS/DEFINITIONS");
        std::fs::write(&definition, []).unwrap();
        crate::context::with_context(&sender.context, || {
            crate::catalog_object(
                &definition,
                "*MSGF",
                Some("MSGF"),
                Some("synthetic definition fixture"),
            )
        })
        .unwrap();
        let value = serde_json::json!({"version":3,"definitions":[{"id":"APP0001","kind":"*DIAG","severity":90,"parameters":if arguments {1}else{0},"text":if arguments {"Problem {1}"}else{"Problem"}}]});
        xattr::set(
            &definition,
            super::super::super::message_file::VALUE_ATTR,
            &serde_json::to_vec(&value).unwrap(),
        )
        .unwrap();
        let n = send(
            &manager,
            &sender,
            &catalog,
            if arguments {
                "MSGF(QSYS/DEFINITIONS) MSGID(APP0001) ARG1(original)"
            } else {
                "MSGF(QSYS/DEFINITIONS) MSGID(APP0001)"
            },
        );
        let definition = root.path().join("QSYS/DEFINITIONS");
        let old = String::from_utf8(
            xattr::get(&definition, object::L400_ID_ATTR)
                .unwrap()
                .unwrap(),
        )
        .unwrap();
        xattr::set(
            &definition,
            object::L400_ID_ATTR,
            b"replaced-only-in-fresh-fixture",
        )
        .unwrap();
        let path = root.path().join(".messages/state.json");
        let before = std::fs::read(&path).unwrap();
        let r = query(&manager, &operator, &catalog, n).unwrap();
        assert_eq!(r.tables[1].rows[0][8].as_ref(), Some(&old));
        assert_eq!(r.tables[1].rows[0][9].as_deref(), Some("APP0001"));
        assert_eq!(r.tables[1].rows[0][3].as_deref(), Some("90"));
        assert_eq!(
            r.tables[1].rows[0][7].as_deref(),
            Some(if arguments { "MSGF_ARGUMENTS" } else { "MSGF" })
        );
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }
}
#[test]
fn rejects_bad_inputs_wrong_identity_wrong_queue_and_stale_command_without_writes() {
    let (root, manager, mut sender, operator, catalog) = fixture();
    let n = send(&manager, &sender, &catalog, "MSGTYPE(*INFO) MSG(info)");
    let path = root.path().join(".messages/state.json");
    let before = std::fs::read(&path).unwrap();
    for raw in [
        "MSGQ(QSYS/FIXMSG)",
        "MSGQ(QSYS/FIXMSG) MSGKEY(0)",
        "MSGQ(QSYS/FIXMSG) MSGKEY(01)",
        "MSGQ(QSYS/FIXMSG) MSGKEY(1) KEY(forbidden)",
        "MSGQ(QSYS/FIXMSG) MSGKEY(1) SEV(40)",
    ] {
        assert!(
            manager
                .execute(&sender, "L400DSPMDE", raw, &catalog, None)
                .is_err()
        );
    }
    sender.context.identity.profile.push_str("STALE");
    assert!(query(&manager, &sender, &catalog, n).is_err());
    let queue = root.path().join("QSYS/FIXMSG");
    let old_id = xattr::get(&queue, object::L400_ID_ATTR).unwrap().unwrap();
    xattr::set(&queue, object::L400_ID_ATTR, b"fresh-fixture-replacement").unwrap();
    assert!(query(&manager, &operator, &catalog, n).is_err());
    xattr::set(&queue, object::L400_ID_ATTR, &old_id).unwrap();
    xattr::set(
        &root.path().join("QSYS/L400DSPMDE"),
        "user.l400.cmd.schema",
        b"92",
    )
    .unwrap();
    assert!(query(&manager, &operator, &catalog, n).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), before);
}
#[test]
fn removed_message_does_not_reconstruct_from_retired_receipts() {
    let (root, manager, sender, operator, catalog) = fixture();
    let n = send(
        &manager,
        &sender,
        &catalog,
        "MSGTYPE(*INFO) SEV(99) MSG(private)",
    );
    let mut store = manager.store().unwrap();
    let message = store.get(n).unwrap().unwrap().clone();
    store
        .acknowledge(&message.queue_id, n, message.sender.clone(), "fixture-ack")
        .unwrap();
    store
        .retire(&message.queue_id, n, message.sender, "fixture-remove")
        .unwrap();
    drop(store);
    let path = root.path().join(".messages/state.json");
    let before = std::fs::read(&path).unwrap();
    assert!(query(&manager, &operator, &catalog, n).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), before);
}
#[test]
fn info_diag_and_unrecorded_legacy_ack_time_preserve_absence() {
    for kind in [Kind::Informational, Kind::Diagnostic] {
        let actor = Actor {
            uid: 42,
            profile: "FIXTURE".into(),
            job: "fixture-job".into(),
        };
        let message = Inquiry {
            source: Source::Inline,
            kind,
            severity: 0,
            number: 1,
            queue_id: "fixture".into(),
            sender: actor.clone(),
            key: "not-exposed".into(),
            text: "body".into(),
            reply: None,
            acknowledgement: Some(crate::messaging::Acknowledgement {
                actor,
                key: "not-exposed".into(),
            }),
            acknowledged_at_ms: None,
        };
        let r = decisions(&message);
        assert_eq!(r.rows.len(), 2);
        assert!(r.rows[1][10].is_none());
        assert!(r.rows[0][8].is_none() && r.rows[0][9].is_none());
    }
}
