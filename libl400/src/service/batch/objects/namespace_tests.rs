//! Actual lifecycle location/rights/review plus registry/query consumers. No
//! create/delete command, journal, store open, dispatch, signals or recovery.
use super::*;
use crate::scheduler::{
    JobQueue, Snapshot, Subsystem,
    registry::{Reference, Registry},
};
use crate::service::batch::registry::qualified_tests::Fixture;
use std::collections::BTreeMap;
#[test]
fn location_review_registration_and_actual_query_use_exact_libraries_and_emit_console_response() {
    let f = Fixture::new();
    let mut r = Registry::default();
    for lib in ["QSYS", "APPA", "APPB"] {
        let mut refs = vec![];
        for (name, kind) in [("SBS", "*SBSD"), ("WORK", "*JOBQ")] {
            let spec = format!("{lib}/{name}");
            let (q, path) = location(&f.session, &spec).unwrap();
            assert_eq!(path, f.root.path().join(&spec));
            let key = crate::scheduler::registry::exact_key(r.snapshot(), q.as_str()).unwrap();
            let id = reviewed(&f.session, &key, kind, &format!("id-{lib}-{name}")).unwrap();
            refs.push(Reference::new(&key, &id).unwrap());
        }
        r.register_subsystem(&refs[0], 2).unwrap();
        r.register_queue(&refs[1], &refs[0], 2).unwrap();
    }
    let s = Reference::new("APPA/SBS", "id-APPA-SBS").unwrap();
    let q = Reference::new("APPA/WORK", "id-APPA-WORK").unwrap();
    r.configure_subsystem(
        &s,
        Subsystem {
            active: true,
            max_active: 3,
        },
    )
    .unwrap();
    r.configure_queue(
        &q,
        JobQueue {
            subsystem: "APPA/SBS".into(),
            held: false,
            max_active: 4,
        },
    )
    .unwrap();
    let before = r.encode_cold().unwrap();
    let list =
        super::super::registry::command(&f.session, r.snapshot(), "L400WRKSBS", &BTreeMap::new())
            .unwrap();
    let fields = [
        ("SBS".into(), "APPA/SBS".into()),
        ("OBJID".into(), "id-APPA-SBS".into()),
    ]
    .into();
    let detail =
        super::super::registry::command(&f.session, r.snapshot(), "L400DSPSBS", &fields).unwrap();
    assert_eq!(list.tables[0].rows.len(), 3);
    assert_eq!(detail.tables[1].rows[0][0].as_deref(), Some("APPA/WORK"));
    assert_eq!(detail.tables[1].rows[0][2].as_deref(), Some("RELEASED"));
    assert_eq!(r.encode_cold().unwrap(), before);
    if let Ok(dir) = std::env::var("L400_REGISTRY_EVIDENCE_DIR") {
        fs::write(
            std::path::Path::new(&dir).join("lifecycle-service-responses.json"),
            serde_json::to_vec_pretty(&vec![list, detail]).unwrap(),
        )
        .unwrap();
    }
    assert!(!f.root.path().join(".scheduler").exists());
    for dir in [".catalog-pending", ".catalog-stage", ".catalog-audit"] {
        assert_eq!(fs::read_dir(f.root.path().join(dir)).unwrap().count(), 0);
    }
}
#[test]
fn bootstrap_is_protected_only_in_qsys_and_legacy_spelling_is_preserved_for_writers() {
    let f = Fixture::new();
    let old = Snapshot::default();
    let new = Registry::default();
    for sys in ["QBATCH", "QBATCHSBS"] {
        assert!(location(&f.session, &format!("QSYS/{sys}")).is_err());
        assert!(location(&f.session, &format!("APPA/{sys}")).is_ok());
        let q = format!("QSYS/{sys}");
        assert_eq!(
            crate::scheduler::registry::exact_key(&old, &q).unwrap(),
            sys
        );
        assert_eq!(
            crate::scheduler::registry::exact_key(new.snapshot(), &q).unwrap(),
            q
        );
    }
    assert_eq!(
        crate::scheduler::registry::exact_key(&old, "QSYS/lower").unwrap(),
        "lower"
    );
    assert!(crate::scheduler::registry::exact_key(&old, "APPA/SBS").is_err());
    assert_eq!(
        crate::scheduler::registry::exact_key(new.snapshot(), "APPA/lower").unwrap(),
        "APPA/lower"
    );
    assert_eq!(
        crate::scheduler::registry::control_key(&old, "work").unwrap(),
        "WORK"
    );
    assert_eq!(
        crate::scheduler::registry::control_key(new.snapshot(), "work").unwrap(),
        "QSYS/WORK"
    );
    assert_eq!(
        crate::scheduler::registry::control_key(new.snapshot(), "APPA/lower").unwrap(),
        "APPA/lower"
    );
}
#[test]
fn target_library_change_and_object_review_are_required_without_granting_any_new_rights() {
    let f = Fixture::new();
    assert!(reviewed(&f.session, "APPA/WORK", "*JOBQ", "wrong-id").is_err());
    for value in [
        "WORK",
        "QTEMP/WORK",
        "APPA/../WORK",
        "APPA/WORK/X",
        "*LIBL/WORK",
    ] {
        assert!(location(&f.session, value).is_err());
    }
    let lib = f.root.path().join("APPA");
    let (uid, _) = crate::identity::named_account("DAEMON").unwrap().unwrap();
    assert_ne!(uid, f.session.peer.uid);
    xattr::set(&lib, object::L400_OWNER_ATTR, b"DAEMON").unwrap();
    xattr::set(
        &lib,
        object::L400_OWNER_UID_ATTR,
        uid.to_string().as_bytes(),
    )
    .unwrap();
    auth::set_object_authorities(
        &lib,
        &[
            (
                f.session.context.identity.profile.clone(),
                L400Authority::Use,
            ),
            ("*PUBLIC".into(), L400Authority::Exclude),
        ]
        .into(),
    )
    .unwrap();
    assert!(location(&f.session, "APPA/NEW").is_err());
    assert!(location(&f.session, "APPB/NEW").is_ok());
    std::os::unix::fs::symlink(f.root.path().join("APPB"), f.root.path().join("ALIAS")).unwrap();
    assert!(location(&f.session, "ALIAS/NEW").is_err());
}
