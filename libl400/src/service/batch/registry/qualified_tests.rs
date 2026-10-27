//! Finite catalog fixtures: direct query handlers, no Scheduler/worker/dispatcher.
use super::*;
use crate::scheduler::registry::{Reference, Registry};
use std::{os::unix::fs::OpenOptionsExt, sync::atomic::AtomicBool};

pub(in crate::service::batch) struct Fixture {
    pub(in crate::service::batch) root: tempfile::TempDir,
    pub(in crate::service::batch) session: Session,
    registry: Registry,
}
impl Fixture {
    pub(in crate::service::batch) fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        crate::bootstrap_l400_root(root.path()).unwrap();
        for name in [
            ".jobs",
            ".catalog-pending",
            ".catalog-stage",
            ".catalog-audit",
        ] {
            crate::service::private_directory(&root.path().join(name)).unwrap();
        }
        let peer = PeerCredentials {
            pid: std::process::id() as i32,
            uid: unsafe { libc::geteuid() },
            gid: unsafe { libc::getegid() },
        };
        let session = Session::create(root.path(), peer, None).unwrap();
        let mut this = Self {
            root,
            session,
            registry: Registry::default(),
        };
        for lib in ["QSYS", "APPA", "APPB"] {
            let path = this.root.path().join(lib);
            if !path.exists() {
                fs::create_dir(&path).unwrap();
            }
            crate::context::with_context(&this.session.context, || {
                crate::catalog_object(&path, "*LIB", Some("LIB"), None)
            })
            .unwrap();
            for (object, kind) in [("SBS", "*SBSD"), ("WORK", "*JOBQ")] {
                let name = format!("{lib}/{object}");
                let path = this.root.path().join(&name);
                fs::write(&path, b"synthetic catalog only").unwrap();
                crate::context::with_context(&this.session.context, || {
                    crate::catalog_object(&path, kind, None, None)
                })
                .unwrap();
                let id = format!("id-{lib}-{object}");
                xattr::set(&path, crate::object::L400_ID_ATTR, id.as_bytes()).unwrap();
            }
            let s = this.reference(&format!("{lib}/SBS"), "*SBSD");
            let q = this.reference(&format!("{lib}/WORK"), "*JOBQ");
            this.registry.register_subsystem(&s, 2).unwrap();
            this.registry.register_queue(&q, &s, 2).unwrap();
        }
        this
    }
    fn reference(&self, name: &str, kind: &str) -> Reference {
        Reference::new(
            name,
            &catalog_identity(self.root.path(), name, kind).unwrap(),
        )
        .unwrap()
    }
    fn run(&self, name: Option<&str>, id: Option<&str>) -> io::Result<Response> {
        let mut fields = BTreeMap::new();
        if let Some(name) = name {
            fields.insert("SBS".into(), name.into());
        }
        if let Some(id) = id {
            fields.insert("OBJID".into(), id.into());
        }
        command(
            &self.session,
            self.registry.snapshot(),
            if name.is_some() {
                "L400DSPSBS"
            } else {
                "L400WRKSBS"
            },
            &fields,
        )
    }
}
#[test]
fn qualified_homonyms_use_actual_catalog_handler_and_emit_console_contract() {
    let mut f = Fixture::new();
    let subsystem = f.reference("APPA/SBS", "*SBSD");
    let queue = f.reference("APPA/WORK", "*JOBQ");
    f.registry
        .configure_subsystem(
            &subsystem,
            crate::scheduler::Subsystem {
                active: true,
                max_active: 3,
            },
        )
        .unwrap();
    f.registry
        .configure_queue(
            &queue,
            crate::scheduler::JobQueue {
                subsystem: subsystem.name.as_str().into(),
                held: false,
                max_active: 4,
            },
        )
        .unwrap();
    let before = f.registry.encode_cold().unwrap();
    let list = f.run(None, None).unwrap();
    assert_eq!(list.tables[0].rows.len(), 3);
    let detail = f.run(Some("APPA/SBS"), Some("id-APPA-SBS")).unwrap();
    assert_eq!(detail.tables[1].rows.len(), 1);
    assert_eq!(detail.tables[0].rows[0][2].as_deref(), Some("ACTIVE"));
    assert_eq!(detail.tables[0].rows[0][3].as_deref(), Some("3"));
    assert_eq!(detail.tables[1].rows[0][2].as_deref(), Some("RELEASED"));
    assert_eq!(detail.tables[1].rows[0][3].as_deref(), Some("4"));
    assert_eq!(detail.tables[1].rows[0][0].as_deref(), Some("APPA/WORK"));
    assert_eq!(detail.tables[1].rows[0][4].as_deref(), Some("APPA/SBS"));
    for name in ["SBS", "QTEMP/SBS", "APPA/../SBS", "*LIBL/SBS", "APPC/SBS"] {
        assert!(f.run(Some(name), None).is_err(), "{name}");
    }
    assert!(f.run(Some("APPB/SBS"), Some("id-APPA-SBS")).is_err());
    assert_eq!(f.registry.encode_cold().unwrap(), before);
    if let Ok(dir) = std::env::var("L400_REGISTRY_EVIDENCE_DIR") {
        fs::write(
            Path::new(&dir).join("qualified-service-responses.json"),
            serde_json::to_vec_pretty(&vec![list, detail]).unwrap(),
        )
        .unwrap();
    }
    assert!(
        f.session.batch.is_none()
            && f.session.database.is_none()
            && f.session.interactive_log.is_none()
    );
    assert!(!f.root.path().join(".scheduler").exists());
}
#[test]
fn old_schema_query_and_object_resolution_remain_qsys_only() {
    let f = Fixture::new();
    let mut old = serde_json::to_value(f.registry.snapshot()).unwrap();
    // Use only QSYS entries and strip precisely that legacy namespace.
    for key in [
        "subsystems",
        "catalog_subsystems",
        "queues",
        "catalog_queues",
    ] {
        let map = old[key].as_object_mut().unwrap();
        map.retain(|name, _| name.starts_with("QSYS/"));
        *map = std::mem::take(map)
            .into_iter()
            .map(|(name, mut value)| {
                if key == "queues" {
                    value["subsystem"] = "SBS".into();
                }
                if key == "catalog_queues" {
                    value["queue"] = "WORK".into();
                    value["subsystem"] = "SBS".into();
                }
                (name.strip_prefix("QSYS/").unwrap().into(), value)
            })
            .collect();
    }
    old["version"] = 16.into();
    let snapshot: Snapshot = serde_json::from_value(old).unwrap();
    Registry::read(&serde_json::to_vec(&snapshot).unwrap()).unwrap();
    let args = [("SBS".into(), "QSYS/SBS".into())].into();
    let r = command(&f.session, &snapshot, "L400DSPSBS", &args).unwrap();
    assert_eq!(r.tables[1].rows[0][0].as_deref(), Some("QSYS/WORK"));
    assert!(
        command(
            &f.session,
            &snapshot,
            "L400DSPSBS",
            &[("SBS".into(), "APPA/SBS".into())].into()
        )
        .is_err()
    );
    assert_eq!(
        catalog_identity(f.root.path(), "WORK", "*JOBQ").unwrap(),
        "id-QSYS-WORK"
    );
    assert_eq!(
        catalog_identity(f.root.path(), "APPA/WORK", "*JOBQ").unwrap(),
        "id-APPA-WORK"
    );
}
#[test]
fn replacement_alias_or_cancellation_never_adopts_or_returns_partial_result() {
    let f = Fixture::new();
    xattr::set(
        f.root.path().join("APPA/SBS"),
        crate::object::L400_ID_ATTR,
        b"replacement",
    )
    .unwrap();
    assert!(f.run(Some("APPA/SBS"), None).is_err());
    assert_eq!(f.run(None, None).unwrap().tables[0].rows.len(), 2);
    let original = f.root.path().join("APPB/WORK");
    let moved = f.root.path().join("APPB/SAVED");
    fs::rename(&original, &moved).unwrap();
    std::os::unix::fs::symlink(&moved, &original).unwrap();
    assert!(
        f.run(Some("APPB/SBS"), None).unwrap().tables[1]
            .rows
            .is_empty()
    );
    let flag = Arc::new(AtomicBool::new(true));
    crate::cancellation::scope(flag, || assert!(f.run(None, None).is_err()));
    assert_eq!(f.run(None, None).unwrap().tables[0].rows.len(), 2);
}
#[test]
fn actual_authorities_are_checked_at_both_library_and_object_boundaries() {
    let f = Fixture::new();
    let (uid, _) = crate::identity::named_account("DAEMON").unwrap().unwrap();
    assert_ne!(uid, f.session.peer.uid);
    for name in ["APPA", "APPA/WORK"] {
        let path = f.root.path().join(name);
        xattr::set(&path, crate::object::L400_OWNER_ATTR, b"DAEMON").unwrap();
        xattr::set(
            &path,
            crate::object::L400_OWNER_UID_ATTR,
            uid.to_string().as_bytes(),
        )
        .unwrap();
        crate::auth::set_object_authorities(
            &path,
            &[
                (
                    f.session.context.identity.profile.clone(),
                    crate::auth::L400Authority::Exclude,
                ),
                ("*PUBLIC".into(), crate::auth::L400Authority::Exclude),
            ]
            .into(),
        )
        .unwrap();
    }
    assert!(f.run(Some("APPA/SBS"), None).is_err());
    let path = f.root.path().join("APPA");
    crate::auth::set_object_authorities(
        &path,
        &[
            (
                f.session.context.identity.profile.clone(),
                crate::auth::L400Authority::Use,
            ),
            ("*PUBLIC".into(), crate::auth::L400Authority::Exclude),
        ]
        .into(),
    )
    .unwrap();
    assert!(
        f.run(Some("APPA/SBS"), None).unwrap().tables[1]
            .rows
            .is_empty()
    );
    assert_eq!(
        f.run(Some("APPB/SBS"), None).unwrap().tables[1].rows.len(),
        1
    );
}

