use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use l400_dspf::{DisplayPlan, Event, Frame, ScreenSize, Session, Values};
use l400_dspf_tui::{Palette, paint, translate_key};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier},
};

fn field(name: &str, usage: u8, line: usize, column: usize) -> String {
    let mut b = vec![b' '; 44];
    b[5] = b'A';
    b[18..18 + name.len()].copy_from_slice(name.as_bytes());
    b[29..34].copy_from_slice(b"    8");
    b[34] = b'A';
    b[37] = usage;
    b[38..41].copy_from_slice(format!("{line:>3}").as_bytes());
    b[41..44].copy_from_slice(format!("{column:>3}").as_bytes());
    String::from_utf8(b).unwrap()
}
fn image(size: (usize, usize), closed: bool) -> Frame {
    let source = [
        "     A          R FORM".into(),
        field("TITLE", b'O', 1, 1),
        field("NAME", b'B', 3, 5),
    ]
    .join("\n");
    let definition = l400_dspf::parse(&source).unwrap();
    let plan = DisplayPlan {
        size: ScreenSize::new(size.0, size.1).unwrap(),
        format: "FORM".into(),
        subfile: None,
    };
    let mut session = Session::new(
        &definition,
        plan,
        Values::from([
            ("TITLE".into(), "Title".into()),
            ("NAME".into(), "AB".into()),
        ]),
        vec![],
    )
    .unwrap();
    if closed {
        session.event(Event::Function(12)).unwrap();
    }
    session.render()
}
fn buffer() -> Buffer {
    let mut buffer = Buffer::empty(Rect::new(0, 0, 160, 40));
    for cell in &mut buffer.content {
        cell.set_char('#').set_fg(Color::Magenta);
    }
    buffer
}

#[test]
fn releases_and_action_repeats_do_not_dispatch_another_submission_or_close() {
    for code in [KeyCode::Enter, KeyCode::F(1), KeyCode::F(3), KeyCode::F(12)] {
        let mut key = KeyEvent::from(code);
        key.kind = KeyEventKind::Release;
        assert_eq!(translate_key(key).unwrap(), None);
        key.kind = KeyEventKind::Repeat;
        assert_eq!(translate_key(key).unwrap(), None);
        key.kind = KeyEventKind::Press;
        assert!(translate_key(key).unwrap().is_some());
    }
    let mut key = KeyEvent::from(KeyCode::Char('x'));
    key.kind = KeyEventKind::Repeat;
    assert_eq!(translate_key(key).unwrap(), Some(Event::Character('x')));
    key.code = KeyCode::PageDown;
    assert_eq!(translate_key(key).unwrap(), Some(Event::PageDown));
}

#[test]
fn both_shift_tab_encodings_use_existing_field_navigation() {
    for code in [KeyCode::Tab, KeyCode::BackTab] {
        assert_eq!(
            translate_key(KeyEvent::new(code, KeyModifiers::SHIFT)).unwrap(),
            Some(Event::BackTab)
        );
    }
    assert_eq!(
        translate_key(KeyEvent::new(KeyCode::Char('A'), KeyModifiers::SHIFT)).unwrap(),
        Some(Event::Character('A'))
    );
}

#[test]
fn unsupported_modifiers_remain_errors_and_second_bank_is_translated() {
    for modifiers in [
        KeyModifiers::ALT,
        KeyModifiers::CONTROL,
        KeyModifiers::SUPER,
        KeyModifiers::CONTROL | KeyModifiers::SHIFT,
    ] {
        assert!(translate_key(KeyEvent::new(KeyCode::Char('a'), modifiers)).is_err());
        assert!(translate_key(KeyEvent::new(KeyCode::F(3), modifiers)).is_err());
    }
    for code in [KeyCode::F(1), KeyCode::F(3), KeyCode::F(12)] {
        let KeyCode::F(number) = code else {
            unreachable!()
        };
        assert_eq!(
            translate_key(KeyEvent::new(code, KeyModifiers::SHIFT)).unwrap(),
            Some(Event::Function(number + 12))
        );
    }
}

