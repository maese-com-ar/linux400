//! Explicit legacy acknowledgement: original owner plus current QSYS administration.
//! Never reconstructs missing admission IDs, adopts a replacement, or replays a job.
use super::*;
use crate::scheduler::ScheduledJob;
fn namespace(session: &Session) -> io::Result<String> {
    let path = session.context.root.join("QSYS");
    if !fs::symlink_metadata(&path)?.is_dir() {
        return Err(invalid("Recovery library cannot be an alias"));
    }
    crate::context::with_context(&session.context, || {
        super::super::catalog::library_authority("QSYS", crate::auth::L400Authority::All)
    })
    .map_err(invalid)?;
    let id = xattr::get(path, crate::object::L400_ID_ATTR)?
        .ok_or_else(|| invalid("Persistent recovery library ID required"))?;
    let id = String::from_utf8(id).map_err(|_| invalid("Invalid recovery library ID"))?;
    if id.is_empty() || id.len() > 128 || !id.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(invalid("Invalid recovery library ID"));
    }
    Ok(id)
}
fn owned<'a>(session: &Session, store: &'a Scheduler, number: u64) -> io::Result<&'a ScheduledJob> {
    let job = store
        .snapshot()?
        .jobs
        .get(&number)
        .ok_or_else(|| invalid("Legacy job unavailable or unauthorized"))?;
    if job.binding.is_some()
        || job.context.uid != session.peer.uid
        || job.context.profile != session.context.identity.profile
    {
        return Err(invalid("Legacy job unavailable or unauthorized"));
    }
    Ok(job)
}
fn review(job: &ScheduledJob, libid: &str) -> io::Result<String> {
    let mut bytes = b"linux400-legacy-review-v1\0".to_vec();
    bytes.extend(serde_json::to_vec(&(libid, job))?);
    Ok(crate::spool::digest(&bytes))
}