pub(in crate::service::batch) fn definition(
    f: &Fixture,
    name: &str,
    kind: &str,
    value: serde_json::Value,
) -> (std::path::PathBuf, Vec<u8>) {
    use std::io::Write;
    let path = f.root.path().join(name);
    let bytes = serde_json::to_vec(&value).unwrap();
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .unwrap()
        .write_all(&bytes)
        .unwrap();
    crate::context::with_context(&f.session.context, || {
        crate::catalog_object(&path, kind, None, None)
    })
    .unwrap();
    (path, bytes)
}
#[test]
fn immutable_jobd_and_routing_dependency_scans_keep_legacy_qsys_meaning_and_bytes() {
    use serde_json::json;
    let f = Fixture::new();
    let class = json!({"spec":"APPA/CLASS", "id":"class-id", "digest":"a".repeat(64)});
    let (jobd, jb) = definition(
        &f,
        "APPA/JOBD",
        "*JOBD",
        json!({
            "version":1,"queue":"WORK", "priority":50, "current_library":"APPA", "library_list":["APPA"],"class":class,
        }),
    );
    let (routing, rb) = definition(
        &f,
        "APPA/RULE",
        "*RTGE",
        json!({
            "version":1,"subsystem":"SBS", "subsystem_id":"id-QSYS-SBS", "sequence":10,
            "comparison":"*ANY", "class":class, "limits":{"version":1,"cpu_seconds":1,"memory_mb":64,"elapsed_seconds":1},
        }),
    );
    assert!(super::super::definitions::references_queue(f.root.path(), "QSYS/WORK").unwrap());
    assert!(super::super::definitions::references_queue(f.root.path(), "WORK").unwrap());
    assert!(!super::super::definitions::references_queue(f.root.path(), "APPA/WORK").unwrap());
    assert!(
        super::super::definitions::routing::references_subsystem(
            f.root.path(),
            "QSYS/SBS",
            "id-QSYS-SBS"
        )
        .unwrap()
    );
    assert!(
        !super::super::definitions::routing::references_subsystem(
            f.root.path(),
            "APPB/SBS",
            "id-APPB-SBS"
        )
        .unwrap()
    );
    // Legacy name protection is conservative even after replacement. No refresh.
    xattr::set(
        f.root.path().join("QSYS/WORK"),
        crate::object::L400_ID_ATTR,
        b"replaced-queue",
    )
    .unwrap();
    assert!(super::super::definitions::references_queue(f.root.path(), "QSYS/WORK").unwrap());
    assert_eq!(fs::read(jobd).unwrap(), jb);
    assert_eq!(fs::read(routing).unwrap(), rb);
}
