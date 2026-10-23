use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use l400_rpg_frontend::{
    ExecutionLimits, Program,
    debug::{Breakpoint, Command, Options, Status},
};
use l400_source_tools::debugger::{Action, Debugger, Pane, Phase, Profile, View};
use ratatui_core::{buffer::Buffer, layout::Rect, style::Color, widgets::Widget};
use std::collections::BTreeMap;
const SOURCE: &str = include_str!("../../rpg_frontend/examples/debug_values.rpgle");
fn lines(s: &str) -> Vec<String> {
    s.split('\n').map(str::to_string).collect()
}
fn make(s: &str, options: Options) -> (Debugger, Vec<String>) {
    let source = lines(s);
    (
        Debugger::new(&source, "RPGLE", Profile::Free, options).unwrap(),
        source,
    )
}
fn key(v: &mut View, k: KeyCode) -> Action {
    v.handle(KeyEvent::from(k))
}
fn command(v: &mut View, k: KeyCode) -> Command {
    let Action::Command(c) = key(v, k) else {
        panic!("No debugger command")
    };
    c
}
fn pane(v: &mut View, p: Pane) {
    for _ in 0..4 {
        if v.pane() == p {
            return;
        }
        key(v, KeyCode::Tab);
    }
    panic!("Missing pane")
}
fn image(v: &mut View, w: u16, h: u16) -> Buffer {
    let mut b = Buffer::empty(Rect::new(0, 0, w, h));
    v.render(b.area, &mut b);
    b
}
fn text(b: &Buffer) -> String {
    b.content
        .chunks(usize::from(b.area.width))
        .map(|r| r.iter().map(|c| c.symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}
#[test]
fn actual_step_controls_show_exact_values_aliases_and_final_results_once() {
    let (mut debugger, source) = make(SOURCE, Options::default());
    let mut stops = vec![];
    assert_eq!(key(debugger.view_mut(), KeyCode::F(5)), Action::Start);
    let report = debugger
        .run(&source, &BTreeMap::new(), |view| {
            let stop = view.snapshot().unwrap();
            stops.push((stop.site.location.line, stop.globals["N"].text.clone()));
            if stop.site.location.line == 12 {
                assert_eq!(stop.variables["PRICE"].text, "9007199254740992.03");
                assert!(stop.variables["ARG"].aliases.contains(&"N".into()));
                let aliases = stop.variables["ARG"].aliases.join(",");
                pane(view, Pane::Visible);
                let screen = text(&image(view, 80, 16));
                assert!(screen.contains("LOCAL"));
                assert!(screen.contains(&format!("aliases: {aliases}")));
                key(view, KeyCode::Down);
                key(view, KeyCode::Down);
                let screen = text(&image(view, 80, 16));
                assert!(screen.contains("9007199254740992.03"));
            }
            command(view, KeyCode::F(11))
        })
        .unwrap();
    assert_eq!(
        stops,
        [
            (5, "1".into()),
            (12, "1".into()),
            (13, "2".into()),
            (6, "2".into())
        ]
    );
    assert_eq!(report.status, Status::Completed);
    assert_eq!(report.globals.text("N").unwrap(), "3");
    assert_eq!(report.globals.text("Total").unwrap(), "9007199254740992.05");
    assert_eq!(debugger.view().phase(), Phase::Finished);
    assert!(debugger.view().snapshot().is_none());
    assert_eq!(
        debugger.view().final_values()["TOTAL"].text,
        "9007199254740992.05"
    );
    assert_eq!(source.join("\n"), SOURCE);
    assert!(
        debugger
            .run(&source, &BTreeMap::new(), |_| panic!())
            .is_err()
    );
}
#[test]
fn next_and_out_use_real_engine_frames_and_explicit_breakpoints() {
    let mut options = Options::default();
    options.breakpoints.push(Breakpoint {
        line: 12,
        column: None,
    });
    let (mut debugger, source) = make(SOURCE, options);
    let mut seen = vec![];
    debugger
        .run(&source, &BTreeMap::new(), |v| {
            let s = v.snapshot().unwrap();
            seen.push((s.site.location.line, s.stack.len()));
            if s.site.location.line == 12 {
                command(v, KeyCode::F(6))
            } else {
                command(v, KeyCode::F(10))
            }
        })
        .unwrap();
    assert_eq!(seen, [(5, 1), (12, 2), (6, 1)]);
}
#[test]
fn visual_breakpoint_toggle_is_exact_pre_run_and_does_not_fake_live_changes() {
    let (mut debugger, source) = make(
        SOURCE,
        Options {
            stop_at_entry: false,
            ..Default::default()
        },
    );
    key(debugger.view_mut(), KeyCode::End);
    key(debugger.view_mut(), KeyCode::Up);
    assert_eq!(debugger.view().selected_site().unwrap().location.line, 12);
    key(debugger.view_mut(), KeyCode::F(9));
    assert_eq!(
        debugger.view().breakpoints(),
        [Breakpoint {
            line: 12,
            column: Some(5)
        }]
    );
    key(debugger.view_mut(), KeyCode::F(9));
    assert!(debugger.view().breakpoints().is_empty());
    key(debugger.view_mut(), KeyCode::F(9));
    let mut seen = vec![];
    debugger
        .run(&source, &BTreeMap::new(), |v| {
            seen.push(v.snapshot().unwrap().site.location.line);
            let old = v.breakpoints().to_vec();
            key(v, KeyCode::F(9));
            assert_eq!(old, v.breakpoints());
            assert!(v.notice().contains("before this run"));
            command(v, KeyCode::F(5))
        })
        .unwrap();
    assert_eq!(seen, [12]);
}
#[test]
fn ended_run_has_no_live_stack_and_stop_cannot_be_resumed() {
    let (mut debugger, source) = make(SOURCE, Options::default());
    let report = debugger
        .run(&source, &BTreeMap::new(), |v| command(v, KeyCode::F(12)))
        .unwrap();
    assert_eq!(report.status, Status::Stopped);
    assert_eq!(report.globals.text("N").unwrap(), "1");
    assert_eq!(report.globals.text("Total").unwrap(), "0.00");
    assert!(debugger.view().snapshot().is_none());
    pane(debugger.view_mut(), Pane::Stack);
    assert!(text(&image(debugger.view_mut(), 80, 14)).contains("No live stack"));
    assert_eq!(key(debugger.view_mut(), KeyCode::F(11)), Action::None);
    assert_eq!(key(debugger.view_mut(), KeyCode::F(5)), Action::None);
    assert_eq!(key(debugger.view_mut(), KeyCode::F(12)), Action::Close);
}
#[test]
fn visible_shadow_const_and_global_values_are_inspected_without_assignment() {
    let source = "**free\ndcl-s N int(5) inz(7);\ndcl-s Seen int(5);\nObserve(N:N);\ndcl-proc Observe;\ndcl-pi *n;N int(5);C int(5) const;end-pi;\nN+=1;\nSeen=C;\nend-proc;";
    let (mut debugger, source) = make(source, Options::default());
    let report = debugger
        .run(&source, &BTreeMap::new(), |v| {
            if v.snapshot().unwrap().site.location.line == 7 {
                assert!(v.snapshot().unwrap().variables["C"].readonly);
                pane(v, Pane::Visible);
                let screen = text(&image(v, 80, 14));
                assert!(screen.contains("CONST"));
                assert!(screen.contains("LOCAL"));
                pane(v, Pane::Globals);
                let screen = text(&image(v, 80, 14));
                assert!(screen.contains("GLOBAL"));
            }
            command(v, KeyCode::F(11))
        })
        .unwrap();
    assert_eq!(report.globals.text("N").unwrap(), "8");
    assert_eq!(report.globals.text("Seen").unwrap(), "8");
}
#[test]
fn stack_selection_shows_calling_source_without_switching_variable_context() {
    let (mut debugger, source) = make(SOURCE, Options::default());
    let mut inspected = false;
    debugger
        .run(&source, &BTreeMap::new(), |v| {
            if v.snapshot().unwrap().site.location.line == 12 {
                let before = v.snapshot().unwrap().clone();
                pane(v, Pane::Stack);
                let screen = text(&image(v, 80, 14));
                assert!(screen.contains("COMPUTE"));
                assert!(screen.contains("5:7"));
                key(v, KeyCode::Enter);
                assert_eq!(v.pane(), Pane::Source);
                assert_eq!(v.selected_site().unwrap().location.line, 5);
                assert_eq!(v.snapshot(), Some(&before));
                inspected = true;
            }
            command(v, KeyCode::F(11))
        })
        .unwrap();
    assert!(inspected);
}
#[test]
fn character_value_scrolling_preserves_spaces_and_reads_real_snapshot() {
    let s = format!(
        "**free\ndcl-s A char(100) inz('{}');\ndcl-s N int(5);\nN=1;",
        "X".repeat(98)
    );
    let (mut debugger, source) = make(&s, Options::default());
    debugger
        .run(&source, &BTreeMap::new(), |v| {
            pane(v, Pane::Visible);
            let before = v.snapshot().unwrap().variables["A"].text.clone();
            assert_eq!(before.len(), 100);
            assert!(before.ends_with("  "));
            let first = text(&image(v, 72, 14));
            assert!(first.contains("Value 0..40/100"));
            for _ in 0..30 {
                key(v, KeyCode::Right);
            }
            let last = text(&image(v, 72, 14));
            assert!(last.contains("Value 99..100/100 [ ]"));
            assert_eq!(before, v.snapshot().unwrap().variables["A"].text);
            command(v, KeyCode::F(5))
        })
        .unwrap();
}
#[test]
fn error_and_budget_reports_keep_actual_partial_globals() {
    for (s, options) in [
        ("**free\ndcl-s N int(5);\nN=2;N=99999;", Options::default()),
        (
            "**free\ndcl-s N packed(31:0);\nN=1;\nN=9999999999999999999999999999999*9999999999999999999999999999999;",
            Options::default(),
        ),
        (
            "**free\ndcl-s N int(5);\ndow *on;N+=1;enddo;",
            Options {
                limits: ExecutionLimits {
                    steps: 12,
                    call_depth: 32,
                },
                ..Default::default()
            },
        ),
    ] {
        let program = Program::compile(s).unwrap();
        let expected = program
            .debug(&BTreeMap::new(), &options, |_| Command::Continue)
            .unwrap();
        let (mut debugger, source) = make(s, options);
        let actual = debugger
            .run(&source, &BTreeMap::new(), |v| command(v, KeyCode::F(5)))
            .unwrap();
        assert_eq!(actual.status, expected.status);
        assert!(matches!(actual.status, Status::Failed(_)));
        if let Status::Failed(diagnostic) = &actual.status {
            assert_eq!(
                debugger.view().selected_site().unwrap().location.line,
                diagnostic.line
            );
        }
        assert_eq!(
            actual.globals.text("N").unwrap(),
            expected.globals.text("N").unwrap()
        );
        assert_eq!(
            debugger.view().final_values()["N"].text,
            actual.globals.text("N").unwrap()
        );
        assert!(debugger.view().snapshot().is_none());
    }
}
#[test]
fn invalid_configuration_or_inputs_never_reach_a_stop() {
    for (options, inputs) in [
        (
            Options {
                breakpoints: vec![Breakpoint {
                    line: 3,
                    column: None,
                }],
                ..Default::default()
            },
            BTreeMap::new(),
        ),
        (
            Options::default(),
            BTreeMap::from([("N".into(), "bad".into())]),
        ),
    ] {
        let (mut debugger, source) = make(SOURCE, options);
        assert!(
            debugger
                .run(&source, &inputs, |_| panic!("Invalid setup executed"))
                .is_err()
        );
        assert!(debugger.view().setup_error().is_some());
        assert!(debugger.view().final_values().is_empty());
        assert_eq!(debugger.view().phase(), Phase::Finished);
    }
}
#[test]
fn changed_source_is_rejected_before_execution_and_profiles_are_explicit() {
    let (mut debugger, mut source) = make(SOURCE, Options::default());
    source[2] = source[2].replace("inz(1)", "inz(5)");
    assert!(
        debugger
            .run(&source, &BTreeMap::new(), |_| panic!())
            .is_err()
    );
    assert!(
        debugger
            .view()
            .setup_error()
            .unwrap()
            .message
            .contains("Source buffer changed")
    );
    for kind in ["SQLRPGLE", "RPG", "CBL", ""] {
        assert!(Debugger::new(&lines(SOURCE), kind, Profile::Free, Options::default()).is_err());
    }
    for s in [
        "**free\ndcl-s N int(5);exec sql select 1 into :N;",
        include_str!("../../rpg_frontend/examples/record_mutations.rpgle"),
    ] {
        assert!(Debugger::new(&lines(s), "RPGLE", Profile::Free, Options::default()).is_err());
    }
    assert!(
        Debugger::new(
            &["x".repeat(65537)],
            "RPGLE",
            Profile::Free,
            Options::default()
        )
        .is_err()
    );
}
#[test]
fn column_profile_keeps_physical_debug_and_source_positions() {
    let source = lines("00001  dcl-s N int(5);\n00002C                   EVAL      N = 1\n");
    let mut debugger =
        Debugger::new(&source, "RPGLE", Profile::Column, Options::default()).unwrap();
    let report = debugger
        .run(&source, &BTreeMap::new(), |v| {
            assert_eq!(
                (
                    v.snapshot().unwrap().site.location.line,
                    v.snapshot().unwrap().site.location.column
                ),
                (2, 36)
            );
            assert!(text(&image(v, 80, 14)).contains("00002C"));
            command(v, KeyCode::F(5))
        })
        .unwrap();
    assert_eq!(report.globals.text("N").unwrap(), "1");
}
#[test]
fn rendering_paging_clipping_modifiers_and_empty_program_are_safe() {
    // Final typed inspection also works when no breakpoint/entry stop occurs.
    let (mut uninterrupted, initial) = make(
        "**free\ndcl-s N int(5) inz(7);\nN+=1;",
        Options {
            stop_at_entry: false,
            ..Default::default()
        },
    );
    uninterrupted
        .run(&initial, &BTreeMap::new(), |_| panic!())
        .unwrap();
    assert_eq!(uninterrupted.view().final_values()["N"].kind, "INT(5)");
    assert_eq!(uninterrupted.view().final_values()["N"].text, "8");
    let (mut debugger, source) = make("**free\n", Options::default());
    let v = debugger.view_mut();
    let mut release = KeyEvent::from(KeyCode::F(5));
    release.kind = KeyEventKind::Release;
    assert_eq!(v.handle(release), Action::None);
    assert_eq!(
        v.handle(KeyEvent::new(KeyCode::F(5), KeyModifiers::CONTROL)),
        Action::None
    );
    for k in [
        KeyCode::Up,
        KeyCode::Down,
        KeyCode::End,
        KeyCode::PageDown,
        KeyCode::F(9),
    ] {
        assert_eq!(key(v, k), Action::None);
    }
    let b = image(v, 40, 10);
    assert!(text(&b).contains("requires 72x14"));
    assert_eq!(key(v, KeyCode::Esc), Action::Close);
    assert_eq!(
        debugger
            .run(&source, &BTreeMap::new(), |_| panic!())
            .unwrap()
            .status,
        Status::Completed
    );
    let (mut debugger, source) = make(SOURCE, Options::default());
    let mut b = Buffer::filled(
        Rect::new(0, 0, 100, 30),
        ratatui_core::buffer::Cell::new("#"),
    );
    debugger
        .run(&source, &BTreeMap::new(), |v| {
            v.render(Rect::new(3, 3, 80, 16), &mut b);
            assert_eq!(b[(0, 0)].symbol(), "#");
            assert_eq!(b[(83, 3)].symbol(), "#");
            assert_eq!(b[(3, 8)].bg, Color::Green);
            command(v, KeyCode::F(12))
        })
        .unwrap();
}
#[test]
fn configured_breakpoint_limit_and_line_wide_toggle_preserve_options() {
    let (mut debugger, _) = make(
        SOURCE,
        Options {
            breakpoints: vec![Breakpoint {
                line: 5,
                column: None,
            }],
            ..Default::default()
        },
    );
    key(debugger.view_mut(), KeyCode::F(9));
    assert!(debugger.view().breakpoints().is_empty());
    let (mut debugger, _) = make(
        SOURCE,
        Options {
            breakpoints: vec![
                Breakpoint {
                    line: 12,
                    column: None
                };
                128
            ],
            ..Default::default()
        },
    );
    key(debugger.view_mut(), KeyCode::F(9));
    assert_eq!(debugger.view().breakpoints().len(), 128);
    assert!(debugger.view().notice().contains("128"));
}

#[test]
fn executable_site_pages_and_breakpoints_stop_at_real_partial_values() {
    let source_text = format!("**free\ndcl-s N int(5);\n{}", "N+=1;\n".repeat(20));
    let (mut debugger, source) = make(
        &source_text,
        Options {
            stop_at_entry: false,
            ..Default::default()
        },
    );
    image(debugger.view_mut(), 72, 14);
    key(debugger.view_mut(), KeyCode::PageDown);
    assert_eq!(debugger.view().selected_site().unwrap().location.line, 9);
    key(debugger.view_mut(), KeyCode::PageUp);
    assert_eq!(debugger.view().selected_site().unwrap().location.line, 3);
    key(debugger.view_mut(), KeyCode::End);
    key(debugger.view_mut(), KeyCode::Down);
    assert_eq!(debugger.view().selected_site().unwrap().location.line, 22);
    key(debugger.view_mut(), KeyCode::Home);
    key(debugger.view_mut(), KeyCode::PageDown);
    key(debugger.view_mut(), KeyCode::F(9));
    let report = debugger
        .run(&source, &BTreeMap::new(), |view| {
            assert_eq!(view.snapshot().unwrap().site.location.line, 9);
            assert_eq!(view.snapshot().unwrap().globals["N"].text, "6");
            command(view, KeyCode::F(12))
        })
        .unwrap();
    assert_eq!(report.status, Status::Stopped);
    assert_eq!(report.global_variables().unwrap()["N"].text, "6");
}