#[test]
fn field_edits_stay_distinct_from_text_and_submissions() {
    for (code, modifiers, action) in [
        (KeyCode::Left, KeyModifiers::NONE, Event::Left),
        (KeyCode::Right, KeyModifiers::NONE, Event::Right),
        (KeyCode::Delete, KeyModifiers::NONE, Event::Delete),
        (KeyCode::Insert, KeyModifiers::NONE, Event::Insert),
        (KeyCode::Char('k'), KeyModifiers::CONTROL, Event::FieldExit),
        (KeyCode::Char('r'), KeyModifiers::CONTROL, Event::Reset),
        (KeyCode::Char('e'), KeyModifiers::CONTROL, Event::EraseEnd),
        (KeyCode::Char('x'), KeyModifiers::CONTROL, Event::FieldPlus),
        (KeyCode::Char('m'), KeyModifiers::ALT, Event::FieldMinus),
    ] {
        let mut key = KeyEvent::new(code, modifiers);
        assert_eq!(translate_key(key).unwrap(), Some(action));
        key.kind = KeyEventKind::Release;
        assert_eq!(translate_key(key).unwrap(), None);
        if matches!(code, KeyCode::Insert | KeyCode::Char(_)) {
            key.kind = KeyEventKind::Repeat;
            assert_eq!(translate_key(key).unwrap(), None);
        }
    }
}

#[test]
fn unsupported_editor_keys_and_control_characters_are_not_reinterpreted() {
    for code in [
        KeyCode::Esc,
        KeyCode::PrintScreen,
        KeyCode::F(25),
        KeyCode::Char('\n'),
        KeyCode::Char('\0'),
        KeyCode::Char('é'),
    ] {
        assert!(translate_key(KeyEvent::from(code)).is_err());
    }
    assert_eq!(
        translate_key(KeyEvent::from(KeyCode::Char(' '))).unwrap(),
        Some(Event::Character(' '))
    );
}

#[test]
fn all_function_keys_translate_and_repeat_release_do_not_dispatch() {
    for number in 1..=24 {
        let press = KeyEvent::from(KeyCode::F(number));
        assert_eq!(translate_key(press).unwrap(), Some(Event::Function(number)));
        for kind in [KeyEventKind::Repeat, KeyEventKind::Release] {
            let mut key = press;
            key.kind = kind;
            assert_eq!(translate_key(key).unwrap(), None);
        }
    }
    for number in 1..=12 {
        assert_eq!(
            translate_key(KeyEvent::new(KeyCode::F(number), KeyModifiers::SHIFT)).unwrap(),
            Some(Event::Function(number + 12))
        );
    }
    assert!(translate_key(KeyEvent::from(KeyCode::F(0))).is_err());
}

#[test]
fn full_image_and_cursor_are_translated_to_the_viewport_without_touching_neighbors() {
    let frame = image((24, 80), false);
    let mut buffer = buffer();
    let area = Rect::new(5, 3, 90, 30);
    let cursor = paint(&frame, area, &mut buffer, Palette::default()).unwrap();
    assert_eq!(cursor, Some((11, 5))); // DSPF (3,7), one based, plus viewport origin.
    for (line, text) in frame.lines.iter().enumerate() {
        for (column, byte) in text.bytes().enumerate() {
            assert_eq!(
                buffer[(5 + column as u16, 3 + line as u16)].symbol(),
                char::from(byte).to_string()
            );
        }
    }
    assert_eq!(buffer[(0, 0)].symbol(), "#");
    assert_eq!(buffer[(95, 33)].symbol(), "#");
    assert_eq!(buffer[(94, 32)].symbol(), " ");
    assert_eq!(buffer[(94, 32)].fg, Color::Green);
    assert_eq!(buffer[(5, 3)].fg, Color::Green); // Output region.
    assert_eq!(buffer[(9, 5)].fg, Color::Black);
    assert_eq!(buffer[(9, 5)].bg, Color::Green); // Focus.
}

#[test]
fn complete_132_column_image_preserves_the_last_cell_and_trailing_spaces() {
    let mut frame = image((27, 132), false);
    frame.lines[26].replace_range(131..132, "Z");
    let mut buffer = buffer();
    paint(
        &frame,
        Rect::new(2, 1, 132, 27),
        &mut buffer,
        Palette::default(),
    )
    .unwrap();
    assert_eq!(buffer[(133, 27)].symbol(), "Z");
    assert_eq!(buffer[(132, 27)].symbol(), " ");
    assert_eq!(buffer[(134, 27)].symbol(), "#");
}

