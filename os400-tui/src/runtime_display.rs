//! Local renderer/key callback for real DSPF frames. No runtime establishment,
//! authentication, command calls, raw-mode setup or host security changes.
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use l400::display_transport::channel::{
    DisplayEvent as Event, DisplayFrame as Image, DisplayInput as Input,
};
use ratatui::{
    Frame,
    layout::Rect,
    widgets::{Block, Borders, Clear, Paragraph, Wrap},
};
use std::io;
use unicode_width::UnicodeWidthStr;

/// Both program-driven DSPF calls and ORDAPP use the same raw terminal.
/// Order help is local. CA03 and CA12 reach the authenticated exchange.
pub(crate) fn drive<T>(
    terminal: &mut ratatui::Terminal<T>,
    reader: &mut crate::terminal_input::Reader,
    image: &Image,
    mut help: Option<&str>,
    order: bool,
) -> io::Result<Input>
where
    T: ratatui::backend::Backend,
    T::Error: std::error::Error + Send + Sync + 'static,
{
    let mut notice = help.is_some() || !image.errors.is_empty();
    loop {
        let mut painted = Ok(false);
        terminal
            .draw(|frame| painted = render(frame, image, help, notice))
            .map_err(io::Error::other)?;
        let usable = painted?;
        let crossterm::event::Event::Key(key) = reader.read()? else {
            continue;
        };
        let Some(mapped) = input(key) else { continue };
        if matches!(mapped, Input::Cancel | Input::EndOfInput) {
            return Ok(mapped);
        }
        if !usable {
            continue;
        }
        if notice {
            notice = false;
            continue;
        }
        if order
            && let Input::Event(Event::Function(n)) = mapped
            && !matches!(n, 3 | 12)
        {
            help = Some(match n {
                1 if image.lines[0].contains("Review order") => {
                    "Check quantities and net. Type Y and press Enter to save. F12 leaves without saving. If prices or stock changed, enter the order again."
                }
                1 => {
                    "Enter a unique order number and customer ID (1 to 10 uppercase letters, digits or underscore). Tab to Quantity. Move with Up/Down. Enter whole units for up to eight items. Enter reviews the order. F12 cancels."
                }
                _ => "Use F1 for help, F3 to exit or F12 to cancel.",
            });
            notice = true;
            continue;
        }
        return Ok(mapped);
    }
}

pub(crate) struct OrderDialog<'a, T: ratatui::backend::Backend> {
    terminal: &'a mut ratatui::Terminal<T>,
    reader: &'a mut crate::terminal_input::Reader,
    pending: Option<Input>,
}

impl<'a, T: ratatui::backend::Backend> OrderDialog<'a, T> {
    pub(crate) fn new(
        terminal: &'a mut ratatui::Terminal<T>,
        reader: &'a mut crate::terminal_input::Reader,
    ) -> Self {
        Self {
            terminal,
            reader,
            pending: None,
        }
    }
}

impl<T> l400::display_exchange::DisplayTransport for OrderDialog<'_, T>
where
    T: ratatui::backend::Backend,
    T::Error: std::error::Error + Send + Sync + 'static,
{
    fn present(&mut self, frame: &Image, help: Option<&str>) -> Result<(), String> {
        self.pending =
            Some(drive(self.terminal, self.reader, frame, help, true).map_err(|e| e.to_string())?);
        Ok(())
    }
    fn read(&mut self) -> Result<Input, String> {
        self.pending
            .take()
            .ok_or_else(|| "Order display not presented".into())
    }
}

