use l400_format_bindings::{Kind, RecordBinding};
use l400_rpg_frontend::{
    ExecutionLimits,
    debug::{Breakpoint, Command, Options, SiteKind, Status},
    io::{InputFile, InputSession, IoProgram},
};
use std::collections::BTreeMap;
const SOURCE: &str = include_str!("../examples/debug_records.rpgle");
fn layout() -> RecordBinding {
    RecordBinding::compile(
        Kind::Printer,
        include_str!("../examples/record_input.dds"),
        "LINE",
    )
    .unwrap()
}
fn row(dept: &str, id: &str, amount: &str) -> Vec<u8> {
    layout()
        .encode(&BTreeMap::from([
            ("DEPT".into(), dept.into()),
            ("ID".into(), id.into()),
            ("AMOUNT".into(), amount.into()),
        ]))
        .unwrap()
}
fn bind_session(source: &str) -> (IoProgram, InputSession) {
    let program = IoProgram::compile(source).unwrap();
    let binding = program
        .bind_file("Orders", "Row", &layout(), &["DEPT", "ID"])
        .unwrap();
    let session = program
        .bind_inputs(vec![
            InputFile::from_records(&binding, &[row("A", "1", "1.00")]).unwrap(),
        ])
        .unwrap();
    (program, session)
}
#[test]
fn stepping_each_record_operation_once_matches_ordinary_execution_and_keeps_owned_flags() {
    let (program, mut debug) = bind_session(SOURCE);
    let (_, mut ordinary) = bind_session(SOURCE);
    let mut frame = debug.host_frame(&BTreeMap::new()).unwrap();
    let mut expected = ordinary.host_frame(&BTreeMap::new()).unwrap();
    ordinary.execute(&mut expected).unwrap();
    let mut stops = vec![];
    let report = debug
        .debug(&mut frame, &Options::default(), |s| {
            stops.push(s.clone());
            Command::StepInto
        })
        .unwrap();
    assert_eq!(report.status, Status::Completed);
    assert_eq!(stops.len(), program.debug_sites().len());
    assert_eq!(
        stops
            .iter()
            .filter(|s| s.site.kind == SiteKind::RecordIo)
            .count(),
        8
    );
    assert_eq!(
        debug.records("Orders").unwrap(),
        ordinary.records("Orders").unwrap()
    );
    assert_eq!(debug.file_statuses(), ordinary.file_statuses());
    assert_eq!(frame.text("N").unwrap(), "2");
    for name in program.variables() {
        assert_eq!(
            frame.text(&name).unwrap(),
            expected.text(&name).unwrap(),
            "{name}"
        );
    }
    assert!(!stops.first().unwrap().files["ORDERS"].found);
    assert!(stops.last().unwrap().files["ORDERS"].eof);
    let rows = debug.records("Orders").unwrap();
    assert_eq!(rows.len(), 1);
    let row = layout().decode(&rows[0]).unwrap();
    assert_eq!(row["ID"], "2");
    assert_eq!(row["AMOUNT"], "2.00");
}
#[test]
fn ending_before_write_preserves_prior_working_update_without_executing_the_write() {
    let (_, mut session) = bind_session(SOURCE);
    let line = SOURCE
        .lines()
        .position(|s| s == "write Orders Row;")
        .unwrap()
        + 1;
    let options = Options {
        stop_at_entry: false,
        breakpoints: vec![Breakpoint { line, column: None }],
        ..Options::default()
    };
    let mut frame = session.host_frame(&BTreeMap::new()).unwrap();
    let report = session
        .debug(&mut frame, &options, |stop| {
            assert_eq!(stop.site.kind, SiteKind::RecordIo);
            assert_eq!(stop.site.location.line, line);
            assert_eq!(stop.variables["ROW.ID"].text, "2");
            assert!(stop.files["ORDERS"].found);
            Command::Stop
        })
        .unwrap();
    assert_eq!(report.status, Status::Stopped);
    let rows = session.records("Orders").unwrap();
    assert_eq!(rows.len(), 1);
    let row = layout().decode(&rows[0]).unwrap();
    assert_eq!(row["ID"], "1");
    assert_eq!(row["AMOUNT"], "2.00");
}
#[test]
fn invalid_breakpoint_or_foreign_frame_has_no_record_effects() {
    let (_, mut session) = bind_session(SOURCE);
    let original = session.records("Orders").unwrap();
    let mut frame = session.host_frame(&BTreeMap::new()).unwrap();
    let bad = Options {
        breakpoints: vec![Breakpoint {
            line: 999,
            column: None,
        }],
        ..Options::default()
    };
    assert!(
        session
            .debug(&mut frame, &bad, |_| panic!(
                "invalid breakpoint must not dispatch"
            ))
            .is_err()
    );
    let other = IoProgram::compile(
        &SOURCE.replace("dcl-s N int(5);", "dcl-s N int(5);dcl-s Extra int(5);"),
    )
    .unwrap();
    let mut foreign = other.host_frame(&BTreeMap::new()).unwrap();
    let report = session
        .debug(&mut foreign, &Options::default(), |_| {
            panic!("invalid frame must not dispatch")
        })
        .unwrap();
    assert!(matches!(report.status, Status::Failed(_)));
    assert_eq!(session.records("Orders").unwrap(), original);
}
#[test]
fn record_failure_and_step_budget_keep_existing_operation_semantics() {
    let (_, mut session) = bind_session(SOURCE);
    let original = session.records("Orders").unwrap();
    let mut frame = session.host_frame(&BTreeMap::new()).unwrap();
    let options = Options {
        limits: ExecutionLimits {
            steps: 2,
            call_depth: 32,
        },
        ..Options::default()
    };
    let report = session
        .debug(&mut frame, &options, |_| Command::StepInto)
        .unwrap();
    assert!(matches!(report.status, Status::Failed(_)));
    assert_eq!(frame.text("Row.AMOUNT").unwrap(), "2.00");
    assert_eq!(session.records("Orders").unwrap(), original);
    let source = SOURCE.split("chain (").next().unwrap().to_string() + "update Orders Row;";
    let (_, mut session) = bind_session(&source);
    let mut frame = session.host_frame(&BTreeMap::new()).unwrap();
    let report = session
        .debug(&mut frame, &Options::default(), |_| Command::Continue)
        .unwrap();
    assert!(matches!(report.status, Status::Failed(_)));
    assert_eq!(session.records("Orders").unwrap(), original);
}
#[test]
fn step_into_out_and_next_preserve_procedure_local_record_scope() {
    let source = "**free\ndcl-f Orders keyed usage(*UPDATE);dcl-s N int(5);\nAdjust();N=1;return;\ndcl-proc Adjust;dcl-ds Work qualified;DEPT char(1);ID packed(5:0);AMOUNT packed(8:2);end-ds;\nchain ('A':1) Orders Work;Work.AMOUNT+=2;update Orders Work;return;end-proc;";
    for into in [true, false] {
        let p = IoProgram::compile(source).unwrap();
        let binding = p
            .bind_file_scoped("Orders", Some("Adjust"), "Work", &layout(), &["DEPT", "ID"])
            .unwrap();
        let mut session = p
            .bind_inputs(vec![
                InputFile::from_records(&binding, &[row("A", "1", "1.00")]).unwrap(),
            ])
            .unwrap();
        let mut frame = session.host_frame(&BTreeMap::new()).unwrap();
        let mut scopes = vec![];
        let report = session
            .debug(&mut frame, &Options::default(), |s| {
                scopes.push(s.site.procedure.clone());
                if scopes.len() == 1 {
                    if into {
                        Command::StepInto
                    } else {
                        Command::StepOver
                    }
                } else if s.site.procedure.is_some() {
                    assert!(s.variables["WORK.AMOUNT"].local);
                    Command::StepOut
                } else {
                    Command::Continue
                }
            })
            .unwrap();
        assert_eq!(report.status, Status::Completed);
        assert_eq!(
            scopes.iter().filter(|s| s.is_some()).count(),
            usize::from(into)
        );
        assert_eq!(
            layout()
                .decode(&session.records("Orders").unwrap()[0])
                .unwrap()["AMOUNT"],
            "3.00"
        );
    }
}
#[test]
fn empty_working_input_exposes_eof_at_the_next_source_site() {
    let p=IoProgram::compile("**free\ndcl-f Orders keyed usage(*INPUT);dcl-ds Row qualified;DEPT char(1);ID packed(5:0);AMOUNT packed(8:2);end-ds;dcl-s Empty ind;\nread Orders Row;\nEmpty=%eof(Orders);\nreturn;").unwrap();
    let binding = p
        .bind_file("Orders", "Row", &layout(), &["DEPT", "ID"])
        .unwrap();
    let mut session = p
        .bind_inputs(vec![InputFile::from_records(&binding, &[]).unwrap()])
        .unwrap();
    let mut frame = session.host_frame(&BTreeMap::new()).unwrap();
    let mut flags = vec![];
    let report = session
        .debug(&mut frame, &Options::default(), |s| {
            flags.push(s.files["ORDERS"]);
            Command::StepInto
        })
        .unwrap();
    assert_eq!(report.status, Status::Completed);
    assert!(!flags[0].eof);
    assert!(flags[1].eof);
    assert_eq!(frame.text("Empty").unwrap(), "*ON");
}
