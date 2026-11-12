//! Actual authenticated Job/Context with no database slot and no synthetic SQL driver.
use super::cl_integrated::{issue, prepared, write_source};
use super::*;
use crate::compiler::cl_dynamic as cl;
use crate::service::activation::binder::imports::resources::host::admission::Candidate;
thread_local! { static OBSERVED: std::cell::RefCell<Vec<(bool, i64)>> = const { std::cell::RefCell::new(Vec::new()) }; }
thread_local! { static RESPONSES: std::cell::RefCell<Vec<crate::service::Response>> = const { std::cell::RefCell::new(Vec::new()) }; }
fn responses() -> Vec<crate::service::Response> {
    RESPONSES.with(|v| std::mem::take(&mut *v.borrow_mut()))
}
fn observed() -> Vec<(bool, i64)> {
    OBSERVED.with(|v| std::mem::take(&mut *v.borrow_mut()))
}

fn wire_request(raw: &str) -> crate::service::Request {
    crate::service::Request {
        version: crate::service::PROTOCOL_VERSION,
        command: "CALL".into(),
        arguments: crate::cl::tokenize(raw).unwrap(),
        structured: true,
    }
}
fn entry(
    _: &mut (),
    args: &mut Arguments<'_>,
    context: &mut Context<'_, '_, mixed::State>,
) -> Result<Option<String>, String> {
    let mode = args.get(0)?.to_string();
    if mode == "14" {
        return direct::stop_probe_entry(context);
    }
    if mode == "5" {
        panic!("own CL-only producer unwind");
    }
    let mut frame = if mode == "2" {
        cl::CallerFrame::new(cl::Scope::new())
    } else {
        context.cl_frame().map_err(|e| e.to_string())?
    };
    frame
        .define("&X", cl::Width::Int4, 7)
        .map_err(|e| format!("{e:?}"))?;
    if ["9", "10", "11", "12", "13"].contains(&mode.as_str()) {
        let raw = if mode == "9" {
            "PGM(APP/CLJOB) PARM((3 (*INT 4)) (4 (*INT 4)))"
        } else {
            "PGM(APP/CLJOB) PARM(&X &X)"
        };
        let request = wire_request(raw);
        let response = match mode.as_str() {
            "11" => crate::cancellation::scope(
                Arc::new(std::sync::atomic::AtomicBool::new(true)),
                || context.respond_cl_wire_candidate(&request),
            ),
            "12" => crate::cancellation::deadline(std::time::Duration::ZERO, || {
                context.respond_cl_wire_candidate(&request)
            }),
            "13" => {
                let (monitor, peer) = std::os::unix::net::UnixStream::pair().unwrap();
                drop(peer);
                crate::cancellation::peer(monitor, || context.respond_cl_wire_candidate(&request))
            }
            _ => context.respond_cl_wire_candidate(&request),
        };
        let accepted = response.succeeded();
        RESPONSES.with(|v| v.borrow_mut().push(response));
        let value = frame.value("&X").map_err(|e| format!("{e:?}"))?;
        OBSERVED.with(|v| v.borrow_mut().push((accepted, value)));
        let value = if accepted { value } else { 99 };
        args.set(1, format!("{value}.00"))?;
        return Ok(Some(value.to_string()));
    }
    let raw = match mode.as_str() {
        "1" => "PGM(APP/CLJOB) PARM((3 (*INT 4)) (4 (*INT 4)))",
        "3" => "PGM(APP/CLJOB) PGM(APP/CLJOB) PARM(&X &X)",
        _ => "PGM(APP/CLJOB) PARM(&X &X)",
    };
    let result = match mode.as_str() {
        "6" => context.call_cl_wire_candidate(&wire_request(
            "PGM(APP/CLJOB) PARM((3 (*INT 4)) (4 (*INT 4)))",
        )),
        "7" => context.call_cl_wire_candidate(&wire_request("PGM(APP/CLJOB) PARM(&X &X)")),
        "8" => context.call_cl_wire_candidate(&wire_request("PGM(APP/CLJOB) PARM('3' 3)")),
        _ => context.call_cl_invocation(raw, &mut frame),
    };
    let value = frame.value("&X").map_err(|e| format!("{e:?}"))?;
    OBSERVED.with(|v| v.borrow_mut().push((result.is_ok(), value)));
    // Catch deliberately; the actual invocation budget must prevent acceptance.
    let output = if result.is_ok() { value } else { 99 };
    args.set(1, format!("{output}.00"))?;
    Ok(Some(output.to_string()))
}
fn setup(
    source: &str,
    sql: bool,
) -> (
    Fixture,
    own_services::Job,
    Arc<RwLock<()>>,
    own_services::Program,
) {
    let (mut f, mut job, lock) = prepared(None);
    write_source(&mut job, &mut f, &lock, source);
    let response = issue(
        &mut job,
        &mut f,
        &lock,
        "CRTCLPGM",
        "PGM(APP/CLJOB) SRCFILE(APP/CLSOURCE) SRCMBR(MAIN) L400CTX(*JOBPARM) REPLACE(*YES)",
    );
    assert!(response.succeeded(), "{}", response.message);
    let candidate = Candidate::rust("APP/PURE".into(), "pure-cl-id".into(), move || {
        Ok(pure_registry(sql))
    })
    .unwrap();
    let mut program = own_services::Program::from_service(
        "APP/PURE".into(),
        "pure-cl-id".into(),
        candidate.artifact(),
        "RUN",
    )
    .unwrap();
    program.work = 512;
    install(&f, "PURE", "pure-cl-id", candidate.artifact());
    f.rights("APP/PURE", L400Authority::All);
    let provider = own_services::ReviewedServices::new(vec![candidate])
        .unwrap()
        .bind(f.root.path(), &f.session(0).lifetime)
        .unwrap();
    provider.admit(f.session(0), "APP/PURE", &lock).unwrap();
    f.session_mut(0).own_services = Some(provider);
    assert!(f.session(0).database.is_none());
    (f, job, lock, program)
}
const SOURCE: &str = "PGM PARM(&A &B)\nDCL VAR(&A) TYPE(*INT)\nDCL VAR(&B) TYPE(*INT)\nCHGVAR VAR(&A) VALUE(1)\nCHGVAR VAR(&B) VALUE(&A + 1)\nSNDPGMMSG MSG('pure')\nENDPGM";
#[test]
fn empty_capability_stays_rejected_and_legacy_serialization_is_unchanged() {
    assert!(
        Requirements {
            cl: false,
            sql: false,
            display: None
        }
        .validate()
        .is_err()
    );
    let old = Requirements {
        cl: false,
        sql: true,
        display: None,
    };
    assert_eq!(
        serde_json::to_string(&old).unwrap(),
        r#"{"sql":true,"display":null}"#
    );
    assert!(
        !serde_json::from_str::<Requirements>(r#"{"sql":true,"display":null}"#)
            .unwrap()
            .cl
    );
    let pure = Requirements {
        cl: true,
        sql: false,
        display: None,
    };
    pure.validate().unwrap();
    assert!(
        serde_json::to_string(&pure)
            .unwrap()
            .contains("\"cl\":true")
    );
}
#[test]
fn actual_cl_only_job_aliases_and_literals_need_no_database_or_sql_session() {
    for (mode, expected) in [("0", 2), ("1", 7)] {
        observed();
        let (mut f, mut job, lock, program) = setup(SOURCE, false);
        let caller = f.session(0).job_id.clone();
        let result = job
            .invoke(f.session_mut(0), &program, &[mode.into()], lock)
            .unwrap();
        let reply: Reply = serde_json::from_str(&result).unwrap();
        assert_eq!(reply.result, Some(expected.to_string()));
        assert_eq!(observed(), [(true, expected)]);
        assert!(f.session(0).database.is_none());
        assert_eq!(f.session(0).job_id, caller);
        assert!(job.finish().unwrap().teardown.succeeded());
    }
}
#[test]
fn foreign_frame_and_caught_syntax_cannot_accept_output_without_sql() {
    for mode in ["2", "3"] {
        observed();
        let (mut f, mut job, lock, program) = setup(SOURCE, false);
        assert!(
            job.invoke(f.session_mut(0), &program, &[mode.into()], lock)
                .is_err()
        );
        assert_eq!(observed(), [(false, 7)]);
        assert!(f.session(0).database.is_none());
        assert!(job.finish().unwrap().teardown.succeeded());
    }
}
#[test]
fn declared_sql_provider_still_requires_the_real_caller_sql_loan() {
    observed();
    let (mut f, mut job, lock, program) = setup(SOURCE, true);
    let error = job
        .invoke(f.session_mut(0), &program, &["0".into()], lock)
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("Caller has no configured SQL job session")
    );
    assert!(observed().is_empty());
    assert!(f.session(0).database.is_none());
}
#[test]
fn cl_only_undeclared_sql_is_rejected_without_creating_a_driver() {
    observed();
    let source = SOURCE.replace("SNDPGMMSG", "RUNSQL SQL('SELECT 1')\nSNDPGMMSG");
    let (mut f, mut job, lock, program) = setup(&source, false);
    assert!(
        job.invoke(f.session_mut(0), &program, &["0".into()], lock)
            .is_err()
    );
    assert_eq!(observed(), [(false, 2)]);
    assert!(f.session(0).database.is_none());
    assert!(job.finish().unwrap().teardown.succeeded());
}
#[test]
fn cl_only_call_work_and_depth_quotas_are_not_recreated() {
    for mode in [0, 1, 2] {
        observed();
        let (mut f, mut job, lock, mut program) = setup(SOURCE, false);
        match mode {
            0 => program.calls = 1,
            1 => program.work = 16,
            _ => program.depth = 1,
        }
        assert!(
            job.invoke(f.session_mut(0), &program, &["0".into()], lock)
                .is_err()
        );
        let records = observed();
        assert!(records.is_empty() || !records[0].0);
        assert!(f.session(0).database.is_none());
        assert!(job.finish().unwrap().teardown.succeeded());
    }
}
#[test]
fn cl_only_callee_and_command_authority_still_precede_unapproved_effects() {
    for spec in ["APP/CLJOB", "QSYS/CALL", "QSYS/SNDPGMMSG"] {
        observed();
        let (mut f, mut job, lock, program) = setup(SOURCE, false);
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
            job.invoke(f.session_mut(0), &program, &["0".into()], lock)
                .is_err()
        );
        assert_eq!(
            observed(),
            [(false, if spec == "QSYS/SNDPGMMSG" { 2 } else { 7 })]
        );
        assert!(f.session(0).database.is_none());
        assert!(job.finish().unwrap().teardown.succeeded());
    }
}