#[test]
fn repaint_clears_old_errors_focus_styles_and_extra_margin_cells() {
    let mut frame = image((24, 80), false);
    let mut buffer = buffer();
    let area = Rect::new(0, 0, 100, 30);
    frame.regions[1].invalid = true;
    paint(&frame, area, &mut buffer, Palette::default()).unwrap();
    assert_eq!(buffer[(4, 2)].fg, Color::White);
    assert_eq!(buffer[(4, 2)].bg, Color::Red);
    frame.regions[1].invalid = false;
    frame.regions[1].focused = false;
    frame.cursor = None;
    paint(&frame, area, &mut buffer, Palette::default()).unwrap();
    assert_eq!(buffer[(4, 2)].fg, Color::Cyan);
    assert_eq!(buffer[(4, 2)].bg, Color::Black);
    assert!(buffer[(4, 2)].modifier.contains(Modifier::UNDERLINED));
    assert_eq!(buffer[(99, 29)].symbol(), " ");
    assert_eq!(buffer[(100, 29)].symbol(), "#");
}

#[test]
fn closed_form_never_requests_a_cursor_or_active_focus_style() {
    let frame = image((24, 80), true);
    let mut buffer = buffer();
    assert_eq!(
        paint(
            &frame,
            Rect::new(0, 0, 80, 24),
            &mut buffer,
            Palette::default()
        )
        .unwrap(),
        None
    );
    assert_eq!(buffer[(4, 2)].fg, Color::Cyan);
    assert_eq!(buffer[(4, 2)].bg, Color::Black);
}

#[test]
fn small_or_outside_viewport_returns_error_before_any_buffer_change() {
    let frame = image((24, 80), false);
    for area in [
        Rect::new(0, 0, 79, 24),
        Rect::new(0, 0, 80, 23),
        Rect::new(100, 0, 80, 24),
        Rect::new(0, 30, 80, 24),
        Rect::new(u16::MAX - 10, 0, 80, 24),
    ] {
        let mut buffer = buffer();
        let before = buffer.clone();
        assert!(paint(&frame, area, &mut buffer, Palette::default()).is_err());
        assert_eq!(buffer, before);
    }
}

#[test]
fn viewport_coordinates_can_be_relative_to_a_nonzero_buffer_origin() {
    let frame = image((24, 80), false);
    let mut buffer = Buffer::empty(Rect::new(10, 20, 100, 30));
    assert_eq!(
        paint(
            &frame,
            Rect::new(12, 22, 80, 24),
            &mut buffer,
            Palette::default()
        )
        .unwrap(),
        Some((18, 24))
    );
    let before = buffer.clone();
    assert!(
        paint(
            &frame,
            Rect::new(9, 22, 80, 24),
            &mut buffer,
            Palette::default()
        )
        .is_err()
    );
    assert_eq!(buffer, before);
}

#[test]
fn malformed_public_frames_and_buffers_return_errors_without_partial_paint() {
    let original = image((24, 80), false);
    let mut cases = vec![];
    let mut f = original.clone();
    f.lines.pop();
    cases.push(f);
    let mut f = original.clone();
    f.lines[0].pop();
    cases.push(f);
    let mut f = original.clone();
    f.lines[0].replace_range(0..1, "\x1b");
    cases.push(f);
    let mut f = original.clone();
    f.lines[0].replace_range(0..2, "é");
    cases.push(f);
    for (line, column, width) in [
        (0, 1, 1),
        (25, 1, 1),
        (1, 0, 1),
        (1, 80, 2),
        (1, 1, 0),
        (1, 1, usize::MAX),
    ] {
        let mut f = original.clone();
        f.regions[0].line = line;
        f.regions[0].column = column;
        f.regions[0].width = width;
        cases.push(f);
    }
    for cursor in [(0, 1), (25, 1), (1, 0), (1, 81)] {
        let mut f = original.clone();
        f.cursor = Some(cursor);
        cases.push(f);
    }
    let mut f = original.clone();
    f.closed = true;
    cases.push(f);
    for frame in cases {
        let mut buffer = buffer();
        let before = buffer.clone();
        assert!(
            paint(
                &frame,
                Rect::new(0, 0, 80, 24),
                &mut buffer,
                Palette::default()
            )
            .is_err()
        );
        assert_eq!(buffer, before);
    }
    let mut buffer = buffer();
    buffer.content.pop();
    let before = buffer.clone();
    assert!(
        paint(
            &original,
            Rect::new(0, 0, 80, 24),
            &mut buffer,
            Palette::default()
        )
        .is_err()
    );
    assert_eq!(buffer, before);
}
