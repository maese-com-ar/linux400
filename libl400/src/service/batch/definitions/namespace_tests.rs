//! Actual read-only producer/load/display on private synthetic catalog inputs.
//! No publication command, journal, Scheduler, dispatch or installed runtime.
use super::*;
use crate::service::batch::registry::qualified_tests::{Fixture, definition};
use serde_json::json;
fn fixture() -> Fixture {
    let f = Fixture::new();
    definition(
        &f,
        "APPA/CLASS",
        "*CLS",
        json!({"version":1,"cpu_seconds":1,"memory_mb":64,"elapsed_seconds":1}),
    );
    f
}
fn fields(queue: &str) -> std::collections::BTreeMap<String, String> {
    [
        ("JOBQ".into(), queue.into()),
        ("CLS".into(), "APPA/CLASS".into()),
        ("CURLIB".into(), "APPA".into()),
        ("INLLIBL".into(), "APPA QSYS".into()),
    ]
    .into()
}
fn request(command: &str, args: &str) -> Request {
    Request {
        version: PROTOCOL_VERSION,
        command: command.into(),
        arguments: crate::cl::tokenize(args).unwrap(),
        structured: true,
    }
}
#[test]
fn qualified_producer_reads_exact_queue_class_and_admits_and_displays_without_changing_caller() {
    let f = fixture();
    for (n, queue, id) in [
        ("A", "APPA/WORK", "id-APPA-WORK"),
        ("B", "APPB/WORK", "id-APPB-WORK"),
    ] {
        let d = new_jobd(&f.session, &fields(queue)).unwrap();
        assert_eq!(d.version, 5);
        assert_eq!(d.queue, queue);
        assert_eq!(d.queue_id.as_deref(), Some(id));
        assert!(d.aging_step.is_none());
        let name = format!("APPA/JOBD{n}");
        let (path, bytes) = definition(&f, &name, "*JOBD", serde_json::to_value(&d).unwrap());
        let (context, admitted) = admission(&f.session, Some(&name)).unwrap();
        let (loaded, policy) = admitted.unwrap();
        assert_eq!(loaded, d);
        assert_eq!(context.identity, f.session.context.identity);
        assert_eq!(context.root, f.session.context.root);
        assert_eq!(context.current_library, "APPA");
        assert_eq!(context.library_list, ["QTEMP", "APPA", "QSYS"]);
        assert_eq!(policy.class, d.class);
        assert_eq!(policy.jobd.digest, crate::spool::digest(&bytes));
        let response = command(
            &f.session,
            &request("L400DSPJOBD", &format!("JOBD({name})")),
        )
        .unwrap();
        assert_eq!(
            serde_json::from_str::<JobDefinition>(&response.message).unwrap(),
            d
        );
        assert_eq!(fs::read(path).unwrap(), bytes);
    }
    assert!(
        f.session.database.is_none()
            && f.session.batch.is_none()
            && f.session.interactive_log.is_none()
    );
    for dir in [".catalog-pending", ".catalog-stage", ".catalog-audit"] {
        assert_eq!(fs::read_dir(f.root.path().join(dir)).unwrap().count(), 0);
    }
    assert!(!f.root.path().join(".scheduler").exists());
}
#[test]
fn old_producer_versions_remain_bare_and_qualified_revisions_keep_explicit_version() {
    let f = fixture();
    for (queue, aging, version) in [
        ("WORK", None, 2),
        ("WORK", Some("5"), 4),
        ("QSYS/WORK", None, 5),
        ("APPA/WORK", Some("5"), 5),
    ] {
        let mut inputs = fields(queue);
        if let Some(aging) = aging {
            inputs.insert("AGESTEP".into(), aging.into());
        }
        let d = new_jobd(&f.session, &inputs).unwrap();
        assert_eq!(d.version, version);
        shape(&d).unwrap();
        let mut revision = d.clone();
        revision.previous = Some(DefinitionRef {
            spec: "APPA/PREV".into(),
            id: "prior-id".into(),
            digest: "a".repeat(64),
        });
        revision.version = jobd_version(&revision.queue, revision.aging_step, true);
        shape(&revision).unwrap();
        assert_eq!(revision.version, if version == 2 { 3 } else { version });
        assert_eq!(revision.queue_id, d.queue_id);
        assert_eq!(revision.class, d.class);
    }
}
#[test]
fn version_namespace_pin_and_aging_contracts_reject_silent_format_changes() {
    let f = fixture();
    let d = new_jobd(&f.session, &fields("APPA/WORK")).unwrap();
    let mut variants = vec![];
    let mut bad = d.clone();
    bad.version = 2;
    variants.push(bad);
    let mut bad = d.clone();
    bad.queue = "WORK".into();
    variants.push(bad);
    let mut bad = d.clone();
    bad.queue_id = None;
    variants.push(bad);
    let mut bad = d.clone();
    bad.version = 6;
    variants.push(bad);
    let mut bad = d.clone();
    bad.aging_step = Some(0);
    variants.push(bad);
    let mut bad = d.clone();
    bad.queue = "QTEMP/WORK".into();
    variants.push(bad);
    for bad in variants {
        assert!(shape(&bad).is_err());
    }
    let mut old = new_jobd(&f.session, &fields("WORK")).unwrap();
    old.version = 4;
    assert!(shape(&old).is_err());
    for q in ["QTEMP/WORK", "APPA/../WORK", "*LIBL/WORK", "MISSING/WORK"] {
        assert!(new_jobd(&f.session, &fields(q)).is_err());
    }
}
#[test]
fn replacement_queue_or_class_never_refreshes_the_pinned_default_or_definition_bytes() {
    let f = fixture();
    let d = new_jobd(&f.session, &fields("APPA/WORK")).unwrap();
    let (path, bytes) = definition(&f, "APPA/DESC", "*JOBD", serde_json::to_value(&d).unwrap());
    xattr::set(
        f.root.path().join("APPA/WORK"),
        object::L400_ID_ATTR,
        b"replaced",
    )
    .unwrap();
    assert!(admission(&f.session, Some("APPA/DESC")).is_err());
    xattr::set(
        f.root.path().join("APPA/WORK"),
        object::L400_ID_ATTR,
        b"id-APPA-WORK",
    )
    .unwrap();
    fs::write(
        f.root.path().join("APPA/CLASS"),
        serde_json::to_vec(
            &json!({"version":1,"cpu_seconds":2,"memory_mb":64,"elapsed_seconds":1}),
        )
        .unwrap(),
    )
    .unwrap();
    assert!(admission(&f.session, Some("APPA/DESC")).is_err());
    assert_eq!(fs::read(path).unwrap(), bytes);
}
#[test]
fn actual_command_rejects_identity_override_before_reaching_publication() {
    let f = fixture();
    assert!(command(&f.session,&request("L400CRTJOBD","JOBD(APPA/DESC) CLS(APPA/CLASS) JOBQ(APPA/WORK) CURLIB(APPA) INLLIBL(APPA QSYS) USER(ROOT)")).is_err());
    assert!(!f.root.path().join("APPA/DESC").exists());
    for dir in [".catalog-pending", ".catalog-stage", ".catalog-audit"] {
        assert_eq!(fs::read_dir(f.root.path().join(dir)).unwrap().count(), 0);
    }
}