#[test]
fn cl_only_unwind_cannot_recreate_resources_or_accept_a_later_call() {
    observed();
    let (mut f, mut job, lock, program) = setup(SOURCE, false);
    let first = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        job.invoke(f.session_mut(0), &program, &["5".into()], lock.clone())
    }));
    assert!(first.is_err() || first.unwrap().is_err());
    assert!(
        job.invoke(f.session_mut(0), &program, &["0".into()], lock)
            .is_err()
    );
    assert!(observed().is_empty());
    assert!(f.session(0).database.is_none());
    // Teardown may report a poisoned state; it must never create a SQL facade or retry execution.
    let _ = job.finish();
}

#[test]
fn cl_only_root_cannot_hide_a_sql_import_or_construct_a_replacement_sql_facade() {
    observed();
    let (mut f, mut job, lock, _) = setup(SOURCE, false);
    let leaf = Candidate::rust("APP/LEAF".into(), "sql-leaf-id".into(), || {
        mixed::rust_registry(
            descriptor("LEAF".into(), "own-sql-leaf".into(), vec![export()]),
            profile(vec![]),
            Requirements {
                cl: false,
                sql: true,
                display: None,
            },
            b"sql-leaf-v1".to_vec(),
            entry,
            || Ok(()),
        )
    })
    .unwrap();
    let leaf_pin = Import {
        alias: "NEEDS_SQL".into(),
        service: "APP/LEAF".into(),
        object_id: "sql-leaf-id".into(),
        artifact_sha256: crate::spool::digest(leaf.artifact()),
        export: export(),
    };
    let root = Candidate::rust("APP/PURE".into(), "pure-cl-id".into(), move || {
        mixed::rust_registry(
            descriptor("PURE".into(), "own-mixed-root".into(), vec![export()]),
            profile(vec![leaf_pin.clone()]),
            Requirements {
                cl: true,
                sql: false,
                display: None,
            },
            b"cl-root-needs-sql-v1".to_vec(),
            entry,
            || Ok(()),
        )
    })
    .unwrap();
    install(&f, "LEAF", "sql-leaf-id", leaf.artifact());
    install(&f, "PURE", "pure-cl-id", root.artifact());
    f.rights("APP/LEAF", L400Authority::All);
    f.rights("APP/PURE", L400Authority::All);
    let program = own_services::Program::from_service(
        "APP/PURE".into(),
        "pure-cl-id".into(),
        root.artifact(),
        "RUN",
    )
    .unwrap();
    let provider = own_services::ReviewedServices::new(vec![root, leaf])
        .unwrap()
        .bind(f.root.path(), &f.session(0).lifetime)
        .unwrap();
    provider.admit(f.session(0), "APP/LEAF", &lock).unwrap();
    provider.admit(f.session(0), "APP/PURE", &lock).unwrap();
    f.session_mut(0).own_services = Some(provider);
    let error = job
        .invoke(f.session_mut(0), &program, &["0".into()], lock)
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("Caller has no configured SQL job session")
    );
    assert!(observed().is_empty());
    assert!(f.session(0).database.is_none());
}

