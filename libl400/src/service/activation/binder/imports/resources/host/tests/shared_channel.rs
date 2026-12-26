//! Actual retained entry and SQL wire route with finite synthetic physical port.
//! No installed request executor, Worker/CALL, journal, recovery, sockets or engine.
use super::super::super::DisplayContract;
use super::super::admission::Candidate;
use super::*;
use crate::service::{
    Request,
    own_services::{self, Job, Program, ReviewedServices},
};
pub(super) fn own(f: &mut Fixture) -> (Program, Arc<RwLock<()>>) {
    let candidate = Candidate::rust("APP/LINKED".into(), "linked-id".into(), || {
        Ok(reg("LINKED", vec![], 1, false))
    })
    .unwrap();
    let program = Program::from_service(
        "APP/LINKED".into(),
        "linked-id".into(),
        candidate.artifact(),
        "RUN",
    )
    .unwrap();
    install(f, "LINKED", "linked-id", candidate.artifact());
    let p = ReviewedServices::new(vec![candidate])
        .unwrap()
        .bind(f.root.path(), &f.session(0).lifetime)
        .unwrap();
    let lock = Arc::new(RwLock::new(()));
    f.rights("APP/LINKED", L400Authority::All);
    p.admit(f.session(0), "APP/LINKED", &lock).unwrap();
    f.session_mut(0).own_services = Some(p);
    (program, lock)
}
pub(super) fn dispatch(
    job: &mut Job,
    session: &mut crate::service::Session,
    lock: &RwLock<()>,
    scope: u64,
    op: wire::Op,
) -> wire::Envelope {
    let r = wire::Request {
        version: wire::VERSION,
        scope,
        operation: op,
    };
    let response = own_services::sql_route(
        job,
        session,
        &Request {
            version: crate::service::PROTOCOL_VERSION,
            command: "RUNSQL".into(),
            arguments: vec![format!(
                "BIND({})",
                crate::cl::quote_value(&wire::encode(&r).unwrap())
            )],
            structured: true,
        },
        lock,
        None,
    )
    .expect("shared route")
    .unwrap();
    assert!(response.succeeded(), "{}", response.message);
    wire::decode(&response.message).unwrap()
}
pub(super) fn query() -> wire::Query {
    wire::Query {
        sql: "select n from synthetic where label=$1".into(),
        parameters: vec![None],
        rows: true,
        columns: 1,
        bounds: wire::Bounds {
            columns: 1,
            cell_bytes: 4096,
            result_bytes: 131072,
        },
    }
}
pub(super) fn call(
    job: &mut Job,
    f: &mut Fixture,
    p: &Program,
    lock: &Arc<RwLock<()>>,
    mode: &str,
) -> Reply {
    serde_json::from_str(
        &job.invoke(f.session_mut(0), p, &[mode.into()], lock.clone())
            .unwrap(),
    )
    .unwrap()
}
#[test]
fn caller_wire_cursor_and_native_cursor_retain_one_facade_and_explicit_callee_commit() {
    let mut f = Fixture::new();
    let (p, lock) = own(&mut f);
    let o = f.owner(0);
    let trace = attach_port(f.session_mut(0), &o);
    let mut job = Job::for_channel();
    let e = dispatch(&mut job, f.session_mut(0), &lock, 0, wire::Op::Status);
    let scope = e.scope;
    assert_eq!(e.transaction, wire::Tx::Idle);
    dispatch(
        &mut job,
        f.session_mut(0),
        &lock,
        scope,
        wire::Op::Transaction(wire::Control::Begin),
    )
    .result
    .unwrap();
    let alias = "l400_sql_cursor_90".to_owned();
    dispatch(
        &mut job,
        f.session_mut(0),
        &lock,
        scope,
        wire::Op::Open {
            cursor: alias.clone(),
            query: query(),
        },
    )
    .result
    .unwrap();
    call(&mut job, &mut f, &p, &lock, "5");
    let e = dispatch(
        &mut job,
        f.session_mut(0),
        &lock,
        scope,
        wire::Op::Fetch {
            cursor: alias.clone(),
            columns: 1,
            bounds: query().bounds,
        },
    );
    assert!(
        matches!(e.result.unwrap(),wire::Reply::Rows{rows,..}if rows==[vec![Some("41".into())]])
    );
    assert_eq!(
        call(&mut job, &mut f, &p, &lock, "6").values,
        [(1, "41.00".into())]
    );
    call(&mut job, &mut f, &p, &lock, "1");
    let n = trace.lock().unwrap().len();
    assert!(
        dispatch(
            &mut job,
            f.session_mut(0),
            &lock,
            scope,
            wire::Op::Fetch {
                cursor: alias,
                columns: 1,
                bounds: query().bounds
            }
        )
        .result
        .is_err()
    );
    assert_eq!(trace.lock().unwrap().len(), n);
    let t = trace.lock().unwrap();
    assert_eq!(
        t.iter()
            .filter(|(r, _)| matches!(r.operation, wire::Op::Status))
            .count(),
        1
    );
    let names: Vec<_> = t
        .iter()
        .filter_map(|(r, _)| {
            if let wire::Op::Open { cursor, .. } = &r.operation {
                Some(cursor.clone())
            } else {
                None
            }
        })
        .collect();
    assert_eq!(names, ["l400_sql_cursor_1", "l400_sql_cursor_2"]);
    assert!(t.iter().skip(1).all(|(r, _)| r.scope == scope));
    drop(t);
    assert!(job.finish().unwrap().teardown.succeeded());
    assert_eq!(trace.lock().unwrap().len(), n);
}
#[test]
fn shared_unknown_is_sticky_and_does_not_map_code_or_send_another_status() {
    let mut f = Fixture::new();
    let (p, lock) = own(&mut f);
    let o = f.owner(0);
    let port = Port::new(&o);
    let trace = port.exchanges.clone();
    let unknown = port.backend.unknown.clone();
    f.session_mut(0).database = Some(Box::new(port));
    let mut job = Job::for_channel();
    let scope = dispatch(&mut job, f.session_mut(0), &lock, 0, wire::Op::Status).scope;
    unknown.store(true, Ordering::Relaxed);
    let e = dispatch(
        &mut job,
        f.session_mut(0),
        &lock,
        scope,
        wire::Op::Execute(query()),
    );
    assert!(!e.usable);
    assert_eq!(e.result.unwrap_err().effect, "Unknown");
    let n = trace.lock().unwrap().len();
    let e = dispatch(&mut job, f.session_mut(0), &lock, 0, wire::Op::Status);
    assert!(!e.usable);
    assert_eq!(e.result.unwrap_err().effect, "NotSent");
    assert!(
        job.invoke(f.session_mut(0), &p, &["0".into()], lock)
            .is_err()
    );
    assert!(f.session(0).resource_job.is_none());
    assert_eq!(trace.lock().unwrap().len(), n);
}
#[test]
fn foreign_scope_job_library_and_untyped_routes_do_not_gain_another_sql_path() {
    let mut f = Fixture::new();
    let (p, lock) = own(&mut f);
    let o = f.owner(0);
    let trace = attach_port(f.session_mut(0), &o);
    let mut job = Job::for_channel();
    let scope = dispatch(&mut job, f.session_mut(0), &lock, 0, wire::Op::Status).scope;
    let n = trace.lock().unwrap().len();
    let e = dispatch(
        &mut job,
        f.session_mut(0),
        &lock,
        scope + 1,
        wire::Op::Execute(query()),
    );
    assert_eq!(e.result.unwrap_err().effect, "NotSent");
    let request = Request {
        version: 1,
        command: "RUNSQL".into(),
        arguments: vec!["SQL('select 1')".into()],
        structured: true,
    };
    assert!(
        !own_services::sql_route(&mut job, f.session_mut(0), &request, &lock, None)
            .unwrap()
            .unwrap()
            .succeeded()
    ); // This provider has no shared-command adapter: fail closed, no fallback.
    f.session_mut(0).context.current_library = "QSYS".into();
    assert!(
        job.invoke(f.session_mut(0), &p, &["0".into()], lock.clone())
            .is_err()
    );
    let e = dispatch(
        &mut job,
        f.session_mut(0),
        &lock,
        scope,
        wire::Op::Execute(query()),
    );
    assert!(!e.usable);
    assert_eq!(trace.lock().unwrap().len(), n);
    f.session_mut(0).context.current_library = "APP".into();
    assert!(
        job.invoke(f.session_mut(1), &p, &["0".into()], lock)
            .is_err()
    );
    assert_eq!(trace.lock().unwrap().len(), n);
}

