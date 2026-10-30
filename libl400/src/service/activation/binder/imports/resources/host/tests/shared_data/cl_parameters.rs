//! Real authenticated publication/Resource consumer; only the data driver is synthetic.
use super::cl_integrated::{issue, prepared, write_source};
use super::*;
use crate::compiler::cl_dynamic as cl;

thread_local! {
    static OBSERVED: std::cell::RefCell<Vec<(String, i64)>> = const { std::cell::RefCell::new(Vec::new()) };
}
fn observed() -> Vec<(String, i64)> {
    OBSERVED.with(|v| std::mem::take(&mut *v.borrow_mut()))
}

const MODES: [&str; 33] = [
    "alias",
    "literal",
    "foreign",
    "width",
    "decimal",
    "character",
    "missing",
    "unknown",
    "twice",
    "calls",
    "work",
    "depth",
    "short",
    "shortliteral",
    "zero",
    "three",
    "invocation_alias",
    "invocation_literal",
    "invocation_foreign",
    "invocation_width",
    "invocation_decimal",
    "invocation_character",
    "invocation_missing",
    "invocation_unknown",
    "invocation_twice",
    "invocation_calls",
    "invocation_work",
    "invocation_depth",
    "invocation_short",
    "invocation_shortliteral",
    "invocation_zero",
    "invocation_three",
    "invocation_syntax",
];
fn mode_number(mode: &str) -> String {
    MODES.iter().position(|v| *v == mode).unwrap().to_string()
}

const SOURCE: &str = "PGM PARM(&A &B)\nDCL VAR(&A) TYPE(*INT)\nDCL VAR(&B) TYPE(*INT)\nCHGVAR VAR(&A) VALUE(1)\nCHGVAR VAR(&B) VALUE(&A + 1)\nSNDPGMMSG MSG('parameters')\nENDPGM";

fn publish(source: &str) -> (Fixture, Job, Arc<RwLock<()>>) {
    let (mut f, mut job, lock) = prepared(None);
    write_source(&mut job, &mut f, &lock, source);
    let r = issue(
        &mut job,
        &mut f,
        &lock,
        "CRTCLPGM",
        "PGM(APP/CLJOB) SRCFILE(APP/CLSOURCE) SRCMBR(MAIN) L400CTX(*JOBPARM) REPLACE(*YES)",
    );
    assert!(r.succeeded(), "{}", r.message);
    (f, job, lock)
}
fn entry(
    _: &mut ed::State,
    args: &mut Arguments<'_>,
    context: &mut Context<'_, '_, mixed::State>,
) -> Result<Option<String>, String> {
    let raw_mode = MODES[args
        .get(0)?
        .parse::<usize>()
        .map_err(|_| "Fixture numeric mode required")?];
    let invocation = raw_mode.starts_with("invocation_");
    let mode = raw_mode.strip_prefix("invocation_").unwrap_or(raw_mode);
    let mut frame = if mode == "foreign" {
        cl::CallerFrame::new(cl::Scope::new())
    } else {
        context.cl_frame().map_err(|e| e.to_string())?
    };
    let width = if matches!(mode, "short" | "shortliteral") {
        cl::Width::Int2
    } else {
        cl::Width::Int4
    };
    let initial = match mode {
        "zero" => 0,
        "three" => 3,
        _ => 7,
    };
    frame.define("&X", width, initial).unwrap();
    let raw = match mode {
        "literal" => "(3 (*INT 4)) (4 (*INT 4))",
        "shortliteral" => "(3 (*INT 2)) (4 (*INT 2))",
        "width" => "&X (3 (*INT 2))",
        "decimal" => "&X 3",
        "character" => "&X '3'",
        "missing" => "&X",
        "unknown" => "&X &Y",
        _ => "&X &X",
    };
    for _ in 0..if mode == "twice" { 2 } else { 1 } {
        let result = if invocation {
            let text = if mode == "syntax" {
                "PGM(APP/CLJOB) PGM(APP/CLJOB) PARM(&X &X)".into()
            } else {
                format!("PGM(APP/CLJOB) PARM({raw}) DSPMODE(*NONE)")
            };
            context.call_cl_invocation(&text, &mut frame)
        } else {
            context.call_cl_with("APP/CLJOB", &mut frame, &cl::arguments(raw).unwrap())
        };
        OBSERVED.with(|v| {
            v.borrow_mut()
                .push((format!("{result:?}"), frame.value("&X").unwrap()))
        });
        if result.is_err() {
            // Deliberate catch: the real shared rejection must still block acceptance/copyout.
            args.set(1, "99.00".into())?;
            return Ok(Some("99".into()));
        }
    }
    let value = frame.value("&X").unwrap();
    args.set(1, format!("{value}.00"))?;
    Ok(Some(value.to_string()))
}

