use crossterm::event::{KeyCode, KeyEvent};
use os400_tui::screens::{
    Screen, ScreenId, cmd_line::CommandLine, main_menu::MainMenu, sign_on::SignOnScreen,
};
use os400_tui::{App, SessionContext};
use ratatui::{Terminal, backend::TestBackend, style::Color};

#[test]
fn active_field_keeps_underline_color_in_the_terminal_backend() {
    use crossterm::style::{Attribute, Color as AnsiColor, SetAttribute, SetUnderlineColor};
    use os400_tui::style::STYLE_INPUT_ACTIVE;
    use ratatui::backend::{Backend, CrosstermBackend};
    use ratatui::buffer::Cell;

    let mut input = Cell::default();
    input
        .set_symbol("X")
        .set_style(STYLE_INPUT_ACTIVE.underline_color(Color::Indexed(41)));
    let mut output = Vec::new();
    CrosstermBackend::new(&mut output)
        .draw([(0, 0, &input)].into_iter())
        .unwrap();
    let mut underline = Vec::new();
    let mut color = Vec::new();
    crossterm::queue!(underline, SetAttribute(Attribute::Underlined)).unwrap();
    crossterm::queue!(color, SetUnderlineColor(AnsiColor::AnsiValue(41))).unwrap();
    for command in [underline, color] {
        assert!(output.windows(command.len()).any(|bytes| bytes == command));
    }
}

fn snapshot(screen: &mut dyn Screen) -> ratatui::buffer::Buffer {
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal
        .draw(|frame| {
            os400_tui::screens::with_screen_area_override(
                ratatui::layout::Rect::new(0, 0, 80, 23),
                || screen.render(frame),
            )
        })
        .unwrap();
    terminal.backend().buffer().clone()
}
fn text(buffer: &ratatui::buffer::Buffer) -> String {
    (0..buffer.area.height)
        .map(|y| {
            (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n"
}
#[test]
fn sign_on_matches_full_display_and_hides_password() {
    let mut screen = SignOnScreen::new();
    screen.handle_key(KeyEvent::from(KeyCode::Tab));
    for c in "secret".chars() {
        screen.handle_key(KeyEvent::from(KeyCode::Char(c)));
    }
    let buffer = snapshot(&mut screen);
    assert_eq!(
        text(&buffer),
        include_str!("golden/sign_on_classic_80x24.txt")
    );
    assert_eq!(buffer[(0, 0)].bg, Color::Black);
    assert!(!text(&buffer).contains("secret"));
}
#[test]
fn menu_matches_full_display_and_enter_contract() {
    let mut menu = MainMenu::new();
    let buffer = snapshot(&mut menu);
    assert_eq!(text(&buffer), include_str!("golden/main_classic_80x24.txt"));
    assert_eq!(buffer[(6, 5)].fg, Color::Green);
    assert_eq!(
        menu.handle_key(KeyEvent::from(KeyCode::Char('5'))).next,
        None
    );
    let result = menu.handle_key(KeyEvent::from(KeyCode::Enter));
    assert_eq!(result.next, Some(ScreenId::CommandMenu));
    assert_eq!(result.data.as_deref(), Some("PROGRAM"));
}
#[test]
fn prompt_retains_parameters_and_edits_unicode() {
    let mut screen =
        CommandLine::with_command(SessionContext::new(77), Some("CALL PGM(QGPL/HELLO)"), true);
    assert!(text(&snapshot(&mut screen)).contains("QGPL/HELLO"));
    screen.handle_key(KeyEvent::from(KeyCode::Home));
    screen.handle_key(KeyEvent::from(KeyCode::Char('ñ')));
    screen.handle_key(KeyEvent::from(KeyCode::Left));
    screen.handle_key(KeyEvent::from(KeyCode::Delete));
    assert!(text(&snapshot(&mut screen)).contains("QGPL/HELLO"));
    assert_eq!(
        screen.handle_key(KeyEvent::from(KeyCode::F(12))).next,
        Some(ScreenId::Back)
    );
}
#[test]
fn terminal_geometry_and_help_are_stable_across_resize() {
    let mut app = App::new();
    for (width, height) in [(40, 12), (80, 24), (100, 30), (132, 27), (160, 40)] {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| app.render(frame)).unwrap();
        let display = text(terminal.backend().buffer());
        if width < 80 {
            assert!(display.contains("Display requires"));
        } else {
            assert!(display.contains("Sign On"));
            assert!(!display.contains('┌'));
        }
    }
    app.handle_key(KeyEvent::from(KeyCode::F(1)));
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal.draw(|frame| app.render(frame)).unwrap();
    assert!(
        text(terminal.backend().buffer()).contains("function keys listed on the current display")
    );
    app.handle_key(KeyEvent::from(KeyCode::F(12)));
    terminal.draw(|frame| app.render(frame)).unwrap();
    assert!(text(terminal.backend().buffer()).contains("Sign On"));
}
