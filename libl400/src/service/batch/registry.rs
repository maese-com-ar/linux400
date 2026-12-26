//! Read-only views of pinned, currently authorized batch catalog associations.
use super::*;
use crate::scheduler::Snapshot;
use crate::service::ResultTable;
use std::collections::BTreeMap;

pub(super) fn subsystem(session: &Session, snapshot: &Snapshot, name: &str) -> io::Result<String> {
    if crate::identity::account_identity(session.peer.uid, session.peer.gid)?
        != session.context.identity
    {
        return Err(invalid("Batch catalog peer identity changed"));
    }
    Manager::authority(session, name, "*SBSD", crate::auth::L400Authority::Use)?;
    let id = snapshot
        .catalog_subsystems
        .get(name)
        .ok_or_else(|| invalid("Subsystem is not registered by identity"))?;
    if catalog_identity(&session.context.root, name, "*SBSD")? != *id {
        return Err(invalid(
            "Subsystem catalog identity changed; no replacement adoption",
        ));
    }
    Ok(id.clone())
}
fn queues(
    session: &Session,
    snapshot: &Snapshot,
    subsystem: &str,
    id: &str,
) -> Vec<Vec<Option<String>>> {
    snapshot
        .catalog_queues
        .values()
        .filter(|binding| {
            binding.subsystem == subsystem
                && binding.subsystem_id == id
                && verify_binding(session, binding).is_ok()
        })
        .filter_map(|binding| {
            let settings = snapshot.queues.get(&binding.queue)?;
            Some(vec![
                Some(
                    crate::scheduler::registry::canonical_name(&binding.queue)
                        .ok()?
                        .as_str()
                        .into(),
                ),
                Some(binding.queue_id.clone()),
                Some(if settings.held { "HELD" } else { "RELEASED" }.into()),
                Some(settings.max_active.to_string()),
                Some(
                    crate::scheduler::registry::canonical_name(&binding.subsystem)
                        .ok()?
                        .as_str()
                        .into(),
                ),
                Some(binding.subsystem_id.clone()),
            ])
        })
        .collect()
}
fn subsystem_row(
    session: &Session,
    snapshot: &Snapshot,
    name: &str,
) -> io::Result<Vec<Option<String>>> {
    let id = subsystem(session, snapshot, name)?;
    let settings = snapshot
        .subsystems
        .get(name)
        .ok_or_else(|| invalid("Subsystem settings unavailable"))?;
    Ok(vec![
        Some(
            crate::scheduler::registry::canonical_name(name)?
                .as_str()
                .into(),
        ),
        Some(id.clone()),
        Some(if settings.active { "ACTIVE" } else { "STOPPED" }.into()),
        Some(settings.max_active.to_string()),
        Some(queues(session, snapshot, name, &id).len().to_string()),
    ])
}
fn table(columns: &[&str], rows: Vec<Vec<Option<String>>>) -> ResultTable {
    ResultTable {
        columns: columns.iter().map(|s| (*s).into()).collect(),
        rows,
    }
}
pub(super) fn command(
    session: &Session,
    snapshot: &Snapshot,
    command: &str,
    fields: &BTreeMap<String, String>,
) -> io::Result<Response> {
    if crate::cancellation::requested() {
        return Err(invalid("Registry query cancelled"));
    }
    const SBS: &[&str] = &["SBS", "OBJID", "STATE", "MAXACT", "VISIBLE_JOBQ"];
    let mut tables = vec![];
    if matches!(command, "L400WRKSBS" | "WRKSBS") {
        let rows = snapshot
            .catalog_subsystems
            .keys()
            .filter_map(|name| subsystem_row(session, snapshot, name).ok())
            .collect();
        tables.push(table(SBS, rows));
    } else {
        let name = crate::scheduler::registry::query_key(
            snapshot,
            fields
                .get("SBS")
                .ok_or_else(|| invalid("SBS is required"))?,
        )?;
        let row = subsystem_row(session, snapshot, &name)?;
        let id = row[1].as_ref().unwrap();
        if fields.get("OBJID").is_some_and(|reviewed| reviewed != id) {
            return Err(invalid("Reviewed subsystem identity changed"));
        }
        tables.push(table(
            &["JOBQ", "OBJID", "STATE", "MAXACT", "SBS", "SBSID"],
            queues(session, snapshot, &name, id),
        ));
        tables.insert(0, table(SBS, vec![row]));
    }
    if crate::cancellation::requested() {
        return Err(invalid("Registry query cancelled"));
    }
    Ok(Response {
        tables,
        ..Response::status(
            "CPF0000",
            "Registered batch associations visible with current authority; read-only",
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run(session: &mut Session, command: &str, args: &str) -> Response {
        execute_request(
            session,
            Request {
                version: PROTOCOL_VERSION,
                command: command.into(),
                arguments: crate::cl::tokenize(args).unwrap(),
                structured: true,
            },
            &RwLock::new(()),
            None,
        )
    }
    fn setup() -> (tempfile::TempDir, Arc<Manager>, Session) {
        let (root, manager, mut session) = super::super::tests::fixture();
        session.batch = Some(manager.clone());
        (root, manager, session)
    }
    fn success(session: &mut Session, command: &str, args: &str) -> Response {
        let r = run(session, command, args);
        assert_eq!(r.code, "CPF0000", "{}", r.message);
        r
    }
    #[test]
    fn registry_reads_exact_pins_settings_and_preserves_durable_bytes() {
        let (root, manager, mut session) = setup();
        success(&mut session, "HLDJOBQ", "JOBQ(QBATCH)");
        let path = root.path().join(".scheduler/state.json");
        let before = fs::read(&path).unwrap();
        let list = success(&mut session, "L400WRKSBS", "");
        assert_eq!(list.tables[0].rows.len(), 1);
        assert_eq!(
            list.tables[0].rows,
            success(&mut session, "WRKSBS", "").tables[0].rows
        );
        assert!(!run(&mut session, "WRKSBS", "IGNORED").succeeded());
        assert!(!run(&mut session, "WRKSBS", "SBS(QSYS/QBATCHSBS)").succeeded());
        assert!(!run(&mut session, "DSPSBS", "SBS(QSYS/QBATCHSBS) OBJID(stale)").succeeded());
        let row = &list.tables[0].rows[0];
        assert_eq!(row[0].as_deref(), Some("QSYS/QBATCHSBS"));
        let id = row[1].as_ref().unwrap();
        let details = success(
            &mut session,
            "L400DSPSBS",
            &format!("SBS(QSYS/QBATCHSBS) OBJID({id})"),
        );
        assert_eq!(details.tables.len(), 2);
        let alias = success(
            &mut session,
            "DSPSBS",
            &format!("SBS(QSYS/QBATCHSBS) OBJID({id})"),
        );
        assert_eq!(details.tables[0].rows, alias.tables[0].rows);
        assert_eq!(details.tables[1].rows, alias.tables[1].rows);
        assert_eq!(details.tables[1].rows[0][0].as_deref(), Some("QSYS/QBATCH"));
        assert_eq!(details.tables[1].rows[0][2].as_deref(), Some("HELD"));
        assert_eq!(details.tables[1].rows[0][5].as_ref(), Some(id));
        for (c, a) in [
            ("L400WRKSBS", "SBS(QSYS/QBATCHSBS)"),
            ("L400DSPSBS", "SBS(QSYS/QBATCHSBS) OBJID(stale)"),
            ("L400DSPSBS", "SBS(QGPL/QBATCHSBS)"),
            ("L400DSPSBS", "SBS(QSYS/../X)"),
            ("L400DSPSBS", ""),
        ] {
            let denied = run(&mut session, c, a);
            assert_ne!(denied.code, "CPF0000");
            assert!(denied.tables.is_empty());
        }
        assert_eq!(fs::read(&path).unwrap(), before);
        drop(session);
        drop(manager);
        let reopened = Manager::open(root.path()).unwrap();
        let mut session = Session::create(
            root.path(),
            PeerCredentials {
                pid: std::process::id() as i32,
                uid: unsafe { libc::geteuid() },
                gid: unsafe { libc::getegid() },
            },
            None,
        )
        .unwrap();
        session.batch = Some(reopened);
        assert_eq!(
            success(&mut session, "L400WRKSBS", "").tables[0].rows,
            list.tables[0].rows
        );
        assert_eq!(fs::read(&path).unwrap(), before);
    }
    #[test]
    fn registry_filters_current_authority_and_replacement_without_adoption() {
        let (root, manager, mut owner) = setup();
        let sid = success(&mut owner, "L400CRTSBSD", "SBS(QSYS/PRIVATE)").tables[0].rows[0][2]
            .clone()
            .unwrap();
        success(
            &mut owner,
            "L400ADDSBSD",
            &format!("SBS(QSYS/PRIVATE) OBJID({sid})"),
        );
        let qid = success(&mut owner, "L400CRTJOBQ", "JOBQ(QSYS/PRIVATEQ)").tables[0].rows[0][2]
            .clone()
            .unwrap();
        success(
            &mut owner,
            "L400ADDJOBQE",
            &format!("JOBQ(QSYS/PRIVATEQ) OBJID({qid}) SBS(QSYS/PRIVATE) SBSID({sid})"),
        );
        let (uid, gid) = crate::identity::named_account("NOBODY").unwrap().unwrap();
        let mut other = Session::create(
            root.path(),
            PeerCredentials {
                uid,
                gid,
                ..owner.peer
            },
            None,
        )
        .unwrap();
        other.batch = Some(manager.clone());
        let has_private = |r: &Response| {
            r.tables[0]
                .rows
                .iter()
                .any(|row| row[0].as_deref() == Some("QSYS/PRIVATE"))
        };
        assert!(!has_private(&success(&mut other, "L400WRKSBS", "")));
        assert_ne!(
            run(&mut other, "L400DSPSBS", "SBS(QSYS/PRIVATE)").code,
            "CPF0000"
        );
        let before = fs::read(root.path().join(".scheduler/state.json")).unwrap();
        let path = root.path().join("QSYS/PRIVATE");
        let queue = root.path().join("QSYS/PRIVATEQ");
        crate::auth::grant_object_authority(&path, "NOBODY", crate::auth::L400Authority::Use)
            .unwrap();
        let r = success(&mut other, "L400DSPSBS", "SBS(QSYS/PRIVATE)");
        assert_eq!(r.tables[0].rows[0][4].as_deref(), Some("0"));
        assert!(r.tables[1].rows.is_empty());
        crate::auth::grant_object_authority(&queue, "NOBODY", crate::auth::L400Authority::Use)
            .unwrap();
        assert_eq!(
            success(&mut other, "L400DSPSBS", "SBS(QSYS/PRIVATE)").tables[1]
                .rows
                .len(),
            1
        );
        crate::auth::grant_object_authority(&queue, "NOBODY", crate::auth::L400Authority::Exclude)
            .unwrap();
        assert!(
            success(&mut other, "L400DSPSBS", "SBS(QSYS/PRIVATE)").tables[1]
                .rows
                .is_empty()
        );
        xattr::set(&path, crate::object::L400_ID_ATTR, b"replacement-private").unwrap();
        assert!(!has_private(&success(&mut owner, "L400WRKSBS", "")));
        assert_ne!(
            run(&mut owner, "L400DSPSBS", "SBS(QSYS/PRIVATE)").code,
            "CPF0000"
        );
        assert_eq!(
            fs::read(root.path().join(".scheduler/state.json")).unwrap(),
            before
        );
    }
    #[test]
    fn registry_does_not_import_legacy_configuration_or_accept_stale_nss() {
        let (root, manager, mut session) = setup();
        success(&mut session, "L400CRTSBSD", "SBS(QSYS/LEGACY)");
        manager
            .store
            .lock()
            .unwrap()
            .configure_subsystem(
                "LEGACY",
                crate::scheduler::Subsystem {
                    active: false,
                    max_active: 1,
                },
            )
            .unwrap();
        let before = fs::read(root.path().join(".scheduler/state.json")).unwrap();
        let r = success(&mut session, "L400WRKSBS", "");
        assert!(
            !r.tables[0]
                .rows
                .iter()
                .any(|r| r[0].as_deref() == Some("QSYS/LEGACY"))
        );
        assert_ne!(
            run(&mut session, "L400DSPSBS", "SBS(QSYS/LEGACY)").code,
            "CPF0000"
        );
        session.context.identity.profile = "STALE".into();
        let r = run(&mut session, "L400WRKSBS", "");
        assert_ne!(r.code, "CPF0000");
        assert!(r.tables.is_empty());
        assert_eq!(
            fs::read(root.path().join(".scheduler/state.json")).unwrap(),
            before
        );
    }
}

#[cfg(test)]
pub(in crate::service::batch) mod qualified_tests;
