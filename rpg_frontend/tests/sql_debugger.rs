//! Real interpreter/control/host binding, with an explicit synthetic dispatcher;
//! no database engine, connection, installed context or recovery operation.
use l400_rpg_frontend::{
    Diagnostic, ExecutionLimits,
    debug::{Breakpoint, Command, Options, SiteKind, SqlStatus},
    sql::{BodyError, HostFrame, InstructionKind, SqlInstruction, SqlProgram},
};
use std::{
    cell::RefCell,
    collections::{BTreeMap, VecDeque},
};
const SOURCE: &str = include_str!("../examples/debug_sql.rpgle");
fn dispatch<'a>(
    events: &'a RefCell<Vec<String>>,
    rows: &'a RefCell<VecDeque<Option<&'static str>>>,
) -> impl FnMut(&SqlInstruction, &mut HostFrame) -> Result<(), Diagnostic> + 'a {
    |i, f| {
        events.borrow_mut().push(format!("{:?}", i.kind()));
        match i.kind() {
            InstructionKind::DeclareCursor { .. } => (),
            InstructionKind::FetchCursor { output, .. } => {
                let state = match rows.borrow_mut().pop_front() {
                    Some(row) => {
                        let target = &output.targets()[0];
                        f.set(
                            target.indicator.as_ref().unwrap(),
                            if row.is_some() { "0" } else { "-1" },
                        )?;
                        if let Some(value) = row {
                            f.set(&target.name, value)?;
                        }
                        "00000"
                    }
                    None => "02000",
                };
                f.set("State", state)?;
            }
            _ => {
                f.set("State", "00000")?;
            }
        }
        Ok(())
    }
}
#[test]
fn stepped_cursor_body_and_procedure_hosts_match_ordinary_dispatch_exactly_once() {
    let p = SqlProgram::precompile(SOURCE).unwrap();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let events = RefCell::new(vec![]);
    let rows = RefCell::new(VecDeque::from([Some("2"), None, Some("5")]));
    let mut stops = vec![];
    let r = p
        .debug_with(&mut f, &Options::default(), dispatch(&events, &rows), |s| {
            if s.site.kind == SiteKind::Sql && s.site.procedure.is_some() {
                assert!(s.variables["LOCALN"].local);
                assert!(!s.globals.contains_key("LOCALN"));
                assert_eq!(s.stack.len(), 2);
            }
            stops.push(s.clone());
            Command::StepInto
        })
        .unwrap();
    assert!(matches!(r.status, SqlStatus::Completed));
    assert_eq!(f.text("Total").unwrap(), "7.00");
    assert_eq!(
        stops
            .iter()
            .filter(|s| s.site.kind == SiteKind::Sql)
            .count(),
        9
    );
    let after = stops
        .iter()
        .find(|s| s.variables.get("ISNULL").is_some_and(|n| n.text == "-1"))
        .unwrap();
    assert_eq!(after.variables["LOCALN"].text, "7");
    let ordinary_events = RefCell::new(vec![]);
    let ordinary_rows = RefCell::new(VecDeque::from([Some("2"), None, Some("5")]));
    let mut expected = p.host_frame(&BTreeMap::new()).unwrap();
    p.execute_with(&mut expected, dispatch(&ordinary_events, &ordinary_rows))
        .unwrap();
    assert_eq!(*events.borrow(), *ordinary_events.borrow());
    assert_eq!(
        r.globals.text("Total").unwrap(),
        expected.text("Total").unwrap()
    );
    assert_eq!(r.global_variables().unwrap()["STATE"].text, "00000");
}
#[test]
fn stop_before_commit_does_not_dispatch_commit_or_rollback() {
    let p = SqlProgram::precompile(SOURCE).unwrap();
    let line = SOURCE
        .lines()
        .position(|s| s == "exec sql commit;")
        .unwrap()
        + 1;
    let options = Options {
        stop_at_entry: false,
        breakpoints: vec![Breakpoint { line, column: None }],
        ..Options::default()
    };
    let events = RefCell::new(vec![]);
    let rows = RefCell::new(VecDeque::new());
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let r = p
        .debug_with(&mut f, &options, dispatch(&events, &rows), |s| {
            assert_eq!(s.site.kind, SiteKind::Sql);
            Command::Stop
        })
        .unwrap();
    assert!(matches!(r.status, SqlStatus::Stopped));
    assert!(
        !events
            .borrow()
            .iter()
            .any(|e| e.contains("Commit") || e.contains("Rollback"))
    );
    assert!(events.borrow().iter().any(|e| e.contains("CloseCursor")));
}
#[derive(Debug, PartialEq)]
struct BackendFailure {
    code: &'static str,
    uncertain: bool,
}
impl std::fmt::Display for BackendFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} uncertain={}", self.code, self.uncertain)
    }
}
#[test]
fn typed_sql_failure_in_callee_keeps_location_and_never_retries_or_cleans_up() {
    let p=SqlProgram::precompile("**free\ndcl-s N int(5);\nReadIt();\nN=99;\ndcl-proc ReadIt;\nexec sql select n into :N from synthetic;\nend-proc;").unwrap();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let mut sent = 0;
    let r = p
        .debug_with(
            &mut f,
            &Options::default(),
            |_, _| {
                sent += 1;
                Err(BackendFailure {
                    code: "08006",
                    uncertain: true,
                })
            },
            |_| Command::StepInto,
        )
        .unwrap();
    assert_eq!(sent, 1);
    assert_eq!(r.globals.text("N").unwrap(), "0");
    assert!(matches!(
        &r.status,
        SqlStatus::Failed(BodyError::Sql {
            line: 6,
            error: BackendFailure {
                code: "08006",
                uncertain: true
            },
            ..
        })
    ));
    let l400_rpg_frontend::debug::Status::Failed(d) = r.visual_status() else {
        panic!()
    };
    assert_eq!(d.line, 6);
    assert!(d.message.contains("08006"));
}
#[test]
fn preflight_rejects_bad_breakpoint_frame_and_budget_before_sql_effects() {
    let p = SqlProgram::precompile("**free\ndcl-s N int(5);\nexec sql commit;").unwrap();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let bad = Options {
        breakpoints: vec![Breakpoint {
            line: 999,
            column: None,
        }],
        ..Options::default()
    };
    assert!(
        p.debug_with(
            &mut f,
            &bad,
            |_, _| -> Result<(), ()> { panic!() },
            |_| panic!()
        )
        .is_err()
    );
    let other = SqlProgram::precompile("**free\ndcl-s M int(5);\nexec sql commit;").unwrap();
    let mut foreign = other.host_frame(&BTreeMap::new()).unwrap();
    let r = p
        .debug_with(
            &mut foreign,
            &Options::default(),
            |_, _| -> Result<(), ()> { panic!() },
            |_| panic!(),
        )
        .unwrap();
    assert!(matches!(r.status, SqlStatus::Failed(BodyError::Rpg(_))));
    let bad = Options {
        limits: ExecutionLimits {
            steps: 0,
            ..Default::default()
        },
        ..Options::default()
    };
    let r = p
        .debug_with(
            &mut f,
            &bad,
            |_, _| -> Result<(), ()> { panic!() },
            |_| panic!(),
        )
        .unwrap();
    assert!(matches!(r.status, SqlStatus::Failed(BodyError::Rpg(_))));
}
#[test]
fn combined_sql_record_profile_preserves_prior_memory_changes_on_explicit_rollback() {
    use l400_format_bindings::{Kind, RecordBinding};
    use l400_rpg_frontend::io::InputFile;
    let source = "**free\ndcl-f Orders keyed usage(*update);\ndcl-ds Row qualified;DEPT char(1);ID packed(5:0);AMOUNT packed(8:2);end-ds;\nexec sql begin;\nchain ('A':1) Orders Row;\nRow.AMOUNT+=2;\nupdate Orders Row;\nexec sql rollback;";
    let p = SqlProgram::precompile_with_records(source).unwrap();
    let layout = RecordBinding::compile(
        Kind::Printer,
        include_str!("../examples/record_input.dds"),
        "LINE",
    )
    .unwrap();
    let binding = p
        .bind_file("Orders", "Row", &layout, &["DEPT", "ID"])
        .unwrap();
    let bytes = layout
        .encode(&BTreeMap::from([
            ("DEPT".into(), "A".into()),
            ("ID".into(), "1".into()),
            ("AMOUNT".into(), "1.00".into()),
        ]))
        .unwrap();
    let mut records = p
        .bind_records(vec![InputFile::from_records(&binding, &[bytes]).unwrap()])
        .unwrap();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let mut events = vec![];
    let mut sites = vec![];
    let r = p
        .debug_with_records(
            &mut f,
            &mut records,
            &Options::default(),
            |i, _| {
                events.push(format!("{:?}", i.kind()));
                Ok::<_, ()>(())
            },
            |s| {
                sites.push(s.clone());
                Command::StepInto
            },
        )
        .unwrap();
    assert!(matches!(r.status, SqlStatus::Completed));
    assert_eq!(events.len(), 2);
    assert!(sites.last().unwrap().files["ORDERS"].found);
    assert_eq!(
        layout
            .decode(&records.records("Orders").unwrap()[0])
            .unwrap()["AMOUNT"],
        "3.00"
    );
    let unbound = p
        .debug_with(
            &mut f,
            &Options::default(),
            |_, _| -> Result<(), ()> { panic!() },
            |_| panic!(),
        )
        .unwrap();
    assert!(matches!(
        unbound.status,
        SqlStatus::Failed(BodyError::Rpg(_))
    ));
}