#[test]
fn authenticated_parameters_alias_the_real_caller_and_literal_temporaries_do_not_copy_out() {
    for (mode, expected) in [
        ("alias", 2),
        ("literal", 7),
        ("short", 2),
        ("shortliteral", 7),
    ] {
        observed();
        let source = if matches!(mode, "short" | "shortliteral") {
            SOURCE.replace("TYPE(*INT)", "TYPE(*INT) LEN(2)")
        } else {
            SOURCE.into()
        };
        let (mut f, mut job, lock) = publish(&source);
        let p = super::cl_resource::own_entry(&mut f, &lock, entry);
        attach(&mut f, 0);
        let result = job
            .invoke(f.session_mut(0), &p, &[mode_number(mode)], lock)
            .unwrap();
        let reply: Reply = serde_json::from_str(&result).unwrap();
        assert_eq!(reply.result, Some(expected.to_string()));
        let records = observed();
        assert_eq!(records.len(), 1);
        assert!(records[0].0.starts_with("Ok("));
        assert_eq!(records[0].1, expected);
        assert!(f.session(0).database.is_some());
    }
}

#[test]
fn typed_invocation_uses_real_int2_int4_caller_aliases_and_private_literal_cells() {
    for (mode, expected) in [
        ("invocation_alias", 2),
        ("invocation_literal", 7),
        ("invocation_short", 2),
        ("invocation_shortliteral", 7),
    ] {
        observed();
        let source = if mode.contains("short") {
            SOURCE.replace("TYPE(*INT)", "TYPE(*INT) LEN(2)")
        } else {
            SOURCE.into()
        };
        let (mut f, mut job, lock) = publish(&source);
        let p = super::cl_resource::own_entry(&mut f, &lock, entry);
        attach(&mut f, 0);
        let caller = f.session(0).job_id.clone();
        let database = &**f.session(0).database.as_ref().unwrap() as *const dyn data::JobSession;
        let result = job
            .invoke(f.session_mut(0), &p, &[mode_number(mode)], lock)
            .unwrap();
        let reply: Reply = serde_json::from_str(&result).unwrap();
        assert_eq!(reply.result, Some(expected.to_string()));
        let records = observed();
        assert_eq!(records.len(), 1);
        assert!(records[0].0.starts_with("Ok("));
        assert_eq!(records[0].1, expected);
        assert_eq!(f.session(0).job_id, caller);
        let restored = &**f.session(0).database.as_ref().unwrap() as *const dyn data::JobSession;
        assert!(std::ptr::addr_eq(database, restored));
    }
}

#[test]
fn typed_invocation_rejection_cannot_be_caught_to_accept_output_or_invent_a_frame() {
    for (mode, fault) in [
        ("invocation_syntax", "DuplicateName"),
        ("invocation_foreign", "ForeignScope"),
        ("invocation_width", "TypeMismatch"),
        ("invocation_decimal", "TypeMismatch"),
        ("invocation_character", "TypeMismatch"),
        ("invocation_missing", "ArgumentCount"),
        ("invocation_unknown", "UnknownVariable"),
    ] {
        observed();
        let (mut f, mut job, lock) = publish(SOURCE);
        let p = super::cl_resource::own_entry(&mut f, &lock, entry);
        let (log, _, _, _) = attach(&mut f, 0);
        assert!(
            job.invoke(f.session_mut(0), &p, &[mode_number(mode)], lock)
                .is_err(),
            "{mode}"
        );
        let records = observed();
        assert_eq!(records.len(), 1);
        assert!(records[0].0.contains(fault), "{records:?}");
        assert_eq!(records[0].1, 7);
        assert!(
            !log.lock()
                .unwrap()
                .iter()
                .any(|s| s.starts_with("command:"))
        );
    }
}