#[test]
fn empty_registration_cannot_mint_a_cl_only_capability_without_a_declared_root() {
    let (mut f, _, lock) = prepared(None);
    let result = f
        .session_mut(0)
        .with_resource_host(vec![], lock, |_| Ok(()));
    assert!(result.is_err());
    assert!(f.session(0).database.is_none());
    assert!(f.session(0).resource_job.is_none());
}

#[test]
fn pending_wire_literal_adapter_keeps_private_constants_and_actual_caller_job() {
    observed();
    let (mut f, mut job, lock, program) = setup(SOURCE, false);
    let owner = f.session(0).job_id.clone();
    let result = job
        .invoke(f.session_mut(0), &program, &["6".into()], lock)
        .unwrap();
    let reply: Reply = serde_json::from_str(&result).unwrap();
    assert_eq!(reply.result, Some("7".into()));
    assert_eq!(observed(), [(true, 7)]);
    assert_eq!(f.session(0).job_id, owner);
    assert!(f.session(0).database.is_none());
    assert!(job.finish().unwrap().teardown.succeeded());
}
#[test]
fn pending_wire_literal_adapter_rejects_even_existing_caller_references_and_caught_bad_types() {
    for mode in ["7", "8"] {
        observed();
        let (mut f, mut job, lock, program) = setup(SOURCE, false);
        assert!(
            job.invoke(f.session_mut(0), &program, &[mode.into()], lock)
                .is_err()
        );
        assert_eq!(observed(), [(false, 7)]);
        assert!(f.session(0).database.is_none());
        assert!(job.finish().unwrap().teardown.succeeded());
    }
}
#[test]
fn pending_wire_literal_adapter_does_not_create_an_independent_call_or_work_budget() {
    for limit in [0, 1, 2] {
        observed();
        let (mut f, mut job, lock, mut program) = setup(SOURCE, false);
        match limit {
            0 => program.calls = 1,
            1 => program.work = 16,
            _ => program.depth = 1,
        }
        assert!(
            job.invoke(f.session_mut(0), &program, &["6".into()], lock)
                .is_err()
        );
        let records = observed();
        assert!(records.is_empty() || !records[0].0);
        assert!(f.session(0).database.is_none());
        assert!(job.finish().unwrap().teardown.succeeded());
    }
}