pub(crate) fn input(key: KeyEvent) -> Option<Input> {
    let key = crate::keyboard::translate(key)?;
    if key.code == KeyCode::Esc
        || (key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c'))
    {
        return Some(Input::Cancel);
    }
    if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('d') {
        return Some(Input::EndOfInput);
    }
    if key
        .modifiers
        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
    {
        return None;
    }
    Some(Input::Event(match key.code {
        KeyCode::Char(c) if !c.is_control() => Event::Character(c),
        KeyCode::Backspace => Event::Backspace,
        KeyCode::Tab => Event::Tab,
        KeyCode::BackTab => Event::BackTab,
        KeyCode::Up => Event::Up,
        KeyCode::Down => Event::Down,
        KeyCode::PageUp => Event::PageUp,
        KeyCode::PageDown => Event::PageDown,
        KeyCode::Home => Event::Home,
        KeyCode::End => Event::End,
        KeyCode::Enter => Event::Enter,
        KeyCode::F(n @ 1..=24) => Event::Function(n),
        _ => return None,
    }))
}
pub(crate) fn render(
    frame: &mut Frame,
    image: &Image,
    help: Option<&str>,
    notice: bool,
) -> io::Result<bool> {
    let (h, w) = match image.lines.len() {
        24 => (24, 80),
        27 => (27, 132),
        _ => return Err(io::Error::other("DSPF dimensions")),
    };
    if image
        .lines
        .iter()
        .any(|s| UnicodeWidthStr::width(s.as_str()) != w)
    {
        return Err(io::Error::other(
            "DSPF terminal cell width differs; no hidden input",
        ));
    }
    let view = frame.area();
    frame.render_widget(Block::default().style(crate::style::STYLE_NORMAL), view);
    if view.width < w as u16 || view.height < h as u16 {
        frame.render_widget(
            Paragraph::new("DSPF needs its declared screen size. Esc cancels the operation."),
            view,
        );
        return Ok(false);
    }
    let area = Rect::new(
        view.x + (view.width - w as u16) / 2,
        view.y + (view.height - h as u16) / 2,
        w as u16,
        h as u16,
    );
    for (n, line) in image.lines.iter().enumerate() {
        frame.render_widget(
            Paragraph::new(line.as_str()).style(crate::style::STYLE_NORMAL),
            Rect::new(area.x, area.y + n as u16, area.width, 1),
        );
    }
    for r in &image.regions {
        if r.line >= h || r.column >= w || r.width > w - r.column {
            return Err(io::Error::other("DSPF region bounds"));
        }
        let style = if r.invalid {
            crate::style::STYLE_ERROR
        } else if r.focused {
            crate::style::STYLE_INPUT_ACTIVE
        } else if r.selected {
            crate::style::STYLE_SELECTION
        } else {
            crate::style::STYLE_NORMAL
        };
        frame.buffer_mut().set_style(
            Rect::new(
                area.x + r.column as u16,
                area.y + r.line as u16,
                r.width as u16,
                1,
            ),
            style,
        );
    }
    if notice {
        let mut text = help.unwrap_or("").to_owned();
        for e in &image.errors {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(&e.message);
        }
        text.push_str("\nAny key returns to the unchanged screen; Esc cancels the operation.");
        let popup = Rect::new(
            area.x + 2,
            area.y + 2,
            area.width - 4,
            (area.height - 4).min(12),
        );
        frame.render_widget(Clear, popup);
        frame.render_widget(
            Paragraph::new(text)
                .wrap(Wrap { trim: false })
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .title("DSPF help / validation"),
                )
                .style(crate::style::STYLE_HELP),
            popup,
        );
    } else if let Some((line, column)) = image.cursor {
        if line >= h || column >= w {
            return Err(io::Error::other("DSPF cursor bounds"));
        }
        frame.set_cursor_position((area.x + column as u16, area.y + line as u16));
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{Terminal, backend::TestBackend};
    fn image() -> Image {
        Image {
            lines: vec![" ".repeat(80); 24],
            regions: vec![],
            cursor: Some((2, 3)),
            errors: vec![],
            selected_id: None,
            page: 1,
            pages: 1,
            closed: false,
        }
    }
    #[test]
    fn typed_cancel_eof_and_second_function_bank_are_distinct() {
        assert!(matches!(
            input(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)),
            Some(Input::Cancel)
        ));
        assert!(matches!(
            input(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::CONTROL)),
            Some(Input::EndOfInput)
        ));
        assert!(matches!(
            input(KeyEvent::new(KeyCode::F(5), KeyModifiers::SHIFT)),
            Some(Input::Event(Event::Function(17)))
        ));
        assert!(input(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::CONTROL)).is_none());
        let mut k = KeyEvent::from(KeyCode::Enter);
        k.kind = crossterm::event::KeyEventKind::Release;
        assert!(input(k).is_none());
    }
    #[test]
    fn rendered_screen_requires_visible_cell_width_and_reports_small_terminal() {
        let mut t = Terminal::new(TestBackend::new(80, 24)).unwrap();
        let mut result = Ok(false);
        t.draw(|f| result = render(f, &image(), None, false))
            .unwrap();
        assert!(*result.as_ref().unwrap());
        assert_eq!(t.backend().buffer().cell((3, 2)).unwrap().symbol(), " ");
        let mut small = Terminal::new(TestBackend::new(79, 24)).unwrap();
        small
            .draw(|f| result = render(f, &image(), None, false))
            .unwrap();
        assert!(!*result.as_ref().unwrap());
        let mut bad = image();
        bad.lines[0] = "界".repeat(80);
        t.draw(|f| result = render(f, &bad, None, false)).unwrap();
        assert!(result.is_err());
    }
    #[test]
    fn help_overlay_keeps_the_original_frame_and_validation_visible() {
        let mut t = Terminal::new(TestBackend::new(80, 24)).unwrap();
        let i = image();
        t.draw(|f| assert!(render(f, &i, Some("Own finite help"), true).unwrap()))
            .unwrap();
        let text = t
            .backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect::<String>();
        assert!(text.contains("Own finite help"));
        assert_eq!(i.lines, vec![" ".repeat(80); 24]);
    }
}
