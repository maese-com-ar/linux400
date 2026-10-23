use crossterm::event::{KeyCode, KeyEvent};
use l400_format_file::{Kind, RecordBinding};
use l400_rpg_frontend::{
    debug::{Command, Options, SiteKind, Status},
    io::{InputFile, IoProgram},
};
use l400_source_tools::debugger::{Action, IoDebugger, Pane, Phase, View};
use ratatui_core::{buffer::Buffer, layout::Rect, widgets::Widget};
use std::collections::BTreeMap;
const SOURCE: &str = include_str!("../../rpg_frontend/examples/debug_records.rpgle");
fn layout() -> RecordBinding {
    RecordBinding::compile(
        Kind::Printer,
        include_str!("../../rpg_frontend/examples/record_input.dds"),
        "LINE",
    )
    .unwrap()
}
fn lines() -> Vec<String> {
    SOURCE.split('\n').map(str::to_string).collect()
}
fn inputs() -> Vec<InputFile> {
    let p = IoProgram::compile(SOURCE).unwrap();
    let layout = layout();
    let binding = p
        .bind_file("Orders", "Row", &layout, &["DEPT", "ID"])
        .unwrap();
    let row = layout
        .encode(&BTreeMap::from([
            ("DEPT".into(), "A".into()),
            ("ID".into(), "1".into()),
            ("AMOUNT".into(), "1.00".into()),
        ]))
        .unwrap();
    vec![InputFile::from_records(&binding, &[row]).unwrap()]
}
fn make() -> IoDebugger {
    IoDebugger::new(&lines(), "RPGLE", Options::default(), inputs()).unwrap()
}
fn key(v: &mut View, key: KeyCode) -> Action {
    v.handle(KeyEvent::from(key))
}
fn files(v: &mut View) {
    for _ in 0..5 {
        if v.pane() == Pane::Files {
            return;
        }
        key(v, KeyCode::Tab);
    }
    panic!("No Files pane")
}
fn screen(v: &mut View) -> String {
    let mut b = Buffer::empty(Rect::new(0, 0, 80, 16));
    v.render(b.area, &mut b);
    b.content
        .chunks(80)
        .map(|r| r.iter().map(|c| c.symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn actual_working_record_steps_render_live_flags_then_final_data_without_replay() {
    let mut debugger = make();
    assert_eq!(key(debugger.view_mut(), KeyCode::F(5)), Action::Start);
    let mut states = vec![];
    let result = debugger
        .run(&lines(), &BTreeMap::new(), |view| {
            let stop = view.snapshot().unwrap().clone();
            if stop.site.kind == SiteKind::RecordIo {
                files(view);
                let text = screen(view);
                assert!(text.contains("working memory only"));
                assert!(text.contains("ORDERS"));
                states.push(stop.files["ORDERS"]);
            }
            let Action::Command(command) = key(view, KeyCode::F(11)) else {
                panic!("No step command")
            };
            command
        })
        .unwrap();
    assert_eq!(result.status, Status::Completed);
    assert_eq!(states.len(), 8);
    assert!(!states[0].found);
    assert!(states[1].found);
    assert_eq!(debugger.view().phase(), Phase::Finished);
    assert!(debugger.view().file_statuses()["ORDERS"].eof);
    assert_eq!(debugger.view().final_values()["N"].text, "2");
    let rows = debugger.records("Orders").unwrap();
    assert_eq!(rows.len(), 1);
    let row = layout().decode(&rows[0]).unwrap();
    assert_eq!(row["ID"], "2");
    assert_eq!(row["AMOUNT"], "2.00");
    assert!(
        debugger
            .run(&lines(), &BTreeMap::new(), |_| panic!("cannot replay"))
            .is_err()
    );
    assert_eq!(debugger.records("Orders").unwrap(), rows);
}
#[test]
fn ending_via_existing_keys_before_write_keeps_prior_memory_effects_only() {
    let mut debugger = make();
    let write = SOURCE
        .lines()
        .position(|s| s == "write Orders Row;")
        .unwrap()
        + 1;
    let report = debugger
        .run(&lines(), &BTreeMap::new(), |v| {
            if v.snapshot().unwrap().site.location.line == write {
                let Action::Command(c) = key(v, KeyCode::F(12)) else {
                    panic!("No end command")
                };
                c
            } else {
                Command::StepInto
            }
        })
        .unwrap();
    assert_eq!(report.status, Status::Stopped);
    let rows = debugger.records("Orders").unwrap();
    assert_eq!(rows.len(), 1);
    let row = layout().decode(&rows[0]).unwrap();
    assert_eq!(row["ID"], "1");
    assert_eq!(row["AMOUNT"], "2.00");
    assert!(
        debugger
            .view()
            .help()
            .iter()
            .any(|s| s.contains("does not undo"))
    );
}
#[test]
fn changed_source_or_invalid_globals_end_setup_before_record_operations() {
    let mut debugger = make();
    let original = debugger.records("Orders").unwrap();
    let mut current = lines();
    current.push("// changed".into());
    assert!(
        debugger
            .run(&current, &BTreeMap::new(), |_| panic!("stale source"))
            .is_err()
    );
    assert_eq!(debugger.records("Orders").unwrap(), original);
    assert_eq!(debugger.view().phase(), Phase::Finished);
    let mut debugger = make();
    assert!(
        debugger
            .run(
                &lines(),
                &BTreeMap::from([("N".into(), "40000".into())]),
                |_| panic!("invalid input")
            )
            .is_err()
    );
    assert_eq!(debugger.records("Orders").unwrap(), original);
}
#[test]
fn wrong_profile_sql_and_unbound_records_are_not_silently_adapted() {
    assert!(IoDebugger::new(&lines(), "SQLRPGLE", Options::default(), inputs()).is_err());
    assert!(IoDebugger::new(&lines(), "RPGLE", Options::default(), vec![]).is_err());
    let sql = SOURCE
        .replace("return;", "exec sql commit;return;")
        .split('\n')
        .map(str::to_string)
        .collect::<Vec<_>>();
    assert!(IoDebugger::new(&sql, "RPGLE", Options::default(), inputs()).is_err());
    let mut debugger = make();
    files(debugger.view_mut());
    let text = screen(debugger.view_mut());
    assert!(text.contains("Ready"));
    assert!(text.contains("working records in memory"));
}
