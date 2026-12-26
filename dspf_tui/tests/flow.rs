use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use l400_dspf::{DisplayPlan, Outcome, ScreenSize, Session, Values};
use l400_dspf_tui::{Palette, paint, translate_key};
use l400_format_file::{Catalog, CompiledFile, FileName, Kind};
use l400_ordapp_memory::{App, Program, Stage, Step, fixture};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier},
};

fn send(app: &mut App<'_>, code: KeyCode) -> Step {
    let event = translate_key(KeyEvent::from(code)).unwrap().unwrap();
    let step = app.event(event).unwrap();
    if let Some(frame) = app.frame() {
        let mut buffer = Buffer::empty(Rect::new(0, 0, 132, 27));
        paint(&frame, buffer.area, &mut buffer, Palette::default()).unwrap();
        for (line, text) in frame.lines.iter().enumerate() {
            let actual = (0..132)
                .map(|col| buffer[(col, line as u16)].symbol())
                .collect::<String>();
            assert_eq!(&actual, text);
        }
    }
    step
}
fn quantity(app: &mut App<'_>, text: &str) {
    send(app, KeyCode::Backspace); // Initial 0.
    for c in text.chars() {
        send(app, KeyCode::Char(c));
    }
}

#[test]
fn declared_second_bank_key_runs_loaded_model_validation_and_response_without_terminal() {
    let source = include_str!("../../dspf_compiler/examples/function_keys.dds");
    let file = CompiledFile::compile(
        FileName::new("DEMO", "KEYS").unwrap(),
        Kind::Display,
        source,
    )
    .unwrap();
    let loaded = CompiledFile::from_manifest(&file.manifest()).unwrap();
    let definition = loaded.display().unwrap();
    let mut s = Session::new(
        definition,
        DisplayPlan {
            size: ScreenSize::new(24, 80).unwrap(),
            format: "FORM".into(),
            subfile: None,
        },
        Values::from([("NUMBER".into(), "bad".into())]),
        vec![],
    )
    .unwrap();
    let event = translate_key(KeyEvent::new(KeyCode::F(5), KeyModifiers::SHIFT))
        .unwrap()
        .unwrap();
    assert!(matches!(
        s.event(event.clone()).unwrap(),
        Outcome::ValidationErrors(_)
    ));
    let mut buffer = Buffer::empty(Rect::new(0, 0, 80, 24));
    paint(&s.render(), buffer.area, &mut buffer, Palette::default()).unwrap();
    assert_eq!(buffer[(3, 1)].bg, Color::Red);
    s.replace_input(
        &l400_dspf::Target::Field("NUMBER".into()),
        "9007199254740992.03",
    )
    .unwrap();
    let Outcome::Function(r) = s.event(event).unwrap() else {
        panic!("CF17 response")
    };
    assert!(r.indicator(91).unwrap());
    assert!(!r.indicator(12).unwrap());
    assert_eq!(r.data.unwrap().values["NUMBER"], "9007199254740992.03");
    assert!(s.render().closed);
    paint(&s.render(), buffer.area, &mut buffer, Palette::default()).unwrap();
}

#[test]
fn manifest_loaded_display_accepts_actual_keys_and_paints_an_offset_buffer() {
    let compiled = CompiledFile::compile(
        FileName::new("ORDAPP", "ORDDSP").unwrap(),
        Kind::Display,
        include_str!("../../examples/order_entry_memory/display.dds"),
    )
    .unwrap();
    let reference = compiled.reference("QUERY").unwrap();
    let catalog =
        Catalog::new([CompiledFile::from_manifest(&compiled.manifest()).unwrap()]).unwrap();
    let resolved = catalog.resolve(&reference).unwrap();
    let mut session = Session::new(
        resolved.file.display().unwrap(),
        DisplayPlan {
            size: ScreenSize::new(27, 132).unwrap(),
            format: "QUERY".into(),
            subfile: None,
        },
        Values::from([("NAME".into(), String::new())]),
        vec![],
    )
    .unwrap();
    for c in "Same".chars() {
        session
            .event(
                translate_key(KeyEvent::from(KeyCode::Char(c)))
                    .unwrap()
                    .unwrap(),
            )
            .unwrap();
    }
    let frame = session.render();
    let mut buffer = Buffer::empty(Rect::new(0, 0, 140, 32));
    assert_eq!(
        paint(
            &frame,
            Rect::new(2, 2, 132, 27),
            &mut buffer,
            Palette::default()
        )
        .unwrap(),
        Some((15, 4))
    );
    assert_eq!(buffer[(11, 4)].symbol(), "S");
    let Outcome::Submit(data) = session
        .event(
            translate_key(KeyEvent::from(KeyCode::Enter))
                .unwrap()
                .unwrap(),
        )
        .unwrap()
    else {
        panic!("typed form")
    };
    assert_eq!(data.values["NAME"], "Same");
    assert_eq!(
        paint(
            &session.render(),
            Rect::new(2, 2, 132, 27),
            &mut buffer,
            Palette::default()
        )
        .unwrap(),
        None
    );
}

