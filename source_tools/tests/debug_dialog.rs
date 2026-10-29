use crossterm::event::{KeyCode as K, KeyEvent, KeyEventKind, KeyModifiers};
use l400_rpg_frontend::debug::{Reason, Status};
use l400_source_tools::debugger::{
    Phase,
    dialog::{self, Outcome, Panel, Request},
};
use ratatui_core::{buffer::Buffer, layout::Rect, widgets::Widget};
use std::collections::VecDeque;
const SOURCE: &str = "**free\ndcl-s N int(5) inz(1);\nN += 1;\nN += 2;\nN += 4;\n";
fn request(source: &str) -> Request {
    Request::new(
        &source.split('\n').map(str::to_string).collect::<Vec<_>>(),
        "RPGLE",
    )
    .unwrap()
}
fn key(k: K) -> Option<KeyEvent> {
    Some(KeyEvent::from(k))
}
fn text(b: &Buffer) -> String {
    b.content.iter().map(|c| c.symbol()).collect()
}
#[test]
fn capture_is_bounded_typed_nul_free_and_owns_unsaved_source() {
    let mut lines = vec!["**free".into(), "dcl-s N int(5) inz(1);".into()];
    let r = Request::new(&lines, "rpgle").unwrap();
    lines[1] = "changed".into();
    assert_eq!(r.lines()[1], "dcl-s N int(5) inz(1);");
    for kind in ["SQLRPGLE", "CLP", "", "RPGLE "] {
        assert!(Request::new(&lines, kind).is_err());
    }
    assert!(Request::new(&["\0".into()], "RPGLE").is_err());
    assert!(Request::new(&["x".repeat(65536), "".into()], "RPGLE").is_err());
}
#[test]
fn explicit_format_selection_does_not_start_or_save_anything() {
    let mut ready = false;
    let out = dialog::run(request(SOURCE), |panel| match panel {
        Panel::Format { .. } => Ok(key(K::F(9))),
        Panel::Debugger(view) => {
            ready = true;
            assert_eq!(view.phase(), Phase::Ready);
            assert!(view.snapshot().is_none());
            assert!(view.final_values().is_empty());
            Ok(key(K::F(12)))
        }
        Panel::Help(_) => panic!("unrequested help"),
    })
    .unwrap();
    assert!(ready);
    assert_eq!(out, Outcome::Cancelled);
}
#[test]
fn breakpoints_steps_and_continue_execute_once_and_never_replay_after_finish() {
    let mut keys = VecDeque::from([
        K::F(9),
        K::Down,
        K::F(9),
        K::F(5),
        K::F(5),
        K::F(11),
        K::F(5),
        K::F(5),
        K::F(12),
    ]);
    let mut stops = vec![];
    let mut final_n = vec![];
    let out = dialog::run(request(SOURCE), |panel| {
        if let Panel::Debugger(view) = panel {
            match view.phase() {
                Phase::Paused => {
                    let stop = view.snapshot().unwrap();
                    stops.push((stop.site.location.line, stop.reason));
                }
                Phase::Finished => {
                    assert_eq!(view.status(), Some(&Status::Completed));
                    final_n.push(view.final_values()["N"].text.clone());
                }
                Phase::Ready => {}
            }
        }
        Ok(keys.pop_front().and_then(key))
    })
    .unwrap();
    assert!(keys.is_empty());
    assert_eq!(out, Outcome::Completed);
    assert_eq!(stops.iter().map(|x| x.0).collect::<Vec<_>>(), [3, 4, 5]);
    assert_eq!(stops[1].1, Reason::Breakpoint);
    assert_eq!(final_n, ["8", "8"]);
}
#[test]
fn stop_is_cooperative_and_preserves_partial_inspection_without_later_instructions() {
    let mut stopped = false;
    let out = dialog::run(request(SOURCE), |panel| {
        Ok(match panel {
            Panel::Format { .. } => key(K::F(9)),
            Panel::Debugger(view) => match view.phase() {
                Phase::Ready => key(K::F(5)),
                Phase::Paused => key(K::F(12)),
                Phase::Finished => {
                    stopped = true;
                    assert_eq!(view.status(), Some(&Status::Stopped));
                    assert_eq!(view.final_values()["N"].text, "1");
                    key(K::F(12))
                }
            },
            Panel::Help(_) => panic!(),
        })
    })
    .unwrap();
    assert!(stopped);
    assert_eq!(out, Outcome::Stopped);
}
#[test]
fn eof_before_start_cancels_and_eof_while_paused_stops_without_continue() {
    assert_eq!(
        dialog::run(request(SOURCE), |_| Ok(None)).unwrap(),
        Outcome::Cancelled
    );
    let mut calls = 0;
    let out = dialog::run(request(SOURCE), |panel| {
        calls += 1;
        Ok(match panel {
            Panel::Format { .. } => key(K::F(9)),
            Panel::Debugger(view) if view.phase() == Phase::Ready => key(K::F(5)),
            Panel::Debugger(view) => {
                assert_eq!(view.phase(), Phase::Paused);
                None
            }
            _ => panic!(),
        })
    })
    .unwrap();
    assert_eq!(out, Outcome::Stopped);
    assert_eq!(calls, 3);
}
#[test]
fn ui_error_while_paused_stops_then_preserves_the_error() {
    let mut paused = 0;
    let error = dialog::run(request(SOURCE), |panel| match panel {
        Panel::Format { .. } => Ok(key(K::F(9))),
        Panel::Debugger(view) if view.phase() == Phase::Ready => Ok(key(K::F(5))),
        Panel::Debugger(view) => {
            paused += 1;
            assert_eq!(view.snapshot().unwrap().globals["N"].text, "1");
            Err("synthetic input error".into())
        }
        _ => panic!(),
    })
    .unwrap_err();
    assert_eq!(paused, 1);
    assert!(error.contains("stopped"));
    assert!(error.contains("synthetic input error"));
}
#[test]
fn help_and_inspection_do_not_resume_the_paused_interpreter() {
    let mut keys = VecDeque::from([K::F(9), K::F(5), K::F(1), K::Enter, K::F(12), K::F(12)]);
    let mut before = vec![];
    let mut help = 0;
    let out = dialog::run(request(SOURCE), |panel| {
        match panel {
            Panel::Debugger(view) if view.phase() == Phase::Paused => {
                before.push(view.snapshot().unwrap().globals["N"].text.clone())
            }
            Panel::Help(lines) => {
                help += 1;
                assert!(lines.iter().any(|s| s.contains("one explicit interpreter")));
            }
            _ => {}
        }
        Ok(keys.pop_front().and_then(key))
    })
    .unwrap();
    assert_eq!(help, 1);
    assert_eq!(before, ["1", "1"]);
    assert_eq!(out, Outcome::Stopped);
}
#[test]
fn invalid_source_or_profile_stays_in_setup_without_partial_execution() {
    let mut keys = VecDeque::from([K::F(10), K::F(9), K::F(12)]);
    let mut rejected = 0;
    let mut ready = false;
    let out = dialog::run(request(SOURCE), |panel| {
        match panel {
            Panel::Format { notice } => {
                if !notice.is_empty() {
                    rejected += 1;
                }
            }
            Panel::Debugger(view) => {
                ready = true;
                assert_eq!(view.phase(), Phase::Ready);
            }
            _ => panic!(),
        }
        Ok(keys.pop_front().and_then(key))
    })
    .unwrap();
    assert_eq!(rejected, 1);
    assert!(ready);
    assert_eq!(out, Outcome::Cancelled);
    for source in [
        "**free\nexec sql commit;\n",
        "**free\ndcl-f Orders keyed;\n",
        "**free\ncallp Missing();\n",
    ] {
        let mut events = 0;
        assert_eq!(
            dialog::run(request(source), |panel| {
                events += 1;
                match panel {
                    Panel::Format { notice } => Ok(if notice.is_empty() {
                        key(K::F(9))
                    } else {
                        key(K::F(12))
                    }),
                    _ => panic!("outside pure subset must not open a ready run"),
                }
            })
            .unwrap(),
            Outcome::Cancelled
        );
        assert_eq!(events, 2);
    }
}
#[test]
fn runtime_failure_remains_failed_and_cannot_be_restarted_from_finished_view() {
    let source = "**free\ndcl-s N int(5) inz(1);\nN += 32767;\n";
    let mut finished = 0;
    let out = dialog::run(request(source), |panel| {
        Ok(match panel {
            Panel::Format { .. } => key(K::F(9)),
            Panel::Debugger(view) => match view.phase() {
                Phase::Ready | Phase::Paused => key(K::F(5)),
                Phase::Finished => {
                    finished += 1;
                    assert_eq!(view.final_values()["N"].text, "1");
                    if finished == 1 {
                        key(K::F(5))
                    } else {
                        key(K::F(12))
                    }
                }
            },
            _ => panic!(),
        })
    })
    .unwrap();
    assert_eq!(finished, 2);
    assert!(matches!(out,Outcome::Failed(s) if s.contains("line 3")));
}
#[test]
fn released_or_modified_format_keys_do_not_start_a_run_and_panels_render_at_both_sizes() {
    let mut release = KeyEvent::from(K::F(9));
    release.kind = KeyEventKind::Release;
    let mut keys = VecDeque::from([
        Some(release),
        Some(KeyEvent::new(K::F(9), KeyModifiers::CONTROL)),
        key(K::F(1)),
        key(K::Enter),
        key(K::F(12)),
    ]);
    let mut help = 0;
    let out = dialog::run(request(SOURCE), |panel| {
        if matches!(&panel, Panel::Help(_)) {
            help += 1;
        }
        for (w, h) in [(80, 24), (132, 27)] {
            let mut buffer = Buffer::empty(Rect::new(0, 0, w, h));
            match &panel {
                Panel::Format { notice } => {
                    Panel::Format { notice }.render(buffer.area, &mut buffer)
                }
                Panel::Help(lines) => Panel::Help(lines).render(buffer.area, &mut buffer),
                _ => panic!("no run should start"),
            }
            let screen = text(&buffer);
            assert!(screen.contains("Local RPG"));
        }
        Ok(keys.pop_front().flatten())
    })
    .unwrap();
    assert_eq!(help, 1);
    assert_eq!(out, Outcome::Cancelled);
}

