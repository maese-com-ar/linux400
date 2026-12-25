//! Actual widget/interpreter and explicit scripted SQL replies; no SQL engine.
use crossterm::event::{KeyCode, KeyEvent};
use l400_rpg_frontend::{
    debug::{Command, Options, SiteKind, SqlStatus, Status},
    sql::{BodyError, InstructionKind},
};
use l400_source_tools::debugger::{Action, Phase, SqlDebugger};
use ratatui_core::{buffer::Buffer, layout::Rect, widgets::Widget};
use std::{cell::RefCell, collections::BTreeMap};
const SOURCE: &str =
    "**free\ndcl-s N int(5);\nexec sql select n into :N from synthetic;\nN+=1;\nexec sql commit;";
fn lines(s: &str) -> Vec<String> {
    s.split('\n').map(str::to_string).collect()
}
fn image(v: &mut l400_source_tools::debugger::View) -> String {
    let mut b = Buffer::empty(Rect::new(0, 0, 80, 16));
    v.render(b.area, &mut b);
    b.content
        .chunks(80)
        .map(|r| r.iter().map(|c| c.symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}
#[test]
fn visual_sql_stops_show_hosts_then_typed_final_values_without_reexecution() {
    let source = lines(SOURCE);
    let mut d = SqlDebugger::new(&source, "SQLRPGLE", Options::default(), None).unwrap();
    assert_eq!(d.program().instructions().len(), 2);
    assert_eq!(
        d.view_mut().handle(KeyEvent::from(KeyCode::F(5))),
        Action::Start
    );
    assert!(
        d.view()
            .help()
            .iter()
            .any(|s| s.contains("never retries SQL"))
    );
    let sent = RefCell::new(0);
    let mut observed = vec![];
    let r = d
        .run(
            &source,
            &BTreeMap::new(),
            |i, f| {
                *sent.borrow_mut() += 1;
                if matches!(i.kind(), InstructionKind::Statement(_)) {
                    f.set("N", "7")?;
                }
                Ok::<_, l400_rpg_frontend::Diagnostic>(())
            },
            |v| {
                let s = v.snapshot().unwrap();
                observed.push((s.site.kind, s.variables["N"].text.clone(), *sent.borrow()));
                assert!(image(v).contains("SQLRPGLE"));
                let Action::Command(command) = v.handle(KeyEvent::from(KeyCode::F(11))) else {
                    panic!()
                };
                command
            },
        )
        .unwrap();
    assert!(matches!(r.status, SqlStatus::Completed));
    assert_eq!(
        observed,
        [
            (SiteKind::Sql, "0".into(), 0),
            (SiteKind::Assignment, "7".into(), 1),
            (SiteKind::Sql, "8".into(), 1)
        ]
    );
    assert_eq!(*sent.borrow(), 2);
    assert_eq!(d.view().final_values()["N"].text, "8");
    assert_eq!(d.view().phase(), Phase::Finished);
    assert!(image(d.view_mut()).contains("Completed"));
    assert!(
        d.run(
            &source,
            &BTreeMap::new(),
            |_, _| -> Result<(), String> { panic!() },
            |_| panic!()
        )
        .is_err()
    );
}
#[test]
fn visual_end_before_first_sql_performs_no_dispatch_or_implicit_cleanup() {
    let source = lines(SOURCE);
    let mut d = SqlDebugger::new(&source, "SQLRPGLE", Options::default(), None).unwrap();
    let r = d
        .run(
            &source,
            &BTreeMap::new(),
            |_, _| -> Result<(), String> { panic!() },
            |v| {
                let Action::Command(c) = v.handle(KeyEvent::from(KeyCode::F(12))) else {
                    panic!()
                };
                c
            },
        )
        .unwrap();
    assert!(matches!(r.status, SqlStatus::Stopped));
    assert_eq!(d.view().status(), Some(&Status::Stopped));
}
#[derive(Debug)]
struct Failure {
    state: &'static str,
    not_sent: bool,
}
impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SQLSTATE {} not_sent={}", self.state, self.not_sent)
    }
}
#[test]
fn visual_failure_keeps_original_typed_error_and_source_location() {
    let source = lines(SOURCE);
    let mut d = SqlDebugger::new(&source, "SQLRPGLE", Options::default(), None).unwrap();
    let mut sent = 0;
    let r = d
        .run(
            &source,
            &BTreeMap::new(),
            |_, _| {
                sent += 1;
                Err(Failure {
                    state: "22003",
                    not_sent: false,
                })
            },
            |_| Command::Continue,
        )
        .unwrap();
    assert_eq!(sent, 1);
    assert!(matches!(
        &r.status,
        SqlStatus::Failed(BodyError::Sql {
            line: 3,
            error: Failure {
                state: "22003",
                not_sent: false
            },
            ..
        })
    ));
    assert!(matches!(d.view().status(),Some(Status::Failed(e)) if e.line==3));
    assert!(image(d.view_mut()).contains("22003"));
    assert_eq!(d.view().final_values()["N"].text, "0");
}
#[test]
fn explicit_profile_bound_records_and_stale_input_guards_precede_dispatch() {
    let source = lines(SOURCE);
    assert!(SqlDebugger::new(&source, "RPGLE", Options::default(), None).is_err());
    assert!(SqlDebugger::new(&source, "SQLRPGLE", Options::default(), Some(vec![])).is_err());
    let mut d = SqlDebugger::new(&source, "SQLRPGLE", Options::default(), None).unwrap();
    let mut changed = source.clone();
    changed[0].push(' ');
    assert!(
        d.run(
            &changed,
            &BTreeMap::new(),
            |_, _| -> Result<(), String> { panic!() },
            |_| panic!()
        )
        .is_err()
    );
    let mut d = SqlDebugger::new(&source, "SQLRPGLE", Options::default(), None).unwrap();
    assert!(
        d.run(
            &source,
            &BTreeMap::from([("N".into(), "bad".into())]),
            |_, _| -> Result<(), String> { panic!() },
            |_| panic!()
        )
        .is_err()
    );
    assert_eq!(d.view().phase(), Phase::Finished);
}