#[test]
fn actual_sbmjob_namespace_selector_checks_default_pin_and_preserves_explicit_override_without_claiming()
 {
    use crate::scheduler::{
        JobQueue, QueueBinding, Snapshot, Subsystem,
        registry::{Reference, Registry},
    };
    let f = fixture();
    let a = new_jobd(&f.session, &fields("APPA/WORK")).unwrap();
    let mut r = Registry::default();
    for lib in ["QSYS", "APPA", "APPB"] {
        let s = Reference::new(&format!("{lib}/SBS"), &format!("id-{lib}-SBS")).unwrap();
        let q = Reference::new(&format!("{lib}/WORK"), &format!("id-{lib}-WORK")).unwrap();
        r.register_subsystem(&s, 2).unwrap();
        r.register_queue(&q, &s, 2).unwrap();
    }
    let before = r.encode_cold().unwrap();
    assert_eq!(
        queue_key(r.snapshot(), None, Some(&a)).unwrap(),
        "APPA/WORK"
    );
    assert_eq!(
        queue_key(r.snapshot(), Some("APPB/WORK"), Some(&a)).unwrap(),
        "APPB/WORK"
    );
    let bare = new_jobd(&f.session, &fields("WORK")).unwrap();
    assert_eq!(
        queue_key(r.snapshot(), None, Some(&bare)).unwrap(),
        "QSYS/WORK"
    );
    let mut old = Snapshot::default();
    old.subsystems.insert(
        "SBS".into(),
        Subsystem {
            active: false,
            max_active: 2,
        },
    );
    old.queues.insert(
        "WORK".into(),
        JobQueue {
            subsystem: "SBS".into(),
            held: true,
            max_active: 2,
        },
    );
    old.catalog_subsystems
        .insert("SBS".into(), "id-QSYS-SBS".into());
    old.catalog_queues.insert(
        "WORK".into(),
        QueueBinding {
            queue: "WORK".into(),
            queue_id: "id-QSYS-WORK".into(),
            subsystem: "SBS".into(),
            subsystem_id: "id-QSYS-SBS".into(),
        },
    );
    Registry::read(&serde_json::to_vec(&old).unwrap()).unwrap();
    assert_eq!(queue_key(&old, None, Some(&bare)).unwrap(), "WORK");
    let explicit_qsys = new_jobd(&f.session, &fields("QSYS/WORK")).unwrap();
    assert_eq!(queue_key(&old, None, Some(&explicit_qsys)).unwrap(), "WORK");
    assert!(queue_key(&old, None, Some(&a)).is_err());
    let mut stale = a.clone();
    stale.queue_id = Some("replacement".into());
    assert!(queue_key(r.snapshot(), None, Some(&stale)).is_err());
    let mut unpinned = bare.clone();
    unpinned.version = 1;
    unpinned.queue_id = None;
    assert!(queue_key(r.snapshot(), None, Some(&unpinned)).is_err());
    assert!(queue_key(r.snapshot(), Some("QTEMP/WORK"), Some(&a)).is_err());
    assert_eq!(r.encode_cold().unwrap(), before);
    assert_eq!(r.snapshot().next_number, 1);
    assert!(r.snapshot().jobs.is_empty());
}
