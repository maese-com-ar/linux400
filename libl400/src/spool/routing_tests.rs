//! Ordinary completed metadata operations; no writer, crash, fault or recovery tests.
use super::*;
fn queue(n: u32) -> QueueRef {
    QueueRef {
        object_id: format!("route-queue-{n}"),
        library: "QGPL".into(),
        name: format!("OUT{n}"),
    }
}
fn actor() -> Actor {
    Actor {
        uid: 1234,
        profile: "SYNTHETIC".into(),
        session: SessionId::try_from("00000000000000000000000000001234".to_string()).unwrap(),
        job: Some(42),
    }
}
#[test]
fn routing_keeps_admission_domain_payload_identity_and_hold_across_normal_close() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("spool");
    let mut store = Store::open(&dir).unwrap();
    let original = store
        .admit(queue(1), actor(), "same", "REPORT", "exact body\n", true)
        .unwrap();
    let second = store
        .admit(queue(2), actor(), "same", "REPORT", "second body", false)
        .unwrap();
    store.hold_queue(queue(2), true).unwrap();
    let moved = store.route(original.number, queue(2)).unwrap();
    let mut expected = original.clone();
    expected.queue = queue(2).object_id;
    assert_eq!(moved, expected);
    assert!(store.queue(&moved.queue).unwrap().unwrap().held);
    assert_eq!(
        store
            .admit(
                queue(1),
                actor(),
                "same",
                "REPORT",
                &original.content,
                false
            )
            .unwrap(),
        moved
    );
    assert_eq!(
        store
            .admit(queue(2), actor(), "same", "REPORT", &second.content, false)
            .unwrap(),
        second
    );
    assert!(
        store
            .admit(queue(1), actor(), "same", "REPORT", "changed", false)
            .is_err()
    );
    drop(store); // normal completed close, not a crash/recovery scenario
    let mut store = Store::open(&dir).unwrap();
    assert_eq!(store.file(original.number).unwrap(), &expected);
    let back = store.route(original.number, queue(1)).unwrap();
    assert_eq!(back, original);
    assert_eq!(store.files().unwrap().len(), 2);
}
#[test]
fn routing_rejects_unready_states_without_registering_destination_or_mutating_snapshot() {
    for state in [
        State::Writing,
        State::Interrupted,
        State::Delivered,
        State::Cancelled,
    ] {
        let root = tempfile::tempdir().unwrap();
        let mut store = Store::open(&root.path().join("spool")).unwrap();
        let file = store
            .admit(queue(1), actor(), "one", "REPORT", "body", false)
            .unwrap();
        // Isolated state-guard input only. No claim, executor, persisted in-flight
        // state, receipt fabrication, reopen or recovery is performed.
        store.state.files[0].state = state;
        let before = serde_json::to_vec(&store.state).unwrap();
        let disk = fs::read(root.path().join("spool/state.json")).unwrap();
        assert!(store.route(file.number, queue(2)).is_err());
        assert_eq!(serde_json::to_vec(&store.state).unwrap(), before);
        assert_eq!(
            fs::read(root.path().join("spool/state.json")).unwrap(),
            disk
        );
    }
}
#[test]
fn routing_rejects_unknown_file_invalid_queue_and_rebound_identity_atomically() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("spool");
    let mut store = Store::open(&dir).unwrap();
    let file = store
        .admit(queue(1), actor(), "one", "REPORT", "body", false)
        .unwrap();
    store.hold_queue(queue(2), false).unwrap();
    let before = fs::read(dir.join("state.json")).unwrap();
    let mut rebound = queue(2);
    rebound.name = "OTHER".into();
    let mut invalid = queue(3);
    invalid.name = "../BAD".into();
    for (n, q) in [
        (999, queue(3)),
        (file.number, rebound),
        (file.number, invalid),
    ] {
        assert!(store.route(n, q).is_err());
        assert_eq!(fs::read(dir.join("state.json")).unwrap(), before);
    }
    assert_eq!(store.route(file.number, queue(1)).unwrap(), file);
}
