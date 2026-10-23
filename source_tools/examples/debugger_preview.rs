//! Actual cooperative interpreter plus headless Frame. No terminal or installed runtime.
use crossterm::event::{KeyCode, KeyEvent};
use l400_rpg_frontend::debug::{Options, Status};
use l400_source_tools::debugger::{Action, Debugger, Pane, Profile, View};
use ratatui_core::{backend::TestBackend, terminal::Terminal};
use std::collections::BTreeMap;
fn pane(view: &mut View, target: Pane) {
    for _ in 0..4 {
        if view.pane() == target {
            return;
        }
        view.handle(KeyEvent::from(KeyCode::Tab));
    }
    unreachable!()
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = include_str!("../../rpg_frontend/examples/debug_values.rpgle")
        .split('\n')
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let mut debugger = Debugger::new(&source, "RPGLE", Profile::Free, Options::default())?;
    debugger.view_mut().handle(KeyEvent::from(KeyCode::End));
    debugger.view_mut().handle(KeyEvent::from(KeyCode::Up));
    debugger.view_mut().handle(KeyEvent::from(KeyCode::F(9)));
    assert_eq!(debugger.view().breakpoints()[0].line, 12);
    assert_eq!(
        debugger.view_mut().handle(KeyEvent::from(KeyCode::F(5))),
        Action::Start
    );
    let mut terminal = Terminal::new(TestBackend::new(80, 16))?;
    let mut stops = vec![];
    let report = debugger.run(&source, &BTreeMap::new(), |view| {
        let stop = view.snapshot().unwrap();
        let line = stop.site.location.line;
        stops.push(line);
        let key = match line {
            5 => KeyCode::F(11),
            12 => {
                assert_eq!(stop.stack.len(), 2);
                assert!(stop.variables["ARG"].aliases.contains(&"N".into()));
                let price = stop.variables.keys().position(|n| n == "PRICE").unwrap();
                pane(view, Pane::Visible);
                view.handle(KeyEvent::from(KeyCode::Home));
                for _ in 0..price {
                    view.handle(KeyEvent::from(KeyCode::Down));
                }
                terminal
                    .draw(|f| f.render_widget(&mut *view, f.area()))
                    .unwrap();
                for row in terminal.backend().buffer().content.chunks(80) {
                    println!(
                        "{}",
                        row.iter()
                            .map(|c| c.symbol())
                            .collect::<String>()
                            .trim_end()
                    );
                }
                KeyCode::F(10)
            }
            13 => KeyCode::F(6),
            _ => KeyCode::F(5),
        };
        let Action::Command(command) = view.handle(KeyEvent::from(key)) else {
            panic!("Expected debugger command")
        };
        command
    })?;
    assert_eq!(stops, [5, 12, 13, 6]);
    assert_eq!(report.status, Status::Completed);
    assert_eq!(report.globals.text("N")?, "3");
    assert_eq!(report.globals.text("TOTAL")?, "9007199254740992.05");
    assert!(debugger.view().snapshot().is_none());
    assert_eq!(
        debugger.view_mut().handle(KeyEvent::from(KeyCode::F(11))),
        Action::None
    );
    println!(
        "PASS: real interpreter step/next/out/continue, stops5/12/13/6; N3, TOTAL9007199254740992.05; no active snapshot after Completed; component only"
    );
    Ok(())
}
