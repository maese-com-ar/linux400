//! Explicit catalog and registry phases; no cross-store adoption or implicit start.
use super::super::{Request, Response, ResultTable, Session, filesystem};
use super::{Manager, catalog_identity, locked};
use crate::{
    auth::{self, L400Authority},
    object,
    scheduler::QueueBinding,
};
use std::{fs, io};

fn invalid(s: impl ToString) -> io::Error {
    io::Error::other(s.to_string())
}

pub(in crate::service) fn handles(command: &str) -> bool {
    matches!(
        command,
        "L400CRTSBSD"
            | "L400CRTJOBQ"
            | "L400ADDSBSD"
            | "L400ADDJOBQE"
            | "L400RMVSBSD"
            | "L400RMVJOBQE"
            | "L400DLTSBSD"
            | "L400DLTJOBQ"
    )
}
/// Pure preparation of an owned catalog location under the existing authority
/// model; the actual command still owns all journal/registry mutation phases.
fn location(
    session: &Session,
    spec: &str,
) -> io::Result<(
    crate::scheduler::registry::QualifiedName,
    std::path::PathBuf,
)> {
    let qualified = crate::scheduler::registry::QualifiedName::parse(spec)?;
    let (library, object) = qualified.as_str().split_once('/').unwrap();
    if library == "QSYS" && ["QBATCH", "QBATCHSBS"].contains(&object) {
        return Err(invalid(
            "Bootstrap batch objects retain their registry lifecycle",
        ));
    }
    let library = session.context.root.join(library);
    if !fs::symlink_metadata(&library)?.is_dir()
        || object::describe_object(&library).map_err(invalid)?.objtype != "*LIB"
        || !auth::check_authority_for_identity(
            &library,
            &session.context.identity,
            L400Authority::Use,
        )
        .map_err(invalid)?
        || !auth::check_authority_for_identity(
            &library,
            &session.context.identity,
            L400Authority::Change,
        )
        .map_err(invalid)?
    {
        return Err(invalid(
            "Batch lifecycle requires real target library *CHANGE",
        ));
    }
    let path = library.join(object);
    Ok((qualified, path))
}