#[test]
fn application_sql_display_cf_ca_cancel_and_late_revocation_use_real_loans() {
    use crate::{
        display_exchange::CatalogSession,
        display_transport::{Close, channel::tests::with_loan},
    };
    use l400_dspf::Event;
    use l400_format_bindings::response::exchange::Input;
    use l400_format_file::{CompiledFile, FileName, Kind};
    struct Source {
        model: CompiledFile,
        info: crate::service::SessionInfo,
        revocation: Option<(std::path::PathBuf, String)>,
        reads: usize,
    }
    impl CatalogSession for Source {
        fn display_snapshot(&mut self, _: &str) -> std::io::Result<crate::service::Response> {
            self.reads += 1;
            if self.reads == 4
                && let Some((p, profile)) = &self.revocation
            {
                crate::auth::set_object_authorities(
                    p,
                    &[
                        (profile.clone(), L400Authority::Exclude),
                        ("*PUBLIC".into(), L400Authority::Exclude),
                    ]
                    .into(),
                )
                .map_err(std::io::Error::other)?;
            }
            let b = self.model.manifest();
            Ok(crate::service::Response {
                version: 1,
                code: "CPF0000".into(),
                message: "snapshot".into(),
                session: Some(self.info.clone()),
                tables: vec![crate::service::ResultTable {
                    columns: ["DSPF", "OBJID", "SHA256", "MANIFEST"]
                        .map(String::from)
                        .to_vec(),
                    rows: vec![vec![
                        Some("APP/DISPLAY".into()),
                        Some("own-display".into()),
                        Some(crate::spool::digest(&b)),
                        Some(String::from_utf8(b.to_vec()).unwrap()),
                    ]],
                }],
            })
        }
    }
    for (event, close, expected, revoked) in [
        (
            Input::Event(Event::Function(17)),
            Close::Accepted,
            "12.34",
            false,
        ),
        (
            Input::Event(Event::Function(12)),
            Close::Accepted,
            "37.00",
            false,
        ),
        (Input::Cancel, Close::Cancelled, "37.00", false),
        (Input::EndOfInput, Close::EndOfInput, "37.00", false),
        (Input::Event(Event::Function(17)), Close::Accepted, "", true),
    ] {
        let mut f = Fixture::new();
        let model = CompiledFile::compile(
            FileName::new("APP", "DISPLAY").unwrap(),
            Kind::Display,
            include_str!(
                "../../../../../../../../../format_bindings/tests/response_native/display.dds"
            ),
        )
        .unwrap();
        let req = Requirements {
            cl: false,
            sql: true,
            display: Some(DisplayContract {
                alias: "SCREEN".into(),
                reference: "APP/DISPLAY".into(),
                object_id: "own-display".into(),
                manifest_sha256: crate::spool::digest(&model.manifest()),
            }),
        };
        let candidate = Candidate::rust("APP/LINKED".into(), "linked-id".into(), move || {
            mixed::rust_registry(
                descriptor("LINKED".into(), "own-linked-Rust".into(), vec![export()]),
                profile(vec![]),
                req.clone(),
                b"own finite SQL and display".to_vec(),
                ed::leaf::<mixed::State>,
                || Ok(ed::state()),
            )
        })
        .unwrap();
        let p = Program::from_service(
            "APP/LINKED".into(),
            "linked-id".into(),
            candidate.artifact(),
            "RUN",
        )
        .unwrap();
        install(&f, "LINKED", "linked-id", candidate.artifact());
        let provider = ReviewedServices::new(vec![candidate])
            .unwrap()
            .bind(f.root.path(), &f.session(0).lifetime)
            .unwrap();
        let lock = Arc::new(RwLock::new(()));
        f.rights("APP/LINKED", L400Authority::All);
        provider.admit(f.session(0), "APP/LINKED", &lock).unwrap();
        f.session_mut(0).own_services = Some(provider);
        let o = f.owner(0);
        let trace = attach_port(f.session_mut(0), &o);
        let info = f.session(0).info();
        let mut source = Source {
            model,
            info: info.clone(),
            revocation: revoked.then(|| (f.root.path().join("APP/LINKED"), info.profile.clone())),
            reads: 0,
        };
        let mut job = Job::for_channel();
        let (result, closes) = with_loan(
            &mut source,
            info,
            [Input::Event(Event::Replace("12.34".into())), event],
            |display| {
                job.invoke_with_display(
                    f.session_mut(0),
                    &p,
                    &["9".into()],
                    lock.clone(),
                    Some(display),
                )
            },
        );
        assert_eq!(closes, [close]);
        if revoked {
            assert!(result.is_err());
        } else {
            let r: Reply = serde_json::from_str(&result.unwrap()).unwrap();
            assert_eq!(r.values, [(1, expected.into())]);
        }
        let t = trace.lock().unwrap();
        assert_eq!(t.len(), 2);
        assert!(matches!(t[0].0.operation, wire::Op::Status));
        assert!(matches!(t[1].0.operation, wire::Op::Execute(_)));
        drop(t);
        assert!(job.finish().unwrap().teardown.succeeded());
        assert_eq!(trace.lock().unwrap().len(), 2);
    }
}

