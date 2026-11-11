//! Real service dispatch, source publication and shared facade, synthetic data
//! port only. No PG/socket/SCRAM or acceptance of an installed G06 application.
use super::*;
use crate::service::{self, Response};
const UPDATE: &str = "UPDATE synthetic SET amount=amount+0.01";

#[test]
fn cl_integrated_return_keeps_caller_transaction_cursor_and_call_scope() {
    let (mut f, mut job, lock) = prepared(Some(UPDATE));
    write_source(
        &mut job,
        &mut f,
        &lock,
        &format!(
            "PGM\nRUNSQL SQL('{UPDATE}')\nRETURN\nRUNSQL SQL('synthetic failure')\nSNDPGMMSG MSG('not emitted')\nENDPGM"
        ),
    );
    ok(issue(
        &mut job,
        &mut f,
        &lock,
        "CRTCLPGM",
        "PGM(APP/CLJOB) SRCFILE(APP/CLSOURCE) SRCMBR(MAIN) L400CTX(*JOB) REPLACE(*YES)",
    ));
    let (log, trace, _, _) = attach(&mut f, 0);
    let caller = f.session(0).job_id.clone();
    let scope = dispatch(&mut job, f.session_mut(0), &lock, 0, wire::Op::Status).scope;
    dispatch(
        &mut job,
        f.session_mut(0),
        &lock,
        scope,
        wire::Op::Transaction(wire::Control::Begin),
    )
    .result
    .unwrap();
    dispatch(
        &mut job,
        f.session_mut(0),
        &lock,
        scope,
        wire::Op::Open {
            cursor: "l400_sql_cursor_99".into(),
            query: query(),
        },
    )
    .result
    .unwrap();
    let result = ok(issue(&mut job, &mut f, &lock, "CALL", "PGM(APP/CLJOB)"));
    assert!(result.message.is_empty());
    assert_eq!(result.session.unwrap().job_id, caller);
    assert_eq!(f.session(0).call_depth, 0);
    let fetched = dispatch(
        &mut job,
        f.session_mut(0),
        &lock,
        scope,
        wire::Op::Fetch {
            cursor: "l400_sql_cursor_99".into(),
            columns: 1,
            bounds: query().bounds,
        },
    );
    assert_eq!(fetched.transaction, wire::Tx::Active);
    assert!(
        matches!(fetched.result.unwrap(),wire::Reply::Rows{rows,..} if rows==[vec![Some("41".into())]])
    );
    assert_eq!(
        *log.lock().unwrap(),
        [
            "enter-call",
            "command:STRSQL:APP:UPDATE synthetic SET amount=amount+0.01",
            "leave-call"
        ]
    );
    assert!(!trace.lock().unwrap().iter().any(|(r, _)| matches!(
        r.operation,
        wire::Op::Transaction(wire::Control::Commit | wire::Control::Rollback)
    )));
}