fn reviewed(session: &Session, name: &str, kind: &str, expected: &str) -> io::Result<String> {
    Manager::authority(session, name, kind, L400Authority::All)?;
    let id = catalog_identity(&session.context.root, name, kind)?;
    if id != expected {
        return Err(invalid("Reviewed batch object identity changed"));
    }
    Ok(id)
}
pub(in crate::service) fn command(
    manager: &Manager,
    session: &Session,
    request: &Request,
) -> io::Result<Response> {
    if session.context.root != manager.root
        || crate::identity::account_identity(session.peer.uid, session.peer.gid)?
            != session.context.identity
    {
        return Err(invalid("Current authenticated batch peer required"));
    }
    crate::cl::validate_arguments(&request.arguments).map_err(invalid)?;
    if request
        .arguments
        .iter()
        .any(|t| crate::cl::named_argument(t).ok().flatten().is_none())
    {
        return Err(invalid("Batch lifecycle requires keyword parameters"));
    }
    let fields = crate::cl::parse_fields(&request.arguments.join(" ")).map_err(invalid)?;
    let command = request.command.trim().to_ascii_uppercase();
    let queue = matches!(
        command.as_str(),
        "L400CRTJOBQ" | "L400ADDJOBQE" | "L400RMVJOBQE" | "L400DLTJOBQ"
    );
    let key = if queue { "JOBQ" } else { "SBS" };
    let kind = if queue { "*JOBQ" } else { "*SBSD" };
    let create = command.starts_with("L400CRT");
    let delete = command.starts_with("L400DLT");
    let add = command.starts_with("L400ADD");
    let allowed: &[&str] = if create {
        &[key, "TEXT"]
    } else if delete {
        &[key, "OBJID", "CONFIRM"]
    } else if add && queue {
        &[key, "OBJID", "SBS", "SBSID", "MAXACT"]
    } else if add {
        &[key, "OBJID", "MAXACT"]
    } else {
        &[key, "OBJID"]
    };
    if fields.keys().any(|k| !allowed.contains(&k.as_str())) {
        return Err(invalid(
            "Unsupported batch lifecycle parameter; no owner/USER/path override",
        ));
    }
    let required = |k: &str| {
        fields
            .get(k)
            .filter(|v| !v.is_empty())
            .ok_or_else(|| invalid(format!("{k} required")))
    };
    let spec = required(key)?;
    let (qualified, path) = location(session, spec)?;
    let mut store = locked(&manager.store)?;
    let snapshot = store.snapshot()?;
    let target_name = crate::scheduler::registry::exact_key(snapshot, qualified.as_str())?;
    let target = target_name.as_str();
    let id = if create {
        if snapshot.queues.contains_key(target)
            || snapshot.subsystems.contains_key(target)
            || snapshot.jobs.values().any(|job| job.queue == target)
        {
            return Err(invalid("Registered batch namespace cannot be recreated"));
        }
        match fs::symlink_metadata(&path) {
            Ok(_) => return Err(invalid("Batch object already exists; no replacement")),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        let text = fields
            .get("TEXT")
            .map_or("Unregistered batch object", String::as_str);
        if text.chars().count() > 256 || text.contains('\0') {
            return Err(invalid("TEXT limited to 256 characters without NUL"));
        }
        crate::context::with_context(&session.context, || {
            filesystem::create_catalog_payload(
                &manager.root,
                &path,
                kind,
                if queue { "JOBQ" } else { "SBSD" },
                text,
                b"",
                &command,
            )
        })?;
        catalog_identity(&manager.root, target, kind)?
    } else {
        let id = reviewed(session, target, kind, required("OBJID")?)?;
        if queue && !add && super::definitions::references_queue(&manager.root, target)? {
            return Err(invalid(
                "Durable JOBD reference prevents queue detachment/deletion",
            ));
        }
        if !queue
            && !add
            && super::definitions::routing::references_subsystem(&manager.root, target, &id)?
        {
            return Err(invalid(
                "Routing reference prevents subsystem detachment/deletion",
            ));
        }
        if add {
            let max_active = fields
                .get("MAXACT")
                .map_or(Ok(1), |v| v.parse::<u32>().map_err(invalid))?;
            if !(1..=64).contains(&max_active) {
                return Err(invalid("Registration MAXACT supports 1..64"));
            }
            if queue {
                let subsystem_name =
                    crate::scheduler::registry::exact_key(snapshot, required("SBS")?)?;
                let subsystem = subsystem_name.as_str();
                let subsystem_id = reviewed(session, subsystem, "*SBSD", required("SBSID")?)?;
                if snapshot.catalog_subsystems.get(subsystem) != Some(&subsystem_id) {
                    return Err(invalid("Reviewed subsystem not registered"));
                }
                store.register_catalog_queue(
                    QueueBinding {
                        queue: target.into(),
                        queue_id: id.clone(),
                        subsystem: subsystem.into(),
                        subsystem_id,
                    },
                    max_active,
                )?;
            } else {
                store.register_catalog_subsystem(target, &id, max_active)?;
            }
        } else if delete {
            if required("CONFIRM")? != "*YES" {
                return Err(invalid(
                    "Deletion requires reviewed OBJID and CONFIRM(*YES)",
                ));
            }
            if snapshot.queues.contains_key(target)
                || snapshot.subsystems.contains_key(target)
                || snapshot
                    .catalog_queues
                    .values()
                    .any(|b| b.queue_id == id || b.subsystem_id == id)
                || snapshot.catalog_subsystems.values().any(|r| r == &id)
                || snapshot.jobs.values().any(|j| {
                    j.queue == target
                        || j.binding
                            .as_ref()
                            .is_some_and(|b| b.queue_id == id || b.subsystem_id == id)
                })
            {
                return Err(invalid(
                    "Durable registry or job history prevents namespace deletion; detach first",
                ));
            }
            crate::context::with_context(&session.context, || {
                filesystem::move_or_delete(&manager.root, &path, None)
            })?;
        } else if queue {
            store.unregister_catalog_queue(target, &id)?;
        } else {
            store.unregister_catalog_subsystem(target, &id)?;
        }
        id
    };
    Ok(Response {
        tables: vec![ResultTable {
            columns: ["OBJECT", "TYPE", "OBJECT_ID", "PHASE"]
                .into_iter()
                .map(str::to_string)
                .collect(),
            rows: vec![vec![
                Some(spec.clone()),
                Some(kind.into()),
                Some(id),
                Some(
                    if create {
                        "CATALOG_ONLY"
                    } else if add {
                        if queue {
                            "REGISTERED_HELD"
                        } else {
                            "REGISTERED_STOPPED"
                        }
                    } else if delete {
                        "DELETED"
                    } else {
                        "DETACHED"
                    }
                    .into(),
                ),
            ]],
        }],
        ..Response::status(
            "CPF0000",
            "Batch lifecycle phase committed; no implicit start, dispatch or history purge",
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::service::{PROTOCOL_VERSION, execute_request};
    use std::sync::{Arc, RwLock};
    fn run(session: &mut Session, command: &str, args: &str, catalog: &RwLock<()>) -> Response {
        execute_request(
            session,
            Request {
                version: PROTOCOL_VERSION,
                command: command.into(),
                arguments: crate::cl::tokenize(args).unwrap(),
                structured: true,
            },
            catalog,
            None,
        )
    }
    fn success(session: &mut Session, command: &str, args: &str, catalog: &RwLock<()>) -> Response {
        let r = run(session, command, args, catalog);
        assert_eq!(r.code, "CPF0000", "{}", r.message);
        r
    }
    fn create(session: &mut Session, command: &str, args: &str, catalog: &RwLock<()>) -> String {
        success(session, command, args, catalog).tables[0].rows[0][2]
            .clone()
            .unwrap()
    }
    #[test]
    fn catalog_only_creation_detachment_and_deletion_survive_restart_without_dispatch() {
        let (root, manager, mut session) = super::super::tests::fixture();
        session.batch = Some(manager.clone());
        let catalog = RwLock::new(());
        let sid = create(&mut session, "L400CRTSBSD", "SBS(QSYS/TESTSBS)", &catalog);
        let qid = create(&mut session, "L400CRTJOBQ", "JOBQ(QSYS/TESTQ)", &catalog);
        assert!(
            !manager
                .store
                .lock()
                .unwrap()
                .snapshot()
                .unwrap()
                .queues
                .contains_key("TESTQ")
        );
        assert_ne!(
            run(
                &mut session,
                "SBMJOB",
                "CMD(CALL PGM(QGPL/TRUE)) JOBQ(TESTQ)",
                &catalog
            )
            .code,
            "CPF0000"
        );
        session.batch = None;
        drop(manager);
        let manager = Manager::open(root.path()).unwrap();
        session.batch = Some(manager.clone());
        assert_eq!(
            catalog_identity(root.path(), "TESTQ", "*JOBQ").unwrap(),
            qid
        );
        assert!(
            !manager
                .store
                .lock()
                .unwrap()
                .snapshot()
                .unwrap()
                .queues
                .contains_key("TESTQ")
        );
        success(
            &mut session,
            "L400ADDSBSD",
            &format!("SBS(QSYS/TESTSBS) OBJID({sid})"),
            &catalog,
        );
        success(
            &mut session,
            "L400ADDJOBQE",
            &format!("JOBQ(QSYS/TESTQ) OBJID({qid}) SBS(QSYS/TESTSBS) SBSID({sid})"),
            &catalog,
        );
        let saved = manager.store.lock().unwrap().snapshot().unwrap().clone();
        assert!(!saved.subsystems["TESTSBS"].active);
        assert!(saved.queues["TESTQ"].held);
        assert_ne!(
            run(
                &mut session,
                "L400DLTJOBQ",
                &format!("JOBQ(QSYS/TESTQ) OBJID({qid}) CONFIRM(*YES)"),
                &catalog
            )
            .code,
            "CPF0000"
        );
        assert_ne!(
            run(
                &mut session,
                "L400RMVSBSD",
                &format!("SBS(QSYS/TESTSBS) OBJID({sid})"),
                &catalog
            )
            .code,
            "CPF0000"
        );
        assert_eq!(manager.store.lock().unwrap().snapshot().unwrap(), &saved);
        success(
            &mut session,
            "L400RMVJOBQE",
            &format!("JOBQ(QSYS/TESTQ) OBJID({qid})"),
            &catalog,
        );
        session.batch = None;
        drop(manager);
        let manager = Manager::open(root.path()).unwrap();
        session.batch = Some(manager.clone());
        assert!(
            !manager
                .store
                .lock()
                .unwrap()
                .snapshot()
                .unwrap()
                .queues
                .contains_key("TESTQ")
        );
        assert_eq!(
            catalog_identity(root.path(), "TESTQ", "*JOBQ").unwrap(),
            qid
        );
        success(
            &mut session,
            "L400DLTJOBQ",
            &format!("JOBQ(QSYS/TESTQ) OBJID({qid}) CONFIRM(*YES)"),
            &catalog,
        );
        success(
            &mut session,
            "L400RMVSBSD",
            &format!("SBS(QSYS/TESTSBS) OBJID({sid})"),
            &catalog,
        );
        success(
            &mut session,
            "L400DLTSBSD",
            &format!("SBS(QSYS/TESTSBS) OBJID({sid}) CONFIRM(*YES)"),
            &catalog,
        );
        assert!(!root.path().join("QSYS/TESTQ").exists());
        assert!(!root.path().join("QSYS/TESTSBS").exists());
        let next = create(&mut session, "L400CRTJOBQ", "JOBQ(QSYS/TESTQ)", &catalog);
        assert_ne!(next, qid);
        assert_ne!(
            run(
                &mut session,
                "L400DLTJOBQ",
                &format!("JOBQ(QSYS/TESTQ) OBJID({qid}) CONFIRM(*YES)"),
                &catalog
            )
            .code,
            "CPF0000"
        );
    }
    #[test]
    fn lifecycle_requires_review_current_authority_and_exclusive_catalog() {
        let (root, manager, mut session) = super::super::tests::fixture();
        session.batch = Some(manager.clone());
        let catalog = RwLock::new(());
        let sid = create(&mut session, "L400CRTSBSD", "SBS(QSYS/TESTSBS)", &catalog);
        let saved = manager.store.lock().unwrap().snapshot().unwrap().clone();
        for args in [
            "SBS(QSYS/TESTSBS) OBJID(stale)",
            "SBS(QSYS/TESTSBS)",
            "SBS(QSYS/TESTSBS) OBJID(stale) USER(ROOT)",
            "SBS(QGPL/TESTSBS) OBJID(stale)",
        ] {
            assert_ne!(
                run(&mut session, "L400ADDSBSD", args, &catalog).code,
                "CPF0000"
            );
        }
        {
            let _read = catalog.read().unwrap();
            assert_ne!(
                run(
                    &mut session,
                    "L400ADDSBSD",
                    &format!("SBS(QSYS/TESTSBS) OBJID({sid})"),
                    &catalog
                )
                .code,
                "CPF0000"
            );
        }
        let mut other = Session::create(
            root.path(),
            crate::service::PeerCredentials {
                pid: std::process::id() as i32,
                uid: 65534,
                gid: 65534,
            },
            None,
        )
        .unwrap();
        other.batch = Some(manager.clone());
        auth::grant_object_authority(&root.path().join("QSYS"), "NOBODY", L400Authority::Change)
            .unwrap();
        assert_ne!(
            run(
                &mut other,
                "L400ADDSBSD",
                &format!("SBS(QSYS/TESTSBS) OBJID({sid})"),
                &catalog
            )
            .code,
            "CPF0000"
        );
        assert_eq!(manager.store.lock().unwrap().snapshot().unwrap(), &saved);
        let path = root.path().join("QSYS/TESTSBS");
        xattr::set(&path, object::L400_OWNER_ATTR, b"FIXTURE").unwrap();
        xattr::set(&path, object::L400_OWNER_UID_ATTR, b"1").unwrap();
        auth::set_object_authorities(
            &path,
            &[
                (session.context.identity.profile.clone(), L400Authority::All),
                ("*PUBLIC".into(), L400Authority::Exclude),
            ]
            .into(),
        )
        .unwrap();
        success(
            &mut session,
            "L400ADDSBSD",
            &format!("SBS(QSYS/TESTSBS) OBJID({sid})"),
            &catalog,
        );
        auth::grant_object_authority(
            &path,
            &session.context.identity.profile,
            L400Authority::Exclude,
        )
        .unwrap();
        assert_ne!(
            run(
                &mut session,
                "L400RMVSBSD",
                &format!("SBS(QSYS/TESTSBS) OBJID({sid})"),
                &catalog
            )
            .code,
            "CPF0000"
        );
        assert!(
            manager
                .store
                .lock()
                .unwrap()
                .snapshot()
                .unwrap()
                .subsystems
                .contains_key("TESTSBS")
        );
    }
    #[test]
    fn immutable_job_description_reference_blocks_queue_removal_without_job_history() {
        let (_root, manager, mut session) = super::super::tests::fixture();
        session.batch = Some(manager.clone());
        let catalog = RwLock::new(());
        let sid = create(&mut session, "L400CRTSBSD", "SBS(QSYS/TESTSBS)", &catalog);
        let qid = create(&mut session, "L400CRTJOBQ", "JOBQ(QSYS/TESTQ)", &catalog);
        success(&mut session, "L400CRTCLS", "CLS(QGPL/TESTCLS)", &catalog);
        success(
            &mut session,
            "L400CRTJOBD",
            "JOBD(QGPL/TESTDESC) CLS(QGPL/TESTCLS) JOBQ(TESTQ) CURLIB(QGPL) INLLIBL(QSYS QGPL)",
            &catalog,
        );
        assert_ne!(
            run(
                &mut session,
                "L400DLTJOBQ",
                &format!("JOBQ(QSYS/TESTQ) OBJID({qid}) CONFIRM(*YES)"),
                &catalog
            )
            .code,
            "CPF0000"
        );
        success(
            &mut session,
            "L400ADDSBSD",
            &format!("SBS(QSYS/TESTSBS) OBJID({sid})"),
            &catalog,
        );
        success(
            &mut session,
            "L400ADDJOBQE",
            &format!("JOBQ(QSYS/TESTQ) OBJID({qid}) SBS(QSYS/TESTSBS) SBSID({sid})"),
            &catalog,
        );
        assert!(
            manager
                .store
                .lock()
                .unwrap()
                .snapshot()
                .unwrap()
                .jobs
                .is_empty()
        );
        let r = run(
            &mut session,
            "L400RMVJOBQE",
            &format!("JOBQ(QSYS/TESTQ) OBJID({qid})"),
            &catalog,
        );
        assert_ne!(r.code, "CPF0000");
        assert!(r.message.contains("JOBD reference"));
    }
    #[test]
    fn malformed_dependency_denies_deletion_without_exposing_private_values() {
        use std::os::unix::fs::PermissionsExt;
        let (root, manager, mut session) = super::super::tests::fixture();
        session.batch = Some(manager.clone());
        let catalog = RwLock::new(());
        let qid = create(&mut session, "L400CRTJOBQ", "JOBQ(QSYS/TESTQ)", &catalog);
        let path = root.path().join("QGPL/BROKENDESC");
        fs::write(&path, br#"{"version":"SYNTHETIC_PRIVATE_DEPENDENCY"}"#).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        object::catalog_object(&path, "*JOBD", Some("JOBD"), None).unwrap();
        let before = manager.store.lock().unwrap().snapshot().unwrap().clone();
        let r = run(
            &mut session,
            "L400DLTJOBQ",
            &format!("JOBQ(QSYS/TESTQ) OBJID({qid}) CONFIRM(*YES)"),
            &catalog,
        );
        assert_ne!(r.code, "CPF0000");
        assert!(r.message.contains("Invalid JOBD dependency payload"));
        assert!(!r.message.contains("SYNTHETIC_PRIVATE_DEPENDENCY"));
        assert!(root.path().join("QSYS/TESTQ").exists());
        assert_eq!(manager.store.lock().unwrap().snapshot().unwrap(), &before);
    }
    #[test]
    fn registered_jobs_execute_only_after_explicit_start_and_terminal_history_blocks_removal() {
        let (_root, manager, mut session) = super::super::tests::fixture();
        session.batch = Some(manager.clone());
        let catalog = Arc::new(RwLock::new(()));
        let sid = create(&mut session, "L400CRTSBSD", "SBS(QSYS/TESTSBS)", &catalog);
        let qid = create(&mut session, "L400CRTJOBQ", "JOBQ(QSYS/TESTQ)", &catalog);
        success(
            &mut session,
            "L400ADDSBSD",
            &format!("SBS(QSYS/TESTSBS) OBJID({sid}) MAXACT(1)"),
            &catalog,
        );
        success(
            &mut session,
            "L400ADDJOBQE",
            &format!("JOBQ(QSYS/TESTQ) OBJID({qid}) SBS(QSYS/TESTSBS) SBSID({sid}) MAXACT(1)"),
            &catalog,
        );
        success(
            &mut session,
            "SBMJOB",
            "CMD(CALL PGM(QGPL/TRUE)) JOBQ(TESTQ)",
            &catalog,
        );
        let n = manager
            .store
            .lock()
            .unwrap()
            .snapshot()
            .unwrap()
            .next_number
            - 1;
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        manager
            .tick(
                (None, None, None, session.lifetime.clone()),
                catalog.clone(),
                None,
                stop.clone(),
            )
            .unwrap();
        assert_eq!(
            manager.store.lock().unwrap().snapshot().unwrap().jobs[&n].state,
            crate::scheduler::JobState::Queued
        );
        success(&mut session, "STRSBS", "SBS(TESTSBS)", &catalog);
        success(&mut session, "RLSJOBQ", "JOBQ(TESTQ)", &catalog);
        manager
            .tick(
                (None, None, None, session.lifetime.clone()),
                catalog.clone(),
                None,
                stop,
            )
            .unwrap();
        manager.join().unwrap();
        assert_eq!(
            manager.store.lock().unwrap().snapshot().unwrap().jobs[&n].state,
            crate::scheduler::JobState::Completed
        );
        success(&mut session, "HLDJOBQ", "JOBQ(TESTQ)", &catalog);
        success(&mut session, "ENDSBS", "SBS(TESTSBS)", &catalog);
        assert_ne!(
            run(
                &mut session,
                "L400RMVJOBQE",
                &format!("JOBQ(QSYS/TESTQ) OBJID({qid})"),
                &catalog
            )
            .code,
            "CPF0000"
        );
        assert_ne!(
            run(
                &mut session,
                "L400DLTJOBQ",
                &format!("JOBQ(QSYS/TESTQ) OBJID({qid}) CONFIRM(*YES)"),
                &catalog
            )
            .code,
            "CPF0000"
        );
    }
    #[test]
    fn authority_revocation_waits_for_brief_catalog_reader_without_resubmission() {
        let (root, _manager, mut session) = super::super::tests::fixture();
        let path = root.path().join("QSYS/QBATCH");
        let before = auth::get_object_authorities(&path).unwrap();
        let catalog = RwLock::new(());
        let reader = catalog.read().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let early = std::thread::scope(|scope| {
            scope.spawn(|| {
                let response = run(
                    &mut session,
                    "GRTOBJAUT",
                    "OBJ(QSYS/QBATCH) OBJTYPE(*JOBQ) USER(NOBODY) AUT(*EXCLUDE)",
                    &catalog,
                );
                tx.send(response).unwrap();
            });
            let early = rx.recv_timeout(std::time::Duration::from_millis(40)).ok();
            assert_eq!(auth::get_object_authorities(&path).unwrap(), before);
            drop(reader);
            early
        });
        assert!(
            early.is_none(),
            "revocation returned before reader release: {early:?}"
        );
        let response = rx.recv_timeout(std::time::Duration::from_secs(2)).unwrap();
        assert_eq!(response.code, "CPF0000", "{}", response.message);
        assert_eq!(
            auth::get_object_authorities(&path).unwrap()["NOBODY"],
            L400Authority::Exclude
        );
    }

    #[test]
    fn authority_contention_timeout_preserves_rights_and_reports_no_execution() {
        let (root, _manager, mut session) = super::super::tests::fixture();
        let path = root.path().join("QSYS/QBATCH");
        let before = auth::get_object_authorities(&path).unwrap();
        let catalog = RwLock::new(());
        let _reader = catalog.read().unwrap();
        let response = run(
            &mut session,
            "RVKOBJAUT",
            "OBJ(QSYS/QBATCH) OBJTYPE(*JOBQ) USER(NOBODY) AUT(*ALL)",
            &catalog,
        );
        assert_eq!(response.code, "CPF3202");
        assert!(response.message.contains("not executed"));
        assert_eq!(auth::get_object_authorities(&path).unwrap(), before);
    }
    #[test]
    fn authority_change_revalidates_authority_after_reader_release() {
        let (root, _manager, original) = super::super::tests::fixture();
        let (uid, gid) = crate::identity::named_account("NOBODY").unwrap().unwrap();
        let mut session = Session::create(
            root.path(),
            crate::service::PeerCredentials {
                uid,
                gid,
                ..original.peer
            },
            None,
        )
        .unwrap();
        let path = root.path().join("QSYS/QBATCH");
        let (owner_uid, _) = crate::identity::named_account("DAEMON").unwrap().unwrap();
        xattr::set(&path, object::L400_OWNER_ATTR, b"DAEMON").unwrap();
        xattr::set(
            &path,
            object::L400_OWNER_UID_ATTR,
            owner_uid.to_string().as_bytes(),
        )
        .unwrap();
        auth::grant_object_authority(&path, "NOBODY", L400Authority::All).unwrap();
        let catalog = RwLock::new(());
        let reader = catalog.read().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let early = std::thread::scope(|scope| {
            scope.spawn(|| {
                tx.send(run(
                    &mut session,
                    "GRTOBJAUT",
                    "OBJ(QSYS/QBATCH) OBJTYPE(*JOBQ) USER(NOBODY) AUT(*EXCLUDE)",
                    &catalog,
                ))
                .unwrap();
            });
            let early = rx.recv_timeout(std::time::Duration::from_millis(40)).ok();
            // Synthetic external ACL change while execution is excluded by the reader.
            auth::grant_object_authority(&path, "NOBODY", L400Authority::Exclude).unwrap();
            drop(reader);
            early
        });
        assert!(early.is_none());
        let response = rx.recv_timeout(std::time::Duration::from_secs(2)).unwrap();
        assert_eq!(response.code, "CPF0001", "{}", response.message);
        assert_eq!(
            auth::get_object_authorities(&path).unwrap().get("NOBODY"),
            Some(&L400Authority::Exclude)
        );
    }
}

#[cfg(test)]
mod namespace_tests;