#[test]
fn ordinary_transaction_commands_and_structured_wire_share_explicit_control_only() {
    let mut f = Fixture::new();
    let (_program, lock) = own(&mut f);
    let owner = f.owner(0);
    let trace = attach_port(f.session_mut(0), &owner);
    let mut job = Job::for_channel();
    for (command, arguments, ok) in [
        ("STRCMTCTL", vec![], true),
        ("STRCMTCTL", vec![], false), // No implicit nested BEGIN.
        ("RUNSQL", vec!["SQL('BEGIN')".into()], false),
        ("RUNSQL", vec!["SQL('COMMIT')".into()], true),
        ("COMMIT", vec![], false), // No active transaction, not sent.
        ("STRCMTCTL", vec![], true),
        ("ROLLBACK", vec![], true),
    ] {
        let request = Request {
            version: 1,
            command: command.into(),
            arguments,
            structured: false,
        };
        let response = own_services::sql_route(&mut job, f.session_mut(0), &request, &lock, None)
            .unwrap()
            .unwrap();
        assert_eq!(response.succeeded(), ok);
    }
    let trace = trace.lock().unwrap();
    assert_eq!(trace.len(), 5); // One STATUS plus exactly four requested controls.
    assert_eq!(
        trace
            .iter()
            .filter(|(r, _)| matches!(r.operation, wire::Op::Status))
            .count(),
        1
    );
    assert!(
        trace
            .iter()
            .skip(1)
            .all(|(r, _)| matches!(r.operation, wire::Op::Transaction(_)))
    );
}