pub(super) fn command(
    session: &Session,
    store: &mut Scheduler,
    command: &str,
    fields: &BTreeMap<String, String>,
) -> io::Result<Response> {
    let number = fields
        .get("JOB")
        .ok_or_else(|| invalid("JOB is required"))?
        .parse::<u64>()
        .map_err(invalid)?;
    if number == 0 {
        return Err(invalid("Positive JOB number required"));
    }
    let libid = namespace(session)?;
    let job = owned(session, store, number)?;
    let token = review(job, &libid)?;
    if command == "L400RCVLEG" {
        if fields.get("CONFIRM").map(String::as_str) != Some("*YES")
            || fields.get("LIBID") != Some(&libid)
            || fields.get("REVIEW") != Some(&token)
        {
            return Err(invalid(
                "Exact legacy record/library review and CONFIRM(*YES) required",
            ));
        }
        store.acknowledge_interrupted(number)?;
        return Ok(Response::status(
            "CPF0000",
            "Legacy attempt acknowledged without identity adoption or replay; history retained",
        ));
    }
    let recorded = match &job.process {
        Some(p) if p.is_current()? => "CURRENT",
        Some(_) => "NOT_CURRENT",
        None => "UNRECORDED",
    };
    let pending = job.state == JobState::Interrupted && job.result == Some(JobResult::Interrupted);
    let result = match &job.result {
        Some(JobResult::Interrupted) => "INTERRUPTED",
        Some(JobResult::InterruptedAcknowledged) => "ACKNOWLEDGED",
        _ => "OTHER",
    };
    Ok(Response {tables:vec![ResultTable {
        columns:["JOB","STATE","RESULT","LIBID","REVIEW","RECORDED_PROCESS","ACK_PENDING","REVIEW_SCOPE"].map(str::to_string).into(),
        rows:vec![vec![number.to_string(),format!("{:?}",job.state),result.into(),libid,token,recorded.into(),if pending{"YES"}else{"NO"}.into(),"Review unknown launches, descendants and side effects; acknowledgement never replays".into()].into_iter().map(Some).collect()],
    }],..Response::status("CPF0000","Original-owner legacy review; QSYS administration required")})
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
    fn fixture(
        owner: Option<&str>,
        known: bool,
    ) -> (tempfile::TempDir, Arc<Manager>, Session, u64) {
        let (root, manager, original) = super::super::tests::fixture();
        let peer = if let Some(name) = owner {
            let (uid, gid) = crate::identity::named_account(name).unwrap().unwrap();
            PeerCredentials {
                uid,
                gid,
                ..original.peer
            }
        } else {
            original.peer
        };
        let mut session = Session::create(root.path(), peer, None).unwrap();
        crate::auth::grant_object_authority(
            &root.path().join("QSYS"),
            &session.context.identity.profile,
            crate::auth::L400Authority::All,
        )
        .unwrap();
        let mut store = manager.store.lock().unwrap();
        let n = store
            .submit(
                "LEGACY",
                "QBATCH",
                "CALL PGM(QGPL/TRUE)",
                JobContext {
                    uid: peer.uid,
                    gid: peer.gid,
                    supplementary_gids: session.context.identity.group_ids.clone(),
                    profile: session.context.identity.profile.clone(),
                    current_library: session.context.current_library.clone(),
                    library_list: session.context.library_list.clone(),
                },
                50,
            )
            .unwrap();
        let mut snapshot = store.snapshot().unwrap().clone();
        snapshot.version = 3;
        snapshot.catalog_queues.clear();
        snapshot.catalog_subsystems.clear();
        for job in snapshot.jobs.values_mut() {
            job.binding = None;
        }
        let job = snapshot.jobs.get_mut(&n).unwrap();
        job.state = if known {
            JobState::Running
        } else {
            JobState::Starting
        };
        job.process = if known {
            Some(ProcessIdentity::read(std::process::id()).unwrap())
        } else {
            None
        };
        drop(store);
        drop(manager);
        drop(original);
        fs::write(
            root.path().join(".scheduler/state.json"),
            serde_json::to_vec(&snapshot).unwrap(),
        )
        .unwrap();
        let manager = Manager::open(root.path()).unwrap();
        session.batch = Some(manager.clone());
        assert_eq!(
            manager.store.lock().unwrap().snapshot().unwrap().jobs[&n].result,
            Some(JobResult::Interrupted)
        );
        (root, manager, session, n)
    }
    fn preview(session: &mut Session, n: u64) -> BTreeMap<String, String> {
        let r = run(session, "L400DSPLEG", &format!("JOB({n})"));
        assert_eq!(r.code, "CPF0000", "{}", r.message);
        r.tables[0]
            .columns
            .iter()
            .cloned()
            .zip(r.tables[0].rows[0].iter().map(|s| s.clone().unwrap()))
            .collect()
    }
    fn ack(n: u64, p: &BTreeMap<String, String>) -> String {
        format!(
            "JOB({n}) LIBID({}) REVIEW({}) CONFIRM(*YES)",
            crate::cl::quote_value(&p["LIBID"]),
            p["REVIEW"]
        )
    }
    #[test]
    fn exact_owner_review_acknowledges_only_uncertainty_and_never_adopts_or_replays() {
        // Reopen must observe this fixture's lifetime, not flock descriptors
        // momentarily inherited by unrelated parallel fork/exec tests.
        if crate::isolated_process_test(
            "service::batch::legacy::tests::exact_owner_review_acknowledges_only_uncertainty_and_never_adopts_or_replays",
        ) {
            return;
        }
        let (root, manager, mut session, n) = fixture(None, false);
        let before = fs::read(root.path().join(".scheduler/state.json")).unwrap();
        let p = preview(&mut session, n);
        assert_eq!(p["RECORDED_PROCESS"], "UNRECORDED");
        assert_eq!(p["ACK_PENDING"], "YES");
        assert_eq!(
            fs::read(root.path().join(".scheduler/state.json")).unwrap(),
            before
        );
        assert_ne!(
            run(&mut session, "RCVJOB", &format!("JOB({n}) CONFIRM(*YES)")).code,
            "CPF0000"
        );
        for args in [
            ack(n, &p).replace("*YES", "*NO"),
            ack(n, &p).replace(&p["REVIEW"], "stale"),
            ack(n, &p).replace(&p["LIBID"], "stale"),
            format!("JOB({n}) USER(ROOT)"),
        ] {
            assert_ne!(run(&mut session, "L400RCVLEG", &args).code, "CPF0000");
            assert_eq!(
                fs::read(root.path().join(".scheduler/state.json")).unwrap(),
                before
            );
        }
        let mut expected = manager.store.lock().unwrap().snapshot().unwrap().jobs[&n].clone();
        expected.result = Some(JobResult::InterruptedAcknowledged);
        assert!(manager.store.lock().unwrap().claim_next().is_err());
        let r = run(&mut session, "L400RCVLEG", &ack(n, &p));
        assert_eq!(r.code, "CPF0000", "{}", r.message);
        assert_eq!(
            manager.store.lock().unwrap().snapshot().unwrap().jobs[&n],
            expected
        );
        assert_ne!(run(&mut session, "L400RCVLEG", &ack(n, &p)).code, "CPF0000");
        drop(session);
        drop(manager);
        let reopened = Manager::open(root.path()).unwrap();
        assert_eq!(
            reopened.store.lock().unwrap().snapshot().unwrap().jobs[&n],
            expected
        );
        assert!(
            reopened
                .store
                .lock()
                .unwrap()
                .claim_next()
                .unwrap()
                .is_none()
        );
    }
    #[test]
    fn replacement_all_and_qsys_all_do_not_grant_another_owners_legacy_control() {
        let (root, manager, mut owner, n) = fixture(None, false);
        let p = preview(&mut owner, n);
        let (uid, gid) = crate::identity::named_account("NOBODY").unwrap().unwrap();
        assert_ne!(uid, owner.peer.uid);
        for name in ["QSYS", "QSYS/QBATCH", "QSYS/QBATCHSBS"] {
            crate::auth::grant_object_authority(
                &root.path().join(name),
                "NOBODY",
                crate::auth::L400Authority::All,
            )
            .unwrap();
        }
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
        let before = fs::read(root.path().join(".scheduler/state.json")).unwrap();
        for (c, a) in [
            ("L400DSPLEG", format!("JOB({n})")),
            ("L400RCVLEG", ack(n, &p)),
        ] {
            let r = run(&mut other, c, &a);
            assert_ne!(r.code, "CPF0000");
            assert!(r.tables.is_empty());
        }
        assert_eq!(
            fs::read(root.path().join(".scheduler/state.json")).unwrap(),
            before
        );
    }
    #[test]
    fn owner_admin_role_revocation_and_stale_library_review_deny_without_effects() {
        let (root, _manager, mut owner, n) = fixture(Some("NOBODY"), false);
        let p = preview(&mut owner, n);
        let path = root.path().join("QSYS");
        let before = fs::read(root.path().join(".scheduler/state.json")).unwrap();
        crate::auth::grant_object_authority(&path, "NOBODY", crate::auth::L400Authority::Exclude)
            .unwrap();
        assert_ne!(run(&mut owner, "L400RCVLEG", &ack(n, &p)).code, "CPF0000");
        assert_ne!(
            run(&mut owner, "L400DSPLEG", &format!("JOB({n})")).code,
            "CPF0000"
        );
        crate::auth::grant_object_authority(&path, "NOBODY", crate::auth::L400Authority::All)
            .unwrap();
        xattr::set(path, crate::object::L400_ID_ATTR, b"replacement-qsys").unwrap();
        assert_ne!(run(&mut owner, "L400RCVLEG", &ack(n, &p)).code, "CPF0000");
        assert_eq!(
            fs::read(root.path().join(".scheduler/state.json")).unwrap(),
            before
        );
    }
    #[test]
    fn known_current_process_prevents_acknowledgement_and_is_never_signalled() {
        let (root, _manager, mut owner, n) = fixture(None, true);
        let p = preview(&mut owner, n);
        assert_eq!(p["RECORDED_PROCESS"], "CURRENT");
        let before = fs::read(root.path().join(".scheduler/state.json")).unwrap();
        let r = run(&mut owner, "L400RCVLEG", &ack(n, &p));
        assert_ne!(r.code, "CPF0000");
        assert!(r.message.contains("still present"));
        assert_eq!(
            fs::read(root.path().join(".scheduler/state.json")).unwrap(),
            before
        );
        assert!(
            ProcessIdentity::read(std::process::id())
                .unwrap()
                .is_current()
                .unwrap()
        );
    }
    #[test]
    fn legacy_route_rejects_bound_job_and_stale_nss_and_preserves_new_dispatch_identity() {
        // Same reopen/fork isolation used by the existing legacy recovery test.
        if crate::isolated_process_test(
            "service::batch::legacy::tests::legacy_route_rejects_bound_job_and_stale_nss_and_preserves_new_dispatch_identity",
        ) {
            return;
        }
        let (root, manager, mut owner, n) = fixture(None, false);
        let p = preview(&mut owner, n);
        let submitted = run(&mut owner, "SBMJOB", "CMD(CALL PGM(QGPL/TRUE)) JOB(NEW)");
        assert_eq!(submitted.code, "CPF0000");
        let next: u64 = submitted
            .message
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        assert_ne!(
            run(&mut owner, "L400DSPLEG", &format!("JOB({next})")).code,
            "CPF0000"
        );
        let before = fs::read(root.path().join(".scheduler/state.json")).unwrap();
        let profile = owner.context.identity.profile.clone();
        owner.context.identity.profile = "STALE".into();
        assert_ne!(run(&mut owner, "L400RCVLEG", &ack(n, &p)).code, "CPF0000");
        assert_eq!(
            fs::read(root.path().join(".scheduler/state.json")).unwrap(),
            before
        );
        owner.context.identity.profile = profile;
        assert_eq!(run(&mut owner, "L400RCVLEG", &ack(n, &p)).code, "CPF0000");
        let claimed = manager.store.lock().unwrap().claim_next().unwrap().unwrap();
        assert_eq!(claimed.number, next);
        assert!(claimed.binding.is_some());
        assert_ne!(claimed.number, n);
    }
}