#[test]
fn column_profile_runs_the_existing_frontend_once_with_physical_locations() {
    let source = include_str!("../../rpg_frontend/native_example/fixtures/column_control.rpgle");
    let mut lines = vec![];
    let mut final_n = None;
    let out = dialog::run(request(source), |panel| {
        Ok(match panel {
            Panel::Format { .. } => key(K::F(10)),
            Panel::Debugger(view) => match view.phase() {
                Phase::Ready => key(K::F(5)),
                Phase::Paused => {
                    lines.push(view.snapshot().unwrap().site.location.line);
                    key(K::F(5))
                }
                Phase::Finished => {
                    final_n = Some(view.final_values()["N"].text.clone());
                    key(K::F(12))
                }
            },
            _ => panic!(),
        })
    })
    .unwrap();
    assert_eq!(out, Outcome::Completed);
    assert_eq!(final_n.as_deref(), Some("6"));
    assert_eq!(lines, [6]);
}

#[test]
fn caller_renders_actual_dialog_views_through_the_same_run_at_both_sizes() {
    let mut keys = VecDeque::from([K::F(9), K::F(5), K::F(11), K::F(5), K::F(12)]);
    let mut frames = 0;
    let out = dialog::run(request(SOURCE), |panel| {
        match panel {
            Panel::Format { notice } => {
                let mut buffer = Buffer::empty(Rect::new(0, 0, 80, 24));
                Panel::Format { notice }.render(buffer.area, &mut buffer);
                assert!(text(&buffer).contains("F9=FREE"));
            }
            Panel::Debugger(view) => {
                let phase = match view.phase() {
                    Phase::Ready => "Ready",
                    Phase::Paused => "Paused",
                    Phase::Finished => "Completed",
                };
                for (w, h) in [(80, 24), (132, 27)] {
                    let mut buffer = Buffer::empty(Rect::new(0, 0, w, h));
                    Panel::Debugger(view).render(buffer.area, &mut buffer);
                    let screen = text(&buffer);
                    assert!(screen.contains("RPG debugger"));
                    assert!(screen.contains(phase));
                    frames += 1;
                }
            }
            Panel::Help(_) => panic!(),
        }
        Ok(keys.pop_front().and_then(key))
    })
    .unwrap();
    assert_eq!(out, Outcome::Completed);
    assert_eq!(frames, 8);
}

