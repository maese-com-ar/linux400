use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use l400_source_tools::{Action, RpgReferences};
use ratatui_core::{buffer::Buffer, layout::Rect, style::Color, widgets::Widget};

#[path = "../../os400-tui/src/keyboard.rs"]
mod keyboard;

const SOURCE: &str = include_str!("../../rpg_frontend/examples/debug_values.rpgle");
#[test]
fn procedure_local_qualified_fields_keep_distinct_scopes_in_source_navigation() {
    let source = include_str!("../../rpg_frontend/examples/local_structures.rpgle");
    let (mut view, current) = open(source, '1');
    assert!(view.error().is_none());
    let field = view
        .entries()
        .find(|e| {
            e.symbol().is_some_and(|id| {
                id.procedure.as_deref() == Some("LINE") && id.name == "DETAIL.QTY"
            })
        })
        .unwrap()
        .clone();
    let count = view.entries().count();
    for _ in 0..count {
        if view.selected() == Some(&field) {
            break;
        }
        key(&mut view, KeyCode::Down, &current);
    }
    assert_eq!(view.selected(), Some(&field));
    key(&mut view, KeyCode::Tab, &current);
    assert!(view.entries().all(|e| e.identity == field.identity));
    assert_eq!(
        key(&mut view, KeyCode::Enter, &current),
        Action::Locate {
            row: field.position.line - 1,
            column: field.position.column - 1
        }
    );
    assert_eq!(current.join("\n"), source);
}
fn lines(source: &str) -> Vec<String> {
    source.split('\n').map(str::to_string).collect()
}
fn key(view: &mut RpgReferences, code: KeyCode, current: &[String]) -> Action {
    view.handle(KeyEvent::from(code), current)
}
fn open(source: &str, format: char) -> (RpgReferences, Vec<String>) {
    let current = lines(source);
    let mut view = RpgReferences::new(&current, "RPGLE").unwrap();
    assert_eq!(
        key(&mut view, KeyCode::Char(format), &current),
        Action::Continue
    );
    (view, current)
}
fn image(view: &mut RpgReferences, area: Rect) -> Buffer {
    let mut buffer = Buffer::empty(area);
    (&mut *view).render(area, &mut buffer);
    buffer
}
fn text(buffer: &Buffer) -> String {
    buffer
        .content
        .chunks(usize::from(buffer.area.width))
        .map(|r| r.iter().map(|c| c.symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn current_unsaved_buffer_drives_real_typed_index_without_mutating_source() {
    let edited = SOURCE.replace("N+=1", "N+=2");
    let (mut view, current) = open(&edited, '1');
    assert!(view.error().is_none());
    assert_eq!(view.entries().count(), 11);
    assert_eq!(view.selected().unwrap().symbol().unwrap().name, "N");
    assert_eq!(
        key(&mut view, KeyCode::Enter, &current),
        Action::Locate { row: 2, column: 6 }
    );
    assert_eq!(current.join("\n"), edited);
    assert_eq!(
        key(&mut view, KeyCode::Char('x'), &current),
        Action::Continue
    );
    assert_eq!(current.join("\n"), edited);
}

#[test]
fn every_source_coordinate_can_be_selected_and_located() {
    let (mut view, current) = open(SOURCE, '1');
    let expected = view
        .entries()
        .map(|e| (e.position.line - 1, e.position.column - 1))
        .collect::<Vec<_>>();
    for (row, column) in expected {
        assert_eq!(
            key(&mut view, KeyCode::Enter, &current),
            Action::Locate { row, column }
        );
        key(&mut view, KeyCode::Down, &current);
    }
}

#[test]
fn filter_toggles_exact_lexical_identity_and_preserves_selected_occurrence() {
    let (mut view, current) = open(SOURCE, '1');
    key(&mut view, KeyCode::Down, &current);
    key(&mut view, KeyCode::Down, &current);
    key(&mut view, KeyCode::Down, &current);
    key(&mut view, KeyCode::Down, &current); // N argument at 5:15
    let selected = view.selected().unwrap().clone();
    assert_eq!((selected.position.line, selected.position.column), (5, 15));
    assert_eq!(selected.kind, "ReferenceArgument");
    assert!(selected.detail.contains("COMPUTE/ARG"));
    key(&mut view, KeyCode::Tab, &current);
    assert_eq!(view.entries().count(), 3);
    assert!(view.entries().all(|e| e.identity == selected.identity));
    assert_eq!(view.selected(), Some(&selected));
    key(&mut view, KeyCode::Tab, &current);
    assert_eq!(view.entries().count(), 11);
    assert_eq!(view.selected(), Some(&selected));
}

#[test]
fn shadowed_names_are_not_combined_by_navigation_filter() {
    let source = include_str!("../../rpg_frontend/examples/typed_procedures.rpgle");
    let (mut view, current) = open(source, '1');
    while !(view
        .selected()
        .unwrap()
        .symbol()
        .unwrap()
        .procedure
        .as_deref()
        == Some("OUTER")
        && view.selected().unwrap().symbol().unwrap().name == "N")
    {
        key(&mut view, KeyCode::Down, &current);
    }
    key(&mut view, KeyCode::Tab, &current);
    assert!(view.entries().all(
        |e| e.symbol().unwrap().procedure.as_deref() == Some("OUTER")
            && e.symbol().unwrap().name == "N"
    ));
    assert!(view.entries().count() >= 2);
}

#[test]
fn source_order_paging_uses_actual_viewport_and_clamps_edges() {
    let (mut view, current) = open(SOURCE, '1');
    image(&mut view, Rect::new(0, 0, 80, 10)); // three visible rows
    let all = view.entries().cloned().collect::<Vec<_>>();
    key(&mut view, KeyCode::PageDown, &current);
    assert_eq!(view.selected(), Some(&all[3]));
    let screen = text(&image(&mut view, Rect::new(0, 0, 80, 10)));
    assert!(screen.contains("4/11"));
    assert!(screen.contains("ReferenceArgumen"));
    key(&mut view, KeyCode::End, &current);
    key(&mut view, KeyCode::Down, &current);
    key(&mut view, KeyCode::PageDown, &current);
    assert_eq!(view.selected(), all.last());
    key(&mut view, KeyCode::PageUp, &current);
    assert_eq!(view.selected(), Some(&all[7]));
    key(&mut view, KeyCode::Home, &current);
    key(&mut view, KeyCode::Up, &current);
    key(&mut view, KeyCode::PageUp, &current);
    assert_eq!(view.selected(), all.first());
}

#[test]
fn column_format_is_explicit_and_keeps_physical_positions() {
    let source = "00001  dcl-s N int(5);\n00002C                   EVAL      N = 1\n";
    let (mut wrong, current) = open(source, '1');
    assert!(wrong.error().is_some());
    assert_eq!(wrong.entries().count(), 0);
    key(&mut wrong, KeyCode::F(4), &current);
    key(&mut wrong, KeyCode::Char('2'), &current);
    assert!(wrong.error().is_none());
    let rows = wrong.entries().cloned().collect::<Vec<_>>();
    assert_eq!((rows[0].position.line, rows[0].position.column), (1, 14));
    assert_eq!((rows[1].position.line, rows[1].position.column), (2, 36));
    key(&mut wrong, KeyCode::Down, &current);
    assert_eq!(
        key(&mut wrong, KeyCode::Enter, &current),
        Action::Locate { row: 1, column: 35 }
    );
}

#[test]
fn invalid_sources_and_sql_or_file_io_in_pure_profile_produce_no_partial_rows() {
    for source in [
        "**free\ndcl-s N int(5);\nN=Unknown;",
        "**free\ndcl-s N int(5);\nexec sql SELECT 1 INTO :N;",
        include_str!("../../rpg_frontend/examples/record_mutations.rpgle"),
    ] {
        let (mut view, current) = open(source, '1');
        assert!(view.error().is_some(), "{source}");
        assert_eq!(view.entries().count(), 0);
        assert!(view.selected().is_none());
        let Action::Locate { row, column } = key(&mut view, KeyCode::Enter, &current) else {
            panic!("Expected the error location, not a partial reference listing");
        };
        assert!(row < current.len() && column <= current[row].len());
        assert!(text(&image(&mut view, Rect::new(0, 0, 80, 24))).contains("No reference listing"));
    }
}

#[test]
fn stale_snapshot_is_rejected_even_when_old_coordinate_still_fits() {
    let (mut view, mut current) = open(SOURCE, '1');
    current[2] = current[2].replace("N int", "M int");
    assert_eq!(key(&mut view, KeyCode::Enter, &current), Action::Continue);
    assert!(view.error().unwrap().contains("Buffer changed"));
    assert_eq!(view.entries().count(), 0);
}

#[test]
fn missing_rows_and_utf8_replacement_cannot_return_stale_locations() {
    for current in [vec![], lines("**free\néééééééééééé")] {
        let (mut view, _) = open(SOURCE, '1');
        assert_eq!(key(&mut view, KeyCode::Enter, &current), Action::Continue);
        assert!(view.error().is_some());
    }
}

#[test]
fn format_choice_does_not_execute_an_implicit_default_or_accept_control_keys() {
    let current = lines(SOURCE);
    let mut view = RpgReferences::new(&current, "rpgle").unwrap();
    key(&mut view, KeyCode::Enter, &current);
    view.handle(
        KeyEvent::new(KeyCode::Char('1'), KeyModifiers::CONTROL),
        &current,
    );
    assert_eq!(view.entries().count(), 0);
    assert!(text(&image(&mut view, Rect::new(0, 0, 80, 24))).contains("Choose format"));
    key(&mut view, KeyCode::Char('1'), &current);
    assert_eq!(view.entries().count(), 11);
    key(&mut view, KeyCode::F(4), &current);
    assert_eq!(view.entries().count(), 0);
}

#[test]
fn cancel_is_available_in_choice_error_and_listing_without_changing_source() {
    for code in [KeyCode::F(3), KeyCode::F(12), KeyCode::Esc] {
        let current = lines(SOURCE);
        let mut choose = RpgReferences::new(&current, "RPGLE").unwrap();
        assert_eq!(key(&mut choose, code, &current), Action::Cancel);
        let (mut listing, current) = open(SOURCE, '1');
        assert_eq!(key(&mut listing, code, &current), Action::Cancel);
        let (mut error, bad) = open("**free\ninvalid;", '1');
        assert_eq!(key(&mut error, code, &bad), Action::Cancel);
        assert_eq!(current.join("\n"), SOURCE);
    }
}

#[test]
fn second_bank_mapping_and_releases_preserve_seu_shortcut_and_selection() {
    let translated =
        keyboard::translate(KeyEvent::new(KeyCode::F(9), KeyModifiers::SHIFT)).unwrap();
    assert_eq!(translated.code, KeyCode::F(21));
    let (mut view, current) = open(SOURCE, '1');
    let initial = view.selected().unwrap().clone();
    let mut release = KeyEvent::from(KeyCode::Down);
    release.kind = KeyEventKind::Release;
    view.handle(release, &current);
    assert_eq!(view.selected(), Some(&initial));
}

#[test]
fn language_and_total_utf8_byte_limits_are_checked_before_snapshot_allocation() {
    for kind in ["RPG", "CBL", "CLP", ""] {
        assert!(RpgReferences::new(&lines(SOURCE), kind).is_err());
    }
    assert!(RpgReferences::new(&["é".repeat(32768)], "RPGLE").is_ok());
    assert!(RpgReferences::new(&["é".repeat(32769)], "RPGLE").is_err());
    assert!(RpgReferences::new(&["x".repeat(65535), String::new()], "RPGLE").is_ok());
    assert!(RpgReferences::new(&["x".repeat(65536), String::new()], "RPGLE").is_err());
    assert!(RpgReferences::new(&vec![String::new(); 65538], "RPGLE").is_err());
}

#[test]
fn empty_typed_program_has_no_phantom_selection_or_navigation() {
    let (mut view, current) = open("**free\n", '1');
    assert!(view.error().is_none());
    for code in [
        KeyCode::Up,
        KeyCode::Down,
        KeyCode::Tab,
        KeyCode::Home,
        KeyCode::End,
        KeyCode::PageDown,
        KeyCode::Enter,
    ] {
        assert_eq!(key(&mut view, code, &current), Action::Continue);
    }
    let screen = text(&image(&mut view, Rect::new(0, 0, 80, 24)));
    assert!(screen.contains("0/0"));
    assert!(screen.contains("No declared symbols"));
}

#[test]
fn actual_ratatui_widget_paints_selection_and_clips_to_owned_viewport() {
    let (mut view, _) = open(SOURCE, '1');
    let whole = Rect::new(3, 4, 100, 30);
    let mut buffer = Buffer::filled(whole, ratatui_core::buffer::Cell::new("#"));
    let area = Rect::new(5, 6, 80, 12);
    (&mut view).render(area, &mut buffer);
    assert_eq!(buffer[(3, 4)].symbol(), "#");
    assert_eq!(buffer[(85, 6)].symbol(), "#");
    assert_eq!(buffer[(5, 11)].bg, Color::Green);
    assert!(text(&buffer).contains("current buffer"));
    assert!(text(&buffer).contains("*GLOBAL/N"));
    assert!(text(&buffer).contains("Enter=Locate"));
    (&mut view).render(Rect::new(500, 500, 0, 0), &mut buffer);
    assert_eq!(buffer[(3, 4)].symbol(), "#");
}

#[test]
fn tiny_or_partly_external_viewport_reports_size_without_panicking() {
    let (mut view, _) = open(SOURCE, '1');
    for area in [
        Rect::new(0, 0, 1, 1),
        Rect::new(0, 0, 39, 9),
        Rect::new(10, 8, 100, 100),
    ] {
        let mut buffer = Buffer::empty(Rect::new(0, 0, 40, 10));
        (&mut view).render(area, &mut buffer);
        assert!(buffer.content.len() == 400);
    }
}

#[test]
fn failure_diagnostic_is_printable_and_help_distinguishes_build_references() {
    let (mut view, _) = open("**free\ndcl-s N int(5);\nN=\u{1b};", '1');
    let output = text(&image(&mut view, Rect::new(0, 0, 80, 24)));
    assert!(!output.contains('\u{1b}'));
    let help = view.help().join("\n");
    assert!(help.contains("unsaved"));
    assert!(help.contains("F7"));
    assert!(help.contains("3=RPG SQL"));
    assert!(help.contains("wrong profiles fail without partial rows"));
}

#[test]
fn real_frontend_failure_can_be_located_without_a_reference_listing_or_save() {
    let (mut view, current) = open("**free\ndcl-s Qty int(5);\nQty=;\n", '1');
    assert!(view.error().unwrap().contains("line 3, column 5"));
    assert_eq!(view.entries().count(), 0);
    assert!(text(&image(&mut view, Rect::new(0, 0, 80, 16))).contains("Enter locates the error"));
    assert_eq!(
        key(&mut view, KeyCode::Enter, &current),
        Action::Locate { row: 2, column: 4 }
    );
    assert_eq!(key(&mut view, KeyCode::F(12), &current), Action::Cancel);
    assert_eq!(current[2], "Qty=;");
}

#[test]
fn stale_diagnostic_cannot_jump_or_revive_until_analysis_is_reopened() {
    let (mut view, original) = open("**free\ndcl-s Qty int(5);\nQty=;\n", '1');
    let mut edited = original.clone();
    edited[1] = edited[1].replace("Qty", "New"); // Same byte length.
    assert_eq!(key(&mut view, KeyCode::Enter, &edited), Action::Continue);
    assert!(view.error().unwrap().contains("Buffer changed"));
    assert_eq!(key(&mut view, KeyCode::Enter, &original), Action::Continue);
    assert!(!text(&image(&mut view, Rect::new(0, 0, 80, 16))).contains("Enter locates the error"));
    key(&mut view, KeyCode::F(4), &original);
    key(&mut view, KeyCode::Char('1'), &original);
    assert_eq!(
        key(&mut view, KeyCode::Enter, &original),
        Action::Locate { row: 2, column: 4 }
    );
}

#[test]
fn error_columns_on_tabs_or_unicode_are_line_only_and_column_profile_is_physical() {
    for source in [
        "**free\ndcl-s N int(5);\n\tN=;\n",
        "**free\ndcl-s N int(5);\nN=é;\n",
    ] {
        let (mut view, current) = open(source, '1');
        assert!(view.error().is_some());
        assert_eq!(
            key(&mut view, KeyCode::Enter, &current),
            Action::Locate { row: 2, column: 0 }
        );
    }
    let source = "00001  dcl-s N int(5);\n00002C                   EVAL      N=\n";
    let d = l400_rpg_frontend::Program::compile_fixed(source).unwrap_err();
    let (mut view, current) = open(source, '2');
    assert_eq!(
        key(&mut view, KeyCode::Enter, &current),
        Action::Locate {
            row: d.line - 1,
            column: d.column - 1
        }
    );
    let mut release = KeyEvent::from(KeyCode::Enter);
    release.kind = KeyEventKind::Release;
    assert_eq!(view.handle(release, &current), Action::Continue);
}

#[test]
fn same_frame_widget_contract_as_seu_draws_and_locates_without_a_terminal() {
    use ratatui_core::{backend::TestBackend, terminal::Terminal};
    let (mut view, current) = open(SOURCE, '1');
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal
        .draw(|frame| frame.render_widget(&mut view, frame.area()))
        .unwrap();
    assert!(text(terminal.backend().buffer()).contains("*GLOBAL/N"));
    key(&mut view, KeyCode::Tab, &current);
    key(&mut view, KeyCode::Down, &current);
    terminal
        .draw(|frame| frame.render_widget(&mut view, frame.area()))
        .unwrap();
    let rendered = text(terminal.backend().buffer());
    assert!(rendered.contains("2/3"));
    assert!(rendered.contains("COMPUTE/ARG"));
    assert_eq!(
        key(&mut view, KeyCode::Enter, &current),
        Action::Locate { row: 4, column: 14 }
    );
    println!(
        "headless Frame: selected *GLOBAL/N ReferenceArgument at 5:15 -> COMPUTE/ARG; locate row=4 column=14"
    );
}