#[test]
fn combined_visual_mode_runs_real_working_update_and_shows_file_flags_at_sql_pause() {
    use l400_format_file::{Kind, RecordBinding};
    use l400_rpg_frontend::{io::InputFile, sql::SqlProgram};
    let s = "**free\ndcl-f Orders keyed usage(*update);\ndcl-ds Row qualified;DEPT char(1);ID packed(5:0);AMOUNT packed(8:2);end-ds;\nexec sql begin;\nchain ('A':1) Orders Row;\nRow.AMOUNT+=2;\nupdate Orders Row;\nexec sql rollback;";
    let source = lines(s);
    let p = SqlProgram::precompile_with_records(s).unwrap();
    let layout = RecordBinding::compile(
        Kind::Printer,
        include_str!("../../rpg_frontend/examples/record_input.dds"),
        "LINE",
    )
    .unwrap();
    let b = p
        .bind_file("Orders", "Row", &layout, &["DEPT", "ID"])
        .unwrap();
    let bytes = layout
        .encode(&BTreeMap::from([
            ("DEPT".into(), "A".into()),
            ("ID".into(), "1".into()),
            ("AMOUNT".into(), "1.00".into()),
        ]))
        .unwrap();
    let input = InputFile::from_records(&b, &[bytes]).unwrap();
    let mut d =
        SqlDebugger::new(&source, "SQLRPGLE", Options::default(), Some(vec![input])).unwrap();
    let mut events = vec![];
    let r = d
        .run(
            &source,
            &BTreeMap::new(),
            |i, _| {
                events.push(format!("{:?}", i.kind()));
                Ok::<_, String>(())
            },
            |v| {
                let s = v.snapshot().unwrap();
                if s.site.kind == SiteKind::Sql && s.site.location.line == 8 {
                    assert!(v.file_statuses()["ORDERS"].found);
                    for _ in 0..4 {
                        v.handle(KeyEvent::from(KeyCode::Tab));
                    }
                    assert!(image(v).contains("working memory only"));
                }
                Command::StepInto
            },
        )
        .unwrap();
    assert!(matches!(r.status, SqlStatus::Completed));
    assert_eq!(events.len(), 2);
    assert_eq!(
        layout.decode(&d.records("Orders").unwrap()[0]).unwrap()["AMOUNT"],
        "3.00"
    );
    assert!(d.view().file_statuses()["ORDERS"].found);
}
