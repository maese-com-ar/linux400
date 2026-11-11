//! Current operator authority, exact pinned target and logical class-AS budgets.
use super::{
    super::{Response, ResultTable, Session},
    Manager, catalog_identity, verify_binding,
};
use crate::{
    auth::L400Authority,
    object,
    scheduler::{
        Scheduler,
        resources::{self, ActiveLimitChange, Budget, Scope},
    },
};
use std::{collections::BTreeMap, io};
fn invalid(s: impl ToString) -> io::Error {
    io::Error::other(s.to_string())
}
fn target_key(
    snapshot: &crate::scheduler::Snapshot,
    scope: Scope,
    spec: &str,
) -> io::Result<String> {
    if scope == Scope::Profile {
        crate::scheduler::registry::exact_key(snapshot, spec)?;
        let name = spec
            .strip_prefix("QSYS/")
            .ok_or_else(|| invalid("Profile budget requires explicit QSYS profile"))?;
        object::validate_object_name(name).map_err(invalid)?;
        Ok(name.into())
    } else {
        crate::scheduler::registry::exact_key(snapshot, spec)
    }
}

fn profile_uid(root: &std::path::Path, profile: &str, object_id: &str) -> io::Result<u32> {
    if catalog_identity(root, profile, "*USRPRF")? != object_id {
        return Err(invalid(
            "Profile resource catalog identity changed; no adoption",
        ));
    }
    let (uid, _) = crate::identity::named_account(profile)?
        .ok_or_else(|| invalid("Profile resource account unavailable in NSS"))?;
    if crate::identity::named_account(&profile.to_ascii_lowercase())?
        .is_some_and(|(lower_uid, _)| lower_uid != uid)
    {
        return Err(invalid("Profile resource NSS case aliases differ"));
    }
    if crate::identity::user_name(uid)?
        .map(|v| v.to_uppercase())
        .as_deref()
        != Some(profile)
    {
        return Err(invalid("Profile resource NSS identity is ambiguous"));
    }
    Ok(uid)
}
pub(super) fn verify_profile_pins(
    root: &std::path::Path,
    snapshot: &crate::scheduler::Snapshot,
) -> io::Result<()> {
    for (profile, binding) in &snapshot.resources.profiles {
        if profile_uid(root, profile, &binding.object_id)? != binding.uid {
            return Err(invalid("Pinned profile resource UID changed"));
        }
    }
    Ok(())
}
pub(super) fn command(
    session: &Session,
    store: &mut Scheduler,
    cmd: &str,
    f: &BTreeMap<String, String>,
) -> io::Result<Response> {
    if crate::identity::account_identity(session.peer.uid, session.peer.gid)?
        != session.context.identity
    {
        return Err(invalid("Resource operator NSS identity changed"));
    }
    let required = |k: &str| {
        f.get(k)
            .filter(|v| !v.is_empty())
            .ok_or_else(|| invalid(format!("{k} required")))
    };
    let scope = match required("SCOPE")?.as_str() {
        "*JOBQ" => Scope::Queue,
        "*SBS" => Scope::Subsystem,
        "*USRPRF" => Scope::Profile,
        _ => return Err(invalid("Budget scope requires *JOBQ, *SBS or *USRPRF")),
    };
    let spec = required("OBJ")?;
    let name_key = target_key(store.snapshot()?, scope, spec)?;
    let name = name_key.as_str();
    let kind = match scope {
        Scope::Queue => "*JOBQ",
        Scope::Subsystem => "*SBSD",
        Scope::Profile => "*USRPRF",
    };
    Manager::authority(session, name, kind, L400Authority::All)?;
    let id = catalog_identity(&session.context.root, name, kind)?;
    if &id != required("OBJID")? {
        return Err(invalid("Reviewed resource target identity changed"));
    }
    let snapshot = store.snapshot()?;
    verify_profile_pins(&session.context.root, snapshot)?;
    let uid = if scope == Scope::Profile {
        let uid = profile_uid(&session.context.root, name, &id)?;
        if f.get("UID")
            .is_some_and(|v| v.parse::<u32>().ok() != Some(uid))
        {
            return Err(invalid("Reviewed profile UID differs from current NSS"));
        }
        Some(uid)
    } else {
        if f.contains_key("UID") || f.get("MAXACTIVE").is_some_and(|n| n != "*KEEP") {
            return Err(invalid(
                "UID and non-default MAXACTIVE require profile resource budgets",
            ));
        }
        None
    };
    if scope == Scope::Queue {
        verify_binding(
            session,
            snapshot
                .catalog_queues
                .get(name)
                .ok_or_else(|| invalid("Budget queue not pinned"))?,
        )?;
    } else if scope == Scope::Subsystem && snapshot.catalog_subsystems.get(name) != Some(&id) {
        return Err(invalid("Budget subsystem not pinned by current identity"));
    }
    if cmd == "L400CHGBUD" {
        if required("CONFIRM")? != "*YES" || crate::cancellation::requested() {
            return Err(invalid("Budget confirmation/cancellation prevents change"));
        }
        let value = required("ASMB")?;
        let limit = if value == "*NONE" {
            None
        } else {
            Some(Budget {
                declared_as_mb: value.parse().map_err(invalid)?,
            })
        };
        if let Some(uid) = uid {
            if required("UID")?.parse::<u32>().map_err(invalid)? != uid {
                return Err(invalid("Reviewed UID differs"));
            }
            let active = match f.get("MAXACTIVE").map(String::as_str).unwrap_or("*KEEP") {
                "*KEEP" => ActiveLimitChange::Keep,
                "*NONE" => ActiveLimitChange::Clear,
                n => ActiveLimitChange::Limit(n.parse().map_err(invalid)?),
            };
            store.set_profile_resource_budget_with_active_limit(name, &id, uid, limit, active)?;
        } else {
            store.set_resource_budget(scope, name, limit)?;
        }
    }
    let snapshot = store.snapshot()?;
    let usage = resources::usage(snapshot, scope, name)?;
    let limit = resources::budget(snapshot, scope, name).map(|b| b.declared_as_mb.to_string());
    let table = if scope == Scope::Queue {
        crate::service::JobQueueBudgetView {
            queue: name.into(),
            object_id: id.clone(),
            declared_as_mb: resources::budget(snapshot, scope, name).map(|b| b.declared_as_mb),
            reserved_as_mb: usage.declared_as_mb,
            unclassified: usage.unclassified,
        }
        .table()?
    } else {
        ResultTable {
            columns: [
                "SCOPE",
                "OBJ",
                "OBJID",
                "ASMB",
                "RESERVED_ASMB",
                "UNCLASSIFIED",
                "KIND",
            ]
            .into_iter()
            .map(str::to_string)
            .collect(),
            rows: vec![vec![
                Some(required("SCOPE")?.clone()),
                Some(spec.clone()),
                Some(id.clone()),
                limit,
                Some(usage.declared_as_mb.to_string()),
                Some(usage.unclassified.to_string()),
                Some("DECLARED_CLASS_AS_ONLY".into()),
            ]],
        }
    };
    let mut tables = vec![table];
    if let Some(uid) = uid {
        tables.push(ResultTable {
            columns: [
                "PROFILE",
                "UID",
                "OBJID",
                "KIND",
                "MAXACTIVE",
                "RESERVED_JOBS",
            ]
            .into_iter()
            .map(str::to_string)
            .collect(),
            rows: vec![vec![
                Some(name.into()),
                Some(uid.to_string()),
                Some(id),
                Some("PINNED_NSS_PROFILE_DECLARED_AS".into()),
                snapshot
                    .resources
                    .profiles
                    .get(name)
                    .and_then(|b| b.max_active_jobs)
                    .map(|n| n.to_string()),
                Some(usage.reserved_jobs.to_string()),
            ]],
        });
    }
    Ok(Response {
        tables,
        ..Response::status(
            "CPF0000",
            "Declared class AS and optional profile attempt reservations; not RSS, CPU quota or kernel enforcement",
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::service::{PROTOCOL_VERSION, PeerCredentials, Request};
    fn request(cmd: &str, args: &str) -> Request {
        Request {
            version: PROTOCOL_VERSION,
            command: cmd.into(),
            arguments: crate::cl::tokenize(args).unwrap(),
            structured: true,
        }
    }
    fn profile_fixture() -> (
        tempfile::TempDir,
        std::sync::Arc<Manager>,
        Session,
        String,
        String,
    ) {
        let (root, manager, session) = super::super::tests::fixture();
        let profile = session.context.identity.profile.clone();
        let path = root.path().join("QSYS").join(&profile);
        assert!(!path.exists());
        std::fs::write(&path, []).unwrap();
        crate::object::catalog_object(
            &path,
            "*USRPRF",
            Some("USRPRF"),
            Some("existing actual NSS account fixture; no user created"),
        )
        .unwrap();
        let id = catalog_identity(root.path(), &profile, "*USRPRF").unwrap();
        (root, manager, session, profile, id)
    }
    #[test]
    fn profile_budget_review_binds_actual_nss_uid_and_rejects_missing_or_forged_review() {
        let (r, m, mut s, profile, id) = profile_fixture();
        let target = format!("SCOPE(*USRPRF) OBJ(QSYS/{profile}) OBJID({id})");
        let view = m.command(&s, &request("L400DSPBUD", &target)).unwrap();
        assert_eq!(view.tables.len(), 2);
        assert_eq!(
            view.tables[1].rows[0][1].as_deref(),
            Some(s.peer.uid.to_string().as_str())
        );
        let change = format!("{target} UID({}) ASMB(128) CONFIRM(*YES)", s.peer.uid);
        let before = std::fs::read(r.path().join(".scheduler/state.json")).unwrap();
        for bad in [
            format!("{target} ASMB(128) CONFIRM(*YES)"),
            change.replace(
                &format!("UID({})", s.peer.uid),
                &format!("UID({})", s.peer.uid + 1),
            ),
            change.replace("*YES", "*NO"),
            change.replace(&id, "stale-id"),
        ] {
            assert!(m.command(&s, &request("L400CHGBUD", &bad)).is_err());
            assert_eq!(
                std::fs::read(r.path().join(".scheduler/state.json")).unwrap(),
                before
            );
        }
        m.command(&s, &request("L400CHGBUD", &change)).unwrap();
        let snapshot = m.store.lock().unwrap().snapshot().unwrap().clone();
        assert_eq!(snapshot.resources.profiles[&profile].uid, s.peer.uid);
        assert_eq!(snapshot.resources.profiles[&profile].object_id, id);
        let before = std::fs::read(r.path().join(".scheduler/state.json")).unwrap();
        s.context.identity.profile = "FAKE".into();
        assert!(m.command(&s, &request("L400CHGBUD", &change)).is_err());
        assert_eq!(
            std::fs::read(r.path().join(".scheduler/state.json")).unwrap(),
            before
        );
    }
    #[test]
    fn profile_active_limit_control_keep_clear_and_scope_guards_use_actual_identity() {
        let (r, m, s, profile, id) = profile_fixture();
        let target = format!(
            "SCOPE(*USRPRF) OBJ(QSYS/{profile}) OBJID({id}) UID({}) ASMB(512) CONFIRM(*YES)",
            s.peer.uid
        );
        m.command(
            &s,
            &request("L400CHGBUD", &format!("{target} MAXACTIVE(2)")),
        )
        .unwrap();
        m.command(&s, &request("L400CHGBUD", &target)).unwrap();
        let snapshot = m.store.lock().unwrap().snapshot().unwrap().clone();
        assert_eq!(
            snapshot.resources.profiles[&profile].max_active_jobs,
            Some(2)
        );
        let path = r.path().join(".scheduler/state.json");
        let before = std::fs::read(&path).unwrap();
        for value in ["0", "1025", "-1", "invalid"] {
            assert!(
                m.command(
                    &s,
                    &request("L400CHGBUD", &format!("{target} MAXACTIVE({value})"))
                )
                .is_err()
            );
            assert_eq!(std::fs::read(&path).unwrap(), before);
        }
        assert!(
            m.command(
                &s,
                &request(
                    "L400CHGBUD",
                    &format!(
                        "{} MAXACTIVE(*NONE)",
                        target.replace("ASMB(512)", "ASMB(*NONE)")
                    )
                )
            )
            .is_err()
        );
        assert_eq!(std::fs::read(&path).unwrap(), before);
        let qid = catalog_identity(r.path(), "QBATCH", "*JOBQ").unwrap();
        assert!(m.command(&s,&request("L400CHGBUD",&format!("SCOPE(*JOBQ) OBJ(QSYS/QBATCH) OBJID({qid}) ASMB(512) CONFIRM(*YES) MAXACTIVE(1)"))).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
        let clear = m
            .command(
                &s,
                &request("L400CHGBUD", &format!("{target} MAXACTIVE(*NONE)")),
            )
            .unwrap();
        assert_eq!(clear.tables[0].columns.len(), 7);
        assert_eq!(clear.tables[1].rows[0][4], None);
        assert_eq!(clear.tables[1].rows[0][5].as_deref(), Some("0"));
    }
    fn pending_class_job(m: &Manager, s: &Session) -> u64 {
        if !s.context.root.join("QGPL/POLLCLS").exists() {
            super::super::definitions::command(
                s,
                &request(
                    "L400CRTCLS",
                    "CLS(QGPL/POLLCLS) CPUSEC(3) MEMMB(64) TIMEOUT(15)",
                ),
            )
            .unwrap();
            super::super::definitions::command(
                s,
                &request(
                    "L400CRTJOBD",
                    "JOBD(QGPL/POLLJOB) CLS(QGPL/POLLCLS) CURLIB(QGPL) INLLIBL(QGPL QSYS)",
                ),
            )
            .unwrap();
        }
        m.command(
            s,
            &request("SBMJOB", "CMD(CALL PGM(QGPL/TRUE)) JOBD(QGPL/POLLJOB)"),
        )
        .unwrap()
        .message
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap()
    }
    fn poisoned_private_catalog() -> std::sync::Arc<std::sync::RwLock<()>> {
        let catalog = std::sync::Arc::new(std::sync::RwLock::new(()));
        let copy = catalog.clone();
        let result = std::panic::catch_unwind(move || {
            let _lock = copy.write().unwrap();
            panic!("synthetic private catalog poison; no host lock");
        });
        assert!(result.is_err());
        catalog
    }
    fn tick_catalog(
        m: &std::sync::Arc<Manager>,
        catalog: &std::sync::Arc<std::sync::RwLock<()>>,
    ) -> io::Result<()> {
        m.tick(
            (
                None,
                None,
                None,
                crate::service::lifetime::fixture_lease(&m.root)?,
            ),
            catalog.clone(),
            None,
            std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        )
    }
    #[test]
    fn idle_catalog_poll_skips_empty_and_held_but_dispatch_still_requires_catalog() {
        let (r, m, s, _profile, _id) = profile_fixture();
        let catalog = poisoned_private_catalog();
        let path = r.path().join(".scheduler/state.json");
        let before = std::fs::read(&path).unwrap();
        assert!(tick_catalog(&m, &catalog).is_ok());
        assert_eq!(std::fs::read(&path).unwrap(), before);
        let number = pending_class_job(&m, &s);
        m.command(&s, &request("HLDJOBQ", "JOBQ(QBATCH)")).unwrap();
        let before = std::fs::read(&path).unwrap();
        assert!(tick_catalog(&m, &catalog).is_ok());
        assert_eq!(std::fs::read(&path).unwrap(), before);
        m.command(&s, &request("RLSJOBQ", "JOBQ(QBATCH)")).unwrap();
        let before = std::fs::read(&path).unwrap();
        assert!(tick_catalog(&m, &catalog).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert_eq!(
            m.store.lock().unwrap().snapshot().unwrap().jobs[&number].state,
            crate::scheduler::JobState::Queued
        );
    }
    #[test]
    fn idle_catalog_poll_skips_full_profile_then_rechecks_before_next_claim() {
        let (r, m, s, profile, id) = profile_fixture();
        let first = pending_class_job(&m, &s);
        let next = pending_class_job(&m, &s);
        m.command(&s,&request("L400CHGBUD",&format!("SCOPE(*USRPRF) OBJ(QSYS/{profile}) OBJID({id}) UID({}) ASMB(512) MAXACTIVE(1) CONFIRM(*YES)",s.peer.uid))).unwrap();
        assert_eq!(
            m.store
                .lock()
                .unwrap()
                .claim_next()
                .unwrap()
                .unwrap()
                .number,
            first
        );
        let catalog = poisoned_private_catalog();
        let path = r.path().join(".scheduler/state.json");
        let before = std::fs::read(&path).unwrap();
        assert!(tick_catalog(&m, &catalog).is_ok());
        assert_eq!(std::fs::read(&path).unwrap(), before);
        m.store
            .lock()
            .unwrap()
            .finish(
                first,
                crate::scheduler::JobResult::LaunchError(
                    "synthetic claimed attempt; no process/effect".into(),
                ),
            )
            .unwrap();
        let before = std::fs::read(&path).unwrap();
        assert!(tick_catalog(&m, &catalog).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert_eq!(
            m.store.lock().unwrap().snapshot().unwrap().jobs[&next].state,
            crate::scheduler::JobState::Queued
        );
    }
    #[test]
    fn replaced_profile_pin_stops_admission_and_claim_before_any_effect_without_rebinding() {
        let (r, m, s, profile, id) = profile_fixture();
        let pending = pending_class_job(&m, &s);
        let target = format!("SCOPE(*USRPRF) OBJ(QSYS/{profile}) OBJID({id})");
        m.command(
            &s,
            &request(
                "L400CHGBUD",
                &format!("{target} UID({}) ASMB(128) CONFIRM(*YES)", s.peer.uid),
            ),
        )
        .unwrap();
        assert!(
            m.store
                .lock()
                .unwrap()
                .claim_work_pending_at(crate::scheduler::calendar::utc_now().unwrap())
                .unwrap()
        );
        let path = r.path().join("QSYS").join(&profile);
        xattr::set(&path, crate::object::L400_ID_ATTR, b"preserve-replacement").unwrap();
        let before = std::fs::read(r.path().join(".scheduler/state.json")).unwrap();
        assert!(
            m.command(
                &s,
                &request("L400DSPBUD", &target.replace(&id, "preserve-replacement"))
            )
            .is_err()
        );
        assert!(
            m.command(
                &s,
                &request("SBMJOB", "JOB(BLOCKED) CMD(CALL PGM(QGPL/TRUE))")
            )
            .is_err()
        );
        assert!(
            m.tick(
                (None, None, None, s.lifetime.clone()),
                std::sync::Arc::new(std::sync::RwLock::new(())),
                None,
                std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false))
            )
            .is_err()
        );
        assert_eq!(
            std::fs::read(r.path().join(".scheduler/state.json")).unwrap(),
            before
        );
        assert_eq!(
            xattr::get(&path, crate::object::L400_ID_ATTR)
                .unwrap()
                .unwrap(),
            b"preserve-replacement"
        );
        assert_eq!(
            m.store.lock().unwrap().snapshot().unwrap().jobs[&pending].state,
            crate::scheduler::JobState::Queued
        );
        xattr::set(&path, crate::object::L400_ID_ATTR, id.as_bytes()).unwrap();
        m.command(
            &s,
            &request(
                "L400CHGBUD",
                &format!("{target} UID({}) ASMB(*NONE) CONFIRM(*YES)", s.peer.uid),
            ),
        )
        .unwrap();
        assert!(
            m.store
                .lock()
                .unwrap()
                .snapshot()
                .unwrap()
                .resources
                .profiles
                .is_empty()
        );
    }
    #[test]
    fn reviewed_budget_change_and_private_inspection_require_current_operator_authority() {
        let (r, m, s) = super::super::tests::fixture();
        let id = m.store.lock().unwrap().snapshot().unwrap().catalog_queues["QBATCH"]
            .queue_id
            .clone();
        let source = format!("SCOPE(*JOBQ) OBJ(QSYS/QBATCH) OBJID({id}) ASMB(64) CONFIRM(*YES)");
        let result = m.command(&s, &request("L400CHGBUD", &source)).unwrap();
        assert_eq!(result.tables[0].rows[0][3].as_deref(), Some("64"));
        for path in ["QSYS", "QSYS/QBATCH"] {
            crate::auth::set_object_authorities(
                &r.path().join(path),
                &[("*PUBLIC".into(), L400Authority::Use)].into(),
            )
            .unwrap();
        }
        let other = Session::create(
            r.path(),
            PeerCredentials {
                pid: std::process::id() as i32,
                uid: 65534,
                gid: 65534,
            },
            None,
        )
        .unwrap();
        let before = std::fs::read(r.path().join(".scheduler/state.json")).unwrap();
        assert!(
            m.command(
                &other,
                &request(
                    "L400DSPBUD",
                    &format!("SCOPE(*JOBQ) OBJ(QSYS/QBATCH) OBJID({id})")
                )
            )
            .is_err()
        );
        assert!(m.command(&other, &request("L400CHGBUD", &source)).is_err());
        assert_eq!(
            std::fs::read(r.path().join(".scheduler/state.json")).unwrap(),
            before
        );
    }
    #[test]
    fn stale_review_replaced_catalog_and_stale_nss_deny_without_budget_mutation() {
        let (r, m, mut s) = super::super::tests::fixture();
        let id = m.store.lock().unwrap().snapshot().unwrap().catalog_queues["QBATCH"]
            .queue_id
            .clone();
        let source = format!("SCOPE(*JOBQ) OBJ(QSYS/QBATCH) OBJID({id}) ASMB(64) CONFIRM(*YES)");
        let before = std::fs::read(r.path().join(".scheduler/state.json")).unwrap();
        for bad in [
            source.replace(&id, "stale"),
            source.replace("*YES", "*NO"),
            format!("{source} USER(ROOT)"),
        ] {
            assert!(m.command(&s, &request("L400CHGBUD", &bad)).is_err());
        }
        xattr::set(
            r.path().join("QSYS/QBATCH"),
            crate::object::L400_ID_ATTR,
            b"replacement",
        )
        .unwrap();
        assert!(
            m.command(
                &s,
                &request("L400CHGBUD", &source.replace(&id, "replacement"))
            )
            .is_err()
        );
        xattr::set(
            r.path().join("QSYS/QBATCH"),
            crate::object::L400_ID_ATTR,
            id.as_bytes(),
        )
        .unwrap();
        s.context.identity.profile = "FAKE".into();
        assert!(m.command(&s, &request("L400CHGBUD", &source)).is_err());
        assert_eq!(
            std::fs::read(r.path().join(".scheduler/state.json")).unwrap(),
            before
        );
    }
}

#[cfg(test)]
mod namespace_tests;