#[test]
fn pending_wire_candidate_retains_program_and_command_authority_for_private_constants() {
    for spec in ["APP/CLJOB", "QSYS/CALL", "QSYS/SNDPGMMSG"] {
        observed();
        let (mut f, mut job, lock, program) = setup(SOURCE, false);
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
            job.invoke(f.session_mut(0), &program, &["6".into()], lock)
                .is_err()
        );
        assert_eq!(observed(), [(false, 7)]);
        assert!(f.session(0).database.is_none());
        assert!(job.finish().unwrap().teardown.succeeded());
    }
}

#[test]
fn response_candidate_uses_actual_authenticated_session_without_constant_copyout() {
    observed();
    responses();
    let (mut f, mut job, lock, program) = setup(SOURCE, false);
    let expected = f.session(0).info();
    let result = job
        .invoke(f.session_mut(0), &program, &["9".into()], lock)
        .unwrap();
    let outer: Reply = serde_json::from_str(&result).unwrap();
    assert_eq!(outer.result, Some("7".into()));
    let response = responses().pop().unwrap();
    assert_eq!(response.code, "CPF0000");
    assert!(response.message.contains("pure"));
    assert!(response.tables.is_empty());
    assert_eq!(
        serde_json::to_value(response.session.unwrap()).unwrap(),
        serde_json::to_value(expected).unwrap()
    );
    assert_eq!(observed(), [(true, 7)]);
    assert!(f.session(0).database.is_none());
    assert!(job.finish().unwrap().teardown.succeeded());
}
#[test]
fn response_candidate_rejects_client_aliases_and_cannot_accept_a_caught_error() {
    observed();
    responses();
    let (mut f, mut job, lock, program) = setup(SOURCE, false);
    let expected = f.session(0).job_id.clone();
    assert!(
        job.invoke(f.session_mut(0), &program, &["10".into()], lock)
            .is_err()
    );
    let response = responses().pop().unwrap();
    assert_eq!(response.code, "CPF0001");
    assert!(response.tables.is_empty());
    assert_eq!(response.session.unwrap().job_id, expected);
    assert_eq!(observed(), [(false, 7)]);
    assert!(job.finish().unwrap().teardown.succeeded());
}
#[test]
fn response_candidate_checks_cancel_deadline_and_disconnect_before_client_alias_parsing() {
    for mode in ["11", "12", "13"] {
        observed();
        responses();
        let (mut f, mut job, lock, program) = setup(SOURCE, false);
        assert!(
            job.invoke(f.session_mut(0), &program, &[mode.into()], lock)
                .is_err()
        );
        let response = responses().pop().unwrap();
        assert_eq!(response.code, "CPF0001");
        assert!(
            response.message.contains("cancelled"),
            "{}",
            response.message
        );
        assert!(response.tables.is_empty() && response.session.is_none());
        assert_eq!(observed(), [(false, 7)]);
        assert!(!crate::cancellation::requested());
        assert!(job.finish().unwrap().teardown.succeeded());
    }
}
#[test]
fn response_candidate_keeps_real_program_and_command_authority() {
    for spec in ["APP/CLJOB", "QSYS/CALL", "QSYS/SNDPGMMSG"] {
        observed();
        responses();
        let (mut f, mut job, lock, program) = setup(SOURCE, false);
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
            job.invoke(f.session_mut(0), &program, &["9".into()], lock)
                .is_err()
        );
        let response = responses().pop().unwrap();
        assert_eq!(response.code, "CPF0001");
        assert!(response.tables.is_empty());
        assert_eq!(observed(), [(false, 7)]);
        assert!(job.finish().unwrap().teardown.succeeded());
    }
}
#[test]
fn response_candidate_cannot_reset_the_original_call_work_or_depth_quota() {
    for limit in 0..3 {
        observed();
        responses();
        let (mut f, mut job, lock, mut program) = setup(SOURCE, false);
        match limit {
            0 => program.calls = 1,
            1 => program.work = 16,
            _ => program.depth = 1,
        }
        assert!(
            job.invoke(f.session_mut(0), &program, &["9".into()], lock)
                .is_err()
        );
        assert!(
            responses()
                .iter()
                .all(|r| !r.succeeded() && r.tables.is_empty())
        );
        assert!(observed().iter().all(|(ok, _)| !ok));
        assert!(f.session(0).database.is_none());
        assert!(job.finish().unwrap().teardown.succeeded());
    }
}
#[test]
fn response_candidate_finished_job_and_changed_peer_do_not_reenter_or_fabricate_reply() {
    for changed_peer in [false, true] {
        observed();
        responses();
        let (mut f, mut job, lock, program) = setup(SOURCE, false);
        if changed_peer {
            f.session_mut(0).peer.uid = u32::MAX;
        } else {
            assert!(job.finish().is_none());
        }
        assert!(
            job.invoke(f.session_mut(0), &program, &["9".into()], lock)
                .is_err()
        );
        assert!(responses().is_empty());
        assert!(observed().is_empty());
    }
}

fn context_export() -> crate::service::activation::binder::Export {
    crate::service::activation::binder::Export {
        name: "CL_REQUEST".into(),
        native_symbol: "own_cl_request_context_v1".into(),
        semantic_version: 1,
        parameters: vec![],
        result: None,
        context: CONTEXT.into(),
    }
}
fn pure_registry(sql: bool) -> crate::service::activation::binder::imports::Registry<mixed::State> {
    mixed::rust_registry(
        descriptor(
            "PURE".into(),
            "own-cl-only".into(),
            vec![export(), context_export()],
        ),
        profile(vec![]),
        Requirements {
            cl: !sql,
            sql,
            display: None,
        },
        b"actual-cl-only-v1".to_vec(),
        entry,
        || Ok(()),
    )
    .unwrap()
}
#[path = "cl_only/direct.rs"]
mod direct;