#[test]
fn typed_invocation_borrows_the_same_work_calls_and_depth_without_a_second_pool() {
    for mode in [
        "invocation_calls",
        "invocation_work",
        "invocation_depth",
        "invocation_twice",
    ] {
        observed();
        let (mut f, mut job, lock) = publish(SOURCE);
        let mut p = super::cl_resource::own_entry(&mut f, &lock, entry);
        match mode {
            "invocation_calls" => p.calls = 1,
            "invocation_work" => p.work = 16,
            "invocation_depth" => p.depth = 1,
            _ => p.calls = 2,
        }
        attach(&mut f, 0);
        assert!(
            job.invoke(f.session_mut(0), &p, &[mode_number(mode)], lock)
                .is_err(),
            "{mode}"
        );
        let records = observed();
        assert!(!records.is_empty());
        assert!(records.last().unwrap().0.starts_with("Err("), "{records:?}");
        if mode == "invocation_twice" {
            assert_eq!(records.len(), 2);
            assert!(records[0].0.starts_with("Ok("));
            assert_eq!(records[0].1, 2);
            assert_eq!(records[1].1, 2);
        }
        assert!(f.session(0).database.is_some());
    }
}

#[test]
fn typed_invocation_cannot_skip_live_program_or_command_authority() {
    for spec in ["APP/CLJOB", "QSYS/CALL", "QSYS/SNDPGMMSG"] {
        observed();
        let (mut f, mut job, lock) = publish(SOURCE);
        let p = super::cl_resource::own_entry(&mut f, &lock, entry);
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
            job.invoke(
                f.session_mut(0),
                &p,
                &[mode_number("invocation_alias")],
                lock
            )
            .is_err()
        );
        let records = observed();
        assert_eq!(records.len(), 1);
        assert!(records[0].0.starts_with("Err("));
        assert_eq!(records[0].1, if spec == "QSYS/SNDPGMMSG" { 2 } else { 7 });
        assert!(
            !log.lock()
                .unwrap()
                .iter()
                .any(|s| s.starts_with("command:"))
        );
    }
}

#[test]
fn authenticated_parameter_values_drive_control_flow_from_the_actual_caller_frame() {
    let source = "PGM PARM(&A &B)\nDCL VAR(&A) TYPE(*INT)\nDCL VAR(&B) TYPE(*INT)\nDOWHILE COND(&A GT 0)\nCHGVAR VAR(&A) VALUE(&A - 1)\nSNDPGMMSG MSG('iteration')\nENDDO\nENDPGM";
    for (mode, iterations) in [("zero", 0), ("three", 3)] {
        observed();
        let (mut f, mut job, lock) = publish(source);
        let p = super::cl_resource::own_entry(&mut f, &lock, entry);
        attach(&mut f, 0);
        job.invoke(f.session_mut(0), &p, &[mode_number(mode)], lock)
            .unwrap();
        let records = observed();
        assert_eq!(records.len(), 1);
        assert!(records[0].0.starts_with("Ok("));
        assert_eq!(records[0].0.matches("iteration").count(), iterations);
        assert_eq!(records[0].1, 0);
    }
}