#[test]
fn actual_keys_drive_ordapp_search_edit_validation_pages_and_report() {
    let program = Program::embedded().unwrap();
    let mut app = App::new(&program, fixture()).unwrap();
    for c in "Same".chars() {
        send(&mut app, KeyCode::Char(c));
    }
    assert_eq!(send(&mut app, KeyCode::Enter), Step::Found(7));
    let mut repeat = KeyEvent::from(KeyCode::Enter);
    repeat.kind = KeyEventKind::Repeat;
    assert_eq!(translate_key(repeat).unwrap(), None);
    assert_eq!(app.stage(), Stage::Browse);
    quantity(&mut app, "2");
    send(&mut app, KeyCode::Down);
    quantity(&mut app, "1");
    send(&mut app, KeyCode::Down);
    quantity(&mut app, "3");
    send(&mut app, KeyCode::Down);
    assert_eq!(app.frame().unwrap().page, 2);
    quantity(&mut app, "-1");
    assert!(matches!(send(&mut app, KeyCode::Enter), Step::Invalid(_)));
    let invalid = app.frame().unwrap();
    assert!(!invalid.closed);
    assert_eq!(invalid.selected_id.as_deref(), Some("A4"));
    let mut buffer = Buffer::empty(Rect::new(0, 0, 132, 27));
    paint(&invalid, buffer.area, &mut buffer, Palette::default()).unwrap();
    let region = invalid
        .regions
        .iter()
        .find(|r| r.focused && r.invalid)
        .unwrap();
    let cell = &buffer[(region.column as u16 - 1, region.line as u16 - 1)];
    assert_eq!(cell.bg, Color::Red);
    assert!(cell.modifier.contains(Modifier::BOLD));
    send(&mut app, KeyCode::Backspace);
    send(&mut app, KeyCode::Backspace);
    send(&mut app, KeyCode::Char('4'));
    send(&mut app, KeyCode::End);
    quantity(&mut app, "5");
    assert_eq!(send(&mut app, KeyCode::Enter), Step::Reported);
    let selected = app.selection().unwrap();
    assert_eq!(selected.lines.len(), 5);
    assert_eq!(selected.report.totals["QTYSUM"], "15");
    assert_eq!(selected.report.totals["NETSUM"], "15.55");
    assert_eq!(selected.report.pages.len(), 2);
    assert_eq!(send(&mut app, KeyCode::F(12)), Step::Cancelled);
    assert_eq!(app.stage(), Stage::Query);
    assert_eq!(send(&mut app, KeyCode::F(3)), Step::Exited);
    assert_eq!(app.stage(), Stage::Closed);
}

#[test]
fn unsupported_input_is_rejected_before_the_application_changes() {
    let program = Program::embedded().unwrap();
    let mut app = App::new(&program, fixture()).unwrap();
    send(&mut app, KeyCode::Char('S'));
    let before = app.frame();
    for key in [
        KeyEvent::new(KeyCode::Char('g'), KeyModifiers::CONTROL),
        KeyEvent::from(KeyCode::Esc),
    ] {
        assert!(translate_key(key).is_err());
        assert_eq!(app.frame(), before);
        assert_eq!(app.stage(), Stage::Query);
    }
    // Shift+F3 now decodes F15; this form does not declare it and must
    // reject it at the model boundary without changing its draft or stage.
    let event = translate_key(KeyEvent::new(KeyCode::F(3), KeyModifiers::SHIFT))
        .unwrap()
        .unwrap();
    assert!(app.event(event).is_err());
    assert_eq!(app.frame(), before);
    assert_eq!(app.stage(), Stage::Query);
    assert!(matches!(send(&mut app, KeyCode::F(1)), Step::Help(_)));
    assert_eq!(app.frame(), before);
}