pub(super) fn issue(
    job: &mut Job,
    f: &mut Fixture,
    lock: &Arc<RwLock<()>>,
    command: &str,
    raw: &str,
) -> Response {
    service::execute_request_with_resources(
        f.session_mut(0),
        Request {
            version: service::PROTOCOL_VERSION,
            command: command.into(),
            arguments: crate::cl::tokenize(raw).unwrap(),
            structured: true,
        },
        lock,
        None,
        job,
        None,
    )
}
pub(super) fn write_source(job: &mut Job, f: &mut Fixture, lock: &Arc<RwLock<()>>, source: &str) {
    let r = ok(issue(
        job,
        f,
        lock,
        "L400SRC",
        "OP(READ) FILE(APP/CLSOURCE) MBR(MAIN)",
    ));
    let revision = r.tables[0].rows[0][1].as_ref().unwrap();
    ok(issue(
        job,
        f,
        lock,
        "L400SRC",
        &format!(
            "OP(WRITE) FILE(APP/CLSOURCE) MBR(MAIN) REVISION({revision}) CONTENT({})",
            crate::cl::quote_value(source)
        ),
    ));
}
pub(super) fn prepared(sql: Option<&str>) -> (Fixture, Job, Arc<RwLock<()>>) {
    let mut f = Fixture::new();
    f.rights("APP", L400Authority::All);
    let lock = Arc::new(RwLock::new(()));
    f.session_mut(0).writer_catalog = Some(lock.clone());
    f.session_mut(0).context.current_library = "APP".into();
    let tools = f.root.path().join(".cl-tools");
    fs::create_dir(&tools).unwrap();
    fs::write(tools.join("libl400.a"), []).unwrap();
    let config = tools.join("toolchain.json");
    fs::write(
        &config,
        serde_json::to_vec(&serde_json::json!({"library_directory":tools})).unwrap(),
    )
    .unwrap();
    let owner = service::lifetime::Owner::acquire(f.root.path()).unwrap();
    let toolchain = service::compile::Toolchain::load(&config, &owner).unwrap();
    f._toolchain_lifetime_owner = Some(owner);
    f.session_mut(0).toolchain = Some(Arc::new(toolchain));
    let mut job = Job::for_channel();
    ok(issue(
        &mut job,
        &mut f,
        &lock,
        "CRTSRCPF",
        "FILE(APP/CLSOURCE)",
    ));
    ok(issue(
        &mut job,
        &mut f,
        &lock,
        "ADDPFM",
        "FILE(APP/CLSOURCE) MBR(MAIN) SRCTYPE(CLP)",
    ));
    let mut source = "PGM\n".to_string();
    if let Some(sql) = sql {
        source.push_str(&format!("RUNSQL SQL({})\n", crate::cl::quote_value(sql)));
    }
    source.push_str("SNDPGMMSG MSG('same caller')\nENDPGM");
    write_source(&mut job, &mut f, &lock, &source);
    ok(issue(
        &mut job,
        &mut f,
        &lock,
        "CRTCLPGM",
        "PGM(APP/CLJOB) SRCFILE(APP/CLSOURCE) SRCMBR(MAIN) L400CTX(*JOB)",
    ));
    let path = f.root.path().join("APP/CLJOB");
    assert_eq!(
        xattr::get(&path, object::L400_OBJATTR_ATTR)
            .unwrap()
            .unwrap(),
        b"CLJOB1"
    );
    assert!(fs::read(&path).unwrap().starts_with(b"L400CLJOB1\n"));
    crate::storage::verify_toolchain_manifest(&path).unwrap();
    (f, job, lock)
}
#[test]
fn cl_integrated_consumer_uses_same_job_transaction_and_open_cursor() {
    let (mut f, mut job, lock) = prepared(Some(UPDATE));
    let (log, trace, _, _) = attach(&mut f, 0);
    let id = f.session(0).job_id.clone();
    let scope = dispatch(&mut job, f.session_mut(0), &lock, 0, wire::Op::Status).scope;
    dispatch(
        &mut job,
        f.session_mut(0),
        &lock,
        scope,
        wire::Op::Transaction(wire::Control::Begin),
    )
    .result
    .unwrap();
    dispatch(
        &mut job,
        f.session_mut(0),
        &lock,
        scope,
        wire::Op::Open {
            cursor: "l400_sql_cursor_99".into(),
            query: query(),
        },
    )
    .result
    .unwrap();
    let r = ok(issue(&mut job, &mut f, &lock, "CALL", "PGM(APP/CLJOB)"));
    assert!(r.message.contains("[L400 SNDPGMMSG] same caller"));
    assert_eq!(r.session.unwrap().job_id, id);
    let fetched = dispatch(
        &mut job,
        f.session_mut(0),
        &lock,
        scope,
        wire::Op::Fetch {
            cursor: "l400_sql_cursor_99".into(),
            columns: 1,
            bounds: query().bounds,
        },
    );
    assert_eq!(fetched.transaction, wire::Tx::Active);
    assert!(
        matches!(fetched.result.unwrap(),wire::Reply::Rows{rows,..} if rows==[vec![Some("41".into())]])
    );
    let t = trace.lock().unwrap();
    assert_eq!(
        t.iter()
            .filter(|(r, _)| matches!(r.operation, wire::Op::Status))
            .count(),
        1
    );
    assert!(!t.iter().any(|(r, _)| matches!(
        r.operation,
        wire::Op::Transaction(wire::Control::Commit | wire::Control::Rollback)
    )));
    assert!(t.iter().skip(1).all(|(r, _)| r.scope == scope));
    assert_eq!(
        *log.lock().unwrap(),
        [
            "enter-call",
            "command:STRSQL:APP:UPDATE synthetic SET amount=amount+0.01",
            "leave-call"
        ]
    );
}
#[test]
fn cl_integrated_without_sql_executes_and_exposes_its_build_record() {
    let (mut f, mut job, lock) = prepared(None);
    let r = ok(issue(&mut job, &mut f, &lock, "CALL", "PGM(APP/CLJOB)"));
    assert!(r.message.contains("same caller"));
    assert!(f.session(0).database.is_none());
    let view = ok(issue(&mut job, &mut f, &lock, "DSPPGM", "PGM(APP/CLJOB)"));
    assert_eq!(
        view.tables[0].rows[0][2].as_deref(),
        Some("CLJOB1; same caller job, closed literal commands")
    );
}
#[test]
fn cl_integrated_failed_recompile_retains_payload_objid_and_authorities() {
    let (mut f, mut job, lock) = prepared(None);
    let path = f.root.path().join("APP/CLJOB");
    let bytes = fs::read(&path).unwrap();
    let id = service::filesystem::object_id(&path).unwrap();
    let auth = xattr::get(&path, crate::auth::L400_AUTH_ATTR).unwrap();
    write_source(&mut job, &mut f, &lock, "PGM\nCALL PGM(APP/OTHER)\nENDPGM");
    assert!(
        !issue(
            &mut job,
            &mut f,
            &lock,
            "CRTCLPGM",
            "PGM(APP/CLJOB) SRCFILE(APP/CLSOURCE) SRCMBR(MAIN) L400CTX(*JOB) REPLACE(*YES)"
        )
        .succeeded()
    );
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert_eq!(service::filesystem::object_id(&path).unwrap(), id);
    assert_eq!(
        xattr::get(&path, crate::auth::L400_AUTH_ATTR).unwrap(),
        auth
    );
}
#[test]
fn cl_integrated_sqlstate_stops_before_message_without_rollback_or_replay() {
    let (mut f, mut job, lock) = prepared(Some("synthetic failure"));
    let (log, trace, _, _) = attach(&mut f, 0);
    let scope = dispatch(&mut job, f.session_mut(0), &lock, 0, wire::Op::Status).scope;
    dispatch(
        &mut job,
        f.session_mut(0),
        &lock,
        scope,
        wire::Op::Transaction(wire::Control::Begin),
    )
    .result
    .unwrap();
    let r = issue(&mut job, &mut f, &lock, "CALL", "PGM(APP/CLJOB)");
    assert_eq!(r.code, "CPF0001");
    assert!(r.message.contains("23505"));
    assert!(!r.message.contains("same caller"));
    assert_eq!(
        dispatch(&mut job, f.session_mut(0), &lock, scope, wire::Op::Status).transaction,
        wire::Tx::Failed
    );
    assert_eq!(
        log.lock()
            .unwrap()
            .iter()
            .filter(|s| s.starts_with("command:"))
            .count(),
        1
    );
    assert!(!trace.lock().unwrap().iter().any(|(r, _)| matches!(
        r.operation,
        wire::Op::Transaction(wire::Control::Commit | wire::Control::Rollback)
    )));
}
#[test]
fn cl_integrated_changed_objid_after_sql_rejects_acceptance_without_replay() {
    let (mut f, mut job, lock) = prepared(Some(UPDATE));
    let path = f.root.path().join("APP/CLJOB");
    let port = Port::new(&f.owner(0));
    let records = Records::default();
    let log = records.log.clone();
    f.session_mut(0).database = Some(Box::new(DataPort {
        port,
        records,
        lose: Default::default(),
        corrupt: Default::default(),
        live: Default::default(),
        hook: Some(Box::new(move || {
            xattr::set(&path, object::L400_ID_ATTR, b"changed-after-sql").unwrap();
        })),
    }));
    let r = issue(&mut job, &mut f, &lock, "CALL", "PGM(APP/CLJOB)");
    assert!(!r.succeeded());
    assert!(r.message.contains("changed"));
    assert_eq!(
        log.lock()
            .unwrap()
            .iter()
            .filter(|s| s.starts_with("command:"))
            .count(),
        1
    );
    assert!(!r.message.contains("same caller"));
}
#[test]
fn cl_integrated_invalid_known_payload_and_legacy_bound_program_never_fall_through() {
    for legacy in [false, true] {
        let (mut f, mut job, lock) = prepared(None);
        let (_, trace, _, _) = attach(&mut f, 0);
        dispatch(&mut job, f.session_mut(0), &lock, 0, wire::Op::Status)
            .result
            .unwrap();
        let path = f.root.path().join("APP/CLJOB");
        if legacy {
            xattr::set(&path, object::L400_OBJATTR_ATTR, b"CL").unwrap();
        } else {
            fs::write(&path, b"L400CLJOB1\nPGM\nCALL PGM(APP/X)\nENDPGM").unwrap();
        }
        let r = issue(&mut job, &mut f, &lock, "CALL", "PGM(APP/CLJOB)");
        assert!(!r.succeeded());
        if legacy {
            assert!(
                r.message
                    .contains("Resource job cannot enter legacy ELF/second SQL context")
            );
        } else {
            assert!(r.message.contains("closed CL plan subset"));
        }
        assert_eq!(trace.lock().unwrap().len(), 1);
    }
}
#[test]
fn cl_integrated_execute_authority_revoked_prevents_any_sql() {
    for spec in ["APP/CLJOB", "QSYS/STRSQL", "QSYS/CALL"] {
        let (mut f, mut job, lock) = prepared(Some(UPDATE));
        let (_, trace, _, _) = attach(&mut f, 0);
        let path = f.root.path().join(spec);
        let (daemon, _) = crate::identity::named_account("DAEMON").unwrap().unwrap();
        xattr::set(&path, object::L400_OWNER_ATTR, b"DAEMON").unwrap();
        xattr::set(
            &path,
            object::L400_OWNER_UID_ATTR,
            daemon.to_string().as_bytes(),
        )
        .unwrap();
        f.rights(spec, L400Authority::Exclude);
        let r = issue(&mut job, &mut f, &lock, "CALL", "PGM(APP/CLJOB)");
        assert!(!r.succeeded());
        assert!(trace.lock().unwrap().is_empty());
    }
}

#[test]
fn cl_integrated_unknown_sql_acknowledgement_is_not_replayed_on_another_call() {
    let (mut f, mut job, lock) = prepared(Some(UPDATE));
    let (log, _, lose, _) = attach(&mut f, 0);
    dispatch(&mut job, f.session_mut(0), &lock, 0, wire::Op::Status)
        .result
        .unwrap();
    lose.store(true, Ordering::Relaxed);
    let first = issue(&mut job, &mut f, &lock, "CALL", "PGM(APP/CLJOB)");
    assert!(!first.succeeded());
    // Transport loss supplies no server SQLSTATE. Preserve that absence.
    assert!(
        first.message.contains("SQLSTATE unknown"),
        "{}",
        first.message
    );
    assert!(
        first.message.contains("Transport/Unknown"),
        "{}",
        first.message
    );
    assert!(!issue(&mut job, &mut f, &lock, "CALL", "PGM(APP/CLJOB)").succeeded());
    assert_eq!(
        log.lock()
            .unwrap()
            .iter()
            .filter(|s| s.starts_with("command:"))
            .count(),
        1
    );
}