#[test]
fn authenticated_parameter_binding_failures_reject_acceptance_without_mutating_the_caller() {
    for (mode, fault) in [
        ("foreign", "ForeignScope"),
        ("width", "TypeMismatch"),
        ("decimal", "TypeMismatch"),
        ("character", "TypeMismatch"),
        ("missing", "ArgumentCount"),
        ("unknown", "UnknownVariable"),
    ] {
        observed();
        let (mut f, mut job, lock) = publish(SOURCE);
        let p = super::cl_resource::own_entry(&mut f, &lock, entry);
        let (log, _, _, _) = attach(&mut f, 0);
        assert!(
            job.invoke(f.session_mut(0), &p, &[mode_number(mode)], lock)
                .is_err()
        );
        let records = observed();
        assert_eq!(records.len(), 1, "{mode}");
        assert!(records[0].0.contains(fault), "{records:?}");
        assert_eq!(records[0].1, 7);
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
fn authenticated_parameter_calls_share_the_actual_call_depth_and_work_limits() {
    for limit in ["calls", "work", "depth", "twice"] {
        observed();
        let (mut f, mut job, lock) = publish(SOURCE);
        let mut p = super::cl_resource::own_entry(&mut f, &lock, entry);
        match limit {
            "calls" => p.calls = 1,
            "work" => p.work = 16,
            "depth" => p.depth = 1,
            _ => p.calls = 2,
        }
        attach(&mut f, 0);
        assert!(
            job.invoke(f.session_mut(0), &p, &[mode_number(limit)], lock)
                .is_err(),
            "{limit}"
        );
        let records = observed();
        assert!(!records.is_empty(), "{limit}");
        assert!(records.last().unwrap().0.starts_with("Err("), "{records:?}");
        if limit == "twice" {
            assert_eq!(records.len(), 2);
            assert!(records[0].0.starts_with("Ok("));
            assert_eq!(records[0].1, 2);
            assert_eq!(records[1].1, 2);
        }
        assert!(f.session(0).database.is_some());
    }
}

#[test]
fn authenticated_parameters_keep_the_same_database_cursor_and_transaction() {
    observed();
    let source = SOURCE.replace(
        "SNDPGMMSG",
        "RUNSQL SQL('UPDATE synthetic SET amount=amount+0.01')\nSNDPGMMSG",
    );
    let (mut f, mut job, lock) = publish(&source);
    let p = super::cl_resource::own_entry(&mut f, &lock, entry);
    let (log, trace, _, _) = attach(&mut f, 0);
    let caller = f.session(0).job_id.clone();
    let database = &**f.session(0).database.as_ref().unwrap() as *const dyn data::JobSession;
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
    job.invoke(f.session_mut(0), &p, &[mode_number("alias")], lock.clone())
        .unwrap();
    assert_eq!(observed()[0].1, 2);
    assert_eq!(f.session(0).job_id, caller);
    let restored = &**f.session(0).database.as_ref().unwrap() as *const dyn data::JobSession;
    assert!(std::ptr::addr_eq(database, restored));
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
fn parameter_authority_denials_preserve_only_prior_authorized_writes() {
    for (spec, expected) in [
        ("APP/CLJOB", 7),
        ("QSYS/CALL", 7),
        ("QSYS/STRSQL", 2),
        ("QSYS/SNDPGMMSG", 2),
    ] {
        observed();
        let source = SOURCE.replace(
            "SNDPGMMSG",
            "RUNSQL SQL('UPDATE synthetic SET amount=amount+0.01')\nSNDPGMMSG",
        );
        let (mut f, mut job, lock) = publish(&source);
        let p = super::cl_resource::own_entry(&mut f, &lock, entry);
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
            job.invoke(f.session_mut(0), &p, &[mode_number("alias")], lock)
                .is_err()
        );
        let records = observed();
        assert_eq!(records.len(), 1);
        assert!(records[0].0.starts_with("Err("));
        assert_eq!(records[0].1, expected, "{spec}");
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
fn parameter_selected_identity_or_authority_changes_stop_later_alias_writes_without_replay() {
    for revoke in [false, true] {
        observed();
        let source = "PGM PARM(&A &B)\nDCL VAR(&A) TYPE(*INT)\nDCL VAR(&B) TYPE(*INT)\nCHGVAR VAR(&A) VALUE(1)\nRUNSQL SQL('UPDATE synthetic SET amount=amount+0.01')\nCHGVAR VAR(&B) VALUE(2)\nENDPGM";
        let (mut f, mut job, lock) = publish(source);
        let p = super::cl_resource::own_entry(&mut f, &lock, entry);
        let path = f.root.path().join("APP/CLJOB");
        let profile = f.session(0).context.identity.profile.clone();
        if revoke {
            let (uid, _) = crate::identity::named_account("DAEMON").unwrap().unwrap();
            xattr::set(&path, object::L400_OWNER_ATTR, b"DAEMON").unwrap();
            xattr::set(
                &path,
                object::L400_OWNER_UID_ATTR,
                uid.to_string().as_bytes(),
            )
            .unwrap();
            f.rights("APP/CLJOB", L400Authority::All);
        }
        let records = Records::default();
        let log = records.log.clone();
        f.session_mut(0).database = Some(Box::new(DataPort {
            port: Port::new(&f.owner(0)),
            records,
            lose: Default::default(),
            corrupt: Default::default(),
            live: Default::default(),
            hook: Some(Box::new(move || {
                if revoke {
                    crate::auth::set_object_authorities(
                        &path,
                        &[
                            (profile.clone(), L400Authority::Exclude),
                            ("*PUBLIC".into(), L400Authority::Exclude),
                        ]
                        .into(),
                    )
                    .unwrap();
                } else {
                    xattr::set(
                        &path,
                        object::L400_ID_ATTR,
                        b"replaced-after-parameter-effect",
                    )
                    .unwrap();
                }
            })),
        }));
        assert!(
            job.invoke(f.session_mut(0), &p, &[mode_number("alias")], lock)
                .is_err()
        );
        let records = observed();
        assert_eq!(records.len(), 1);
        assert!(records[0].0.starts_with("Err("));
        assert_eq!(records[0].1, 1);
        assert_eq!(
            log.lock()
                .unwrap()
                .iter()
                .filter(|s| s.starts_with("command:"))
                .count(),
            1
        );
        assert!(f.session(0).database.is_some());
    }
}

#[test]
fn parameter_overflow_preserves_the_prior_alias_write_and_rejects_caught_output() {
    observed();
    let source = SOURCE
        .replace("TYPE(*INT)", "TYPE(*INT) LEN(2)")
        .replace("VALUE(&A + 1)", "VALUE(&A + 32767)");
    let (mut f, mut job, lock) = publish(&source);
    let p = super::cl_resource::own_entry(&mut f, &lock, entry);
    attach(&mut f, 0);
    assert!(
        job.invoke(f.session_mut(0), &p, &[mode_number("short")], lock)
            .is_err()
    );
    let records = observed();
    assert_eq!(records.len(), 1);
    assert!(records[0].0.contains("Overflow"));
    assert_eq!(records[0].1, 1);
}

#[test]
fn parameter_publication_failures_preserve_the_existing_format_identity_and_authority() {
    let (mut f, mut job, lock) = publish(SOURCE);
    let path = f.root.path().join("APP/CLJOB");
    let bytes = fs::read(&path).unwrap();
    let id = xattr::get(&path, object::L400_ID_ATTR).unwrap();
    let grants = xattr::get(&path, crate::auth::L400_AUTH_ATTR).unwrap();
    let manifest = xattr::get(&path, crate::auth::L400_AUTH_MANIFEST_ATTR).unwrap();
    for source in [
        "PGM\nENDPGM",
        "PGM PARM(&N)\nDCL VAR(&N) TYPE(*CHAR) LEN(4)\nENDPGM",
        "PGM PARM(&N)\nDCL VAR(&N) TYPE(*INT) LEN(8)\nENDPGM",
    ] {
        write_source(&mut job, &mut f, &lock, source);
        assert!(
            !issue(
                &mut job,
                &mut f,
                &lock,
                "CRTCLPGM",
                "PGM(APP/CLJOB) SRCFILE(APP/CLSOURCE) SRCMBR(MAIN) L400CTX(*JOBPARM) REPLACE(*YES)"
            )
            .succeeded()
        );
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert_eq!(xattr::get(&path, object::L400_ID_ATTR).unwrap(), id);
        assert_eq!(
            xattr::get(&path, crate::auth::L400_AUTH_ATTR).unwrap(),
            grants
        );
        assert_eq!(
            xattr::get(&path, crate::auth::L400_AUTH_MANIFEST_ATTR).unwrap(),
            manifest
        );
        assert_eq!(
            xattr::get(&path, object::L400_OBJATTR_ATTR)
                .unwrap()
                .unwrap(),
            b"CLJOB2"
        );
        crate::storage::verify_toolchain_manifest(&path).unwrap();
    }
}

#[test]
fn parameter_format_publication_is_explicit_and_wire_call_remains_closed() {
    let (mut f, mut job, lock) = prepared(None);
    write_source(&mut job, &mut f, &lock, SOURCE);
    let result = issue(
        &mut job,
        &mut f,
        &lock,
        "CRTCLPGM",
        "PGM(APP/CLJOB) SRCFILE(APP/CLSOURCE) SRCMBR(MAIN) L400CTX(*JOBPARM) REPLACE(*YES)",
    );
    assert!(result.succeeded(), "{}", result.message);
    let path = f.root.path().join("APP/CLJOB");
    let bytes = fs::read(&path).unwrap();
    let id = xattr::get(&path, object::L400_ID_ATTR).unwrap();
    assert_eq!(
        xattr::get(&path, object::L400_OBJATTR_ATTR)
            .unwrap()
            .unwrap(),
        b"CLJOB2"
    );
    assert!(bytes.starts_with(b"L400CLJOB2\n"));
    let view = issue(&mut job, &mut f, &lock, "DSPPGM", "PGM(APP/CLJOB)");
    assert!(view.succeeded(), "{}", view.message);
    assert!(
        view.tables[0].rows[0][2]
            .as_ref()
            .unwrap()
            .contains("CLJOB2")
    );
    for raw in [
        "PGM(APP/CLJOB)",
        "PGM(APP/CLJOB) PARM(&X &X)",
        "PGM(APP/CLJOB) PARM((3 (*INT 4)) (4 (*INT 4)))",
    ] {
        assert!(!issue(&mut job, &mut f, &lock, "CALL", raw).succeeded());
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert_eq!(xattr::get(&path, object::L400_ID_ATTR).unwrap(), id);
    }
}
