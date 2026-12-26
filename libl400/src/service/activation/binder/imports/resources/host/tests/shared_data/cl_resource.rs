//! Authenticated catalog CL called inside the actual retained Resource entry.
//! Only the physical data port is synthetic; no PG or installed daemon.
use super::cl_integrated::{issue, prepared, write_source};
use super::*;
use crate::service::activation::binder::imports::resources::host::admission::Candidate;

fn entry(
    _: &mut ed::State,
    args: &mut Arguments<'_>,
    context: &mut Context<'_, '_, mixed::State>,
) -> Result<Option<String>, String> {
    let mode = args.get(0)?.to_string();
    if mode == "2" {
        panic!("owned Resource fixture unwind");
    }
    let result = context.call_cl("APP/CLJOB");
    if mode == "1" && result.is_err() {
        args.set(1, "99.00".into())?;
        return Ok(Some("99".into()));
    }
    let output = result.map_err(|e| format!("{e:?}"))?;
    assert!(output.contains("same caller"));
    args.set(1, "1.00".into())?;
    Ok(Some("1".into()))
}
fn own(f: &mut Fixture, lock: &Arc<RwLock<()>>) -> own_services::Program {
    own_entry(f, lock, entry)
}
type Entry = fn(
    &mut ed::State,
    &mut Arguments<'_>,
    &mut Context<'_, '_, mixed::State>,
) -> Result<Option<String>, String>;
pub(super) fn own_entry(
    f: &mut Fixture,
    lock: &Arc<RwLock<()>>,
    invoke: Entry,
) -> own_services::Program {
    let candidate = Candidate::rust("APP/RCALL".into(), "resource-cl-id".into(), move || {
        mixed::rust_registry(
            descriptor(
                "RCALL".into(),
                "own-Rust-CL-consumer".into(),
                vec![export()],
            ),
            profile(vec![]),
            Requirements {
                cl: false,
                sql: true,
                display: None,
            },
            b"authenticated-cl-consumer-v1".to_vec(),
            invoke,
            || Ok(ed::state()),
        )
    })
    .unwrap();
    let mut p = own_services::Program::from_service(
        "APP/RCALL".into(),
        "resource-cl-id".into(),
        candidate.artifact(),
        "RUN",
    )
    .unwrap();
    p.work = 512;
    install(f, "RCALL", "resource-cl-id", candidate.artifact());
    f.rights("APP/RCALL", L400Authority::All);
    let provider = own_services::ReviewedServices::new(vec![candidate])
        .unwrap()
        .bind(f.root.path(), &f.session(0).lifetime)
        .unwrap();
    provider.admit(f.session(0), "APP/RCALL", lock).unwrap();
    f.session_mut(0).own_services = Some(provider);
    p
}
#[test]
fn authenticated_cl_resource_retains_the_exact_job_transaction_cursor_and_database_slot() {
    let (mut f, mut job, lock) = prepared(Some("UPDATE synthetic SET amount=amount+0.01"));
    let p = own(&mut f, &lock);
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
    let result = job
        .invoke(f.session_mut(0), &p, &["0".into()], lock.clone())
        .unwrap();
    let reply: Reply = serde_json::from_str(&result).unwrap();
    assert_eq!(reply.result.as_deref(), Some("1"));
    assert_eq!(f.session(0).job_id, caller);
    assert!(f.session(0).database.is_some());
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
    fetched.result.unwrap();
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
fn authenticated_cl_resource_authorities_fail_before_their_effect_without_legacy_fallback() {
    for spec in ["APP/CLJOB", "QSYS/STRSQL", "QSYS/CALL", "QSYS/SNDPGMMSG"] {
        let (mut f, mut job, lock) = prepared(Some("UPDATE synthetic SET amount=amount+0.01"));
        let p = own(&mut f, &lock);
        let (log, _, _, _) = attach(&mut f, 0);
        let path = f.root.path().join(spec);
        let (uid, _) = crate::identity::named_account("DAEMON").unwrap().unwrap();
        xattr::set(&path, object::L400_OWNER_ATTR, b"DAEMON").unwrap();
        xattr::set(
            &path,
            object::L400_OWNER_UID_ATTR,
            uid.to_string().as_bytes(),
        )
        .unwrap();
        f.rights(spec, L400Authority::Exclude);
        assert!(
            job.invoke(f.session_mut(0), &p, &["0".into()], lock)
                .is_err()
        );
        assert!(f.session(0).database.is_some());
        assert_eq!(
            log.lock()
                .unwrap()
                .iter()
                .filter(|s| s.starts_with("command:"))
                .count(),
            usize::from(spec == "QSYS/SNDPGMMSG")
        );
    }
}
#[test]
fn authenticated_cl_resource_late_objid_replacement_rejects_without_replay_and_restores_database() {
    let (mut f, mut job, lock) = prepared(Some("UPDATE synthetic SET amount=amount+0.01"));
    let p = own(&mut f, &lock);
    let path = f.root.path().join("APP/CLJOB");
    let records = Records::default();
    let log = records.log.clone();
    f.session_mut(0).database = Some(Box::new(DataPort {
        port: Port::new(&f.owner(0)),
        records,
        lose: Default::default(),
        corrupt: Default::default(),
        live: Default::default(),
        hook: Some(Box::new(move || {
            xattr::set(&path, object::L400_ID_ATTR, b"replaced-after-effect").unwrap()
        })),
    }));
    assert!(
        job.invoke(f.session_mut(0), &p, &["1".into()], lock)
            .is_err()
    );
    assert!(f.session(0).database.is_some());
    assert_eq!(
        log.lock()
            .unwrap()
            .iter()
            .filter(|s| s.starts_with("command:"))
            .count(),
        1
    );
}
#[test]
fn authenticated_cl_resource_caught_sql_failure_never_accepts_output_or_rolls_back() {
    let (mut f, mut job, lock) = prepared(None);
    write_source(
        &mut job,
        &mut f,
        &lock,
        "PGM\nRUNSQL SQL('synthetic failure')\nSNDPGMMSG MSG('same caller')\nENDPGM",
    );
    assert!(
        issue(
            &mut job,
            &mut f,
            &lock,
            "CRTCLPGM",
            "PGM(APP/CLJOB) SRCFILE(APP/CLSOURCE) SRCMBR(MAIN) L400CTX(*JOB) REPLACE(*YES)"
        )
        .succeeded()
    );
    let p = own(&mut f, &lock);
    let (log, trace, _, _) = attach(&mut f, 0);
    assert!(
        job.invoke(f.session_mut(0), &p, &["1".into()], lock)
            .is_err()
    );
    assert!(f.session(0).database.is_some());
    assert_eq!(
        log.lock()
            .unwrap()
            .iter()
            .filter(|s| s.starts_with("command:"))
            .count(),
        1
    );
    assert!(
        !trace
            .lock()
            .unwrap()
            .iter()
            .any(|(r, _)| matches!(r.operation, wire::Op::Transaction(wire::Control::Rollback)))
    );
}

#[test]
fn authenticated_cl_resource_shared_call_and_work_limits_stop_before_sql() {
    for calls in [true, false] {
        let (mut f, mut job, lock) = prepared(Some("UPDATE synthetic SET amount=amount+0.01"));
        let mut p = own(&mut f, &lock);
        if calls {
            p.calls = 1;
        } else {
            p.work = 5;
        }
        let (log, _, _, _) = attach(&mut f, 0);
        assert!(
            job.invoke(f.session_mut(0), &p, &["1".into()], lock)
                .is_err()
        );
        assert!(f.session(0).database.is_some());
        assert_eq!(
            log.lock()
                .unwrap()
                .iter()
                .filter(|s| s.starts_with("command:"))
                .count(),
            0
        );
    }
}
#[test]
fn authenticated_cl_resource_sql_preserves_the_callers_execution_context() {
    let (mut f, mut job, lock) = prepared(Some("UPDATE synthetic SET amount=amount+0.01"));
    let p = own(&mut f, &lock);
    let expected = f.session(0).context.clone();
    let records = Records::default();
    f.session_mut(0).database = Some(Box::new(DataPort {
        port: Port::new(&f.owner(0)),
        records,
        lose: Default::default(),
        corrupt: Default::default(),
        live: Default::default(),
        hook: Some(Box::new(move || {
            let current =
                crate::context::current().expect("physical SQL must run under caller context");
            assert_eq!(current.root, expected.root);
            assert_eq!(current.identity, expected.identity);
            assert_eq!(current.current_library, expected.current_library);
        })),
    }));
    assert!(crate::context::current().is_none());
    job.invoke(f.session_mut(0), &p, &["0".into()], lock)
        .unwrap();
    assert!(crate::context::current().is_none());
}
#[test]
fn authenticated_cl_resource_unknown_sql_is_not_replayed_or_healed() {
    let (mut f, mut job, lock) = prepared(Some("UPDATE synthetic SET amount=amount+0.01"));
    let p = own(&mut f, &lock);
    let (log, trace, lose, _) = attach(&mut f, 0);
    lose.store(true, Ordering::Relaxed);
    for _ in 0..2 {
        assert!(
            job.invoke(f.session_mut(0), &p, &["1".into()], lock.clone())
                .is_err()
        );
    }
    assert!(f.session(0).database.is_some());
    assert!(
        !f.session(0)
            .database
            .as_ref()
            .unwrap()
            .resource_health()
            .unwrap()
            .usable()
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
fn authenticated_cl_resource_caught_producer_panic_restores_the_same_box_without_sql_cleanup() {
    let (mut f, mut job, lock) = prepared(None);
    let p = own(&mut f, &lock);
    let (log, trace, _, _) = attach(&mut f, 0);
    let before = &**f.session(0).database.as_ref().unwrap() as *const dyn data::JobSession;
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        job.invoke(f.session_mut(0), &p, &["2".into()], lock)
    }));
    // Mixed Rust entry catches the producer panic before the SQL loan is unwound.
    // With no SQL effect or unknown acknowledgement, do not invent poisoning.
    assert!(result.is_ok() && result.unwrap().is_err());
    let after = &**f.session(0).database.as_ref().unwrap() as *const dyn data::JobSession;
    assert!(std::ptr::addr_eq(before, after));
    assert!(
        f.session(0)
            .database
            .as_ref()
            .unwrap()
            .resource_health()
            .unwrap()
            .usable()
    );
    assert_eq!(
        log.lock()
            .unwrap()
            .iter()
            .filter(|s| s.starts_with("command:"))
            .count(),
        0
    );
    assert!(!trace.lock().unwrap().iter().any(|(r, _)| matches!(
        r.operation,
        wire::Op::Transaction(wire::Control::Commit | wire::Control::Rollback)
    )));
}