#[test]
fn setup_and_help_clip_to_the_buffer_after_a_viewport_resize() {
    let help = vec!["Help text\u{1b} must stay inside the viewport".into()];
    for is_help in [false, true] {
        let whole = Rect::new(3, 4, 80, 24);
        let mut buffer = Buffer::filled(whole, ratatui_core::buffer::Cell::new("#"));
        let requested = Rect::new(60, 20, 80, 24);
        let clipped = requested.intersection(whole);
        let panel = if is_help {
            Panel::Help(&help)
        } else {
            Panel::Format { notice: "notice" }
        };
        panel.render(requested, &mut buffer);
        assert!(text(&buffer).contains("Local RPG"));
        assert!(!text(&buffer).contains('\u{1b}'));
        for y in whole.y..whole.bottom() {
            for x in whole.x..whole.right() {
                if !clipped.contains((x, y).into()) {
                    assert_eq!(buffer[(x, y)].symbol(), "#");
                }
            }
        }
    }
}

#[test]
fn setup_and_help_ignore_disjoint_and_empty_viewports() {
    let help = vec!["help".into()];
    for requested in [Rect::new(500, 500, 80, 24), Rect::new(4, 5, 0, 0)] {
        for is_help in [false, true] {
            let mut buffer = Buffer::filled(
                Rect::new(3, 4, 80, 24),
                ratatui_core::buffer::Cell::new("#"),
            );
            let before = buffer.clone();
            let panel = if is_help {
                Panel::Help(&help)
            } else {
                Panel::Format { notice: "notice" }
            };
            panel.render(requested, &mut buffer);
            assert_eq!(buffer, before);
        }
    }
}
