//! Local renderer/key callback for real DSPF frames. No runtime establishment,
//! authentication, command calls, raw-mode setup or host security changes.
use crossterm::event::{Event as TerminalEvent, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use l400::display_transport::channel::{
    DisplayEvent as Event, DisplayFrame as Image, DisplayInput as Input,
};
use ratatui::{
    Frame,
    layout::Rect,
    style::Style,
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph},
};
use std::io;
use unicode_width::UnicodeWidthStr;

/// Both program-driven DSPF calls and ORDAPP use the same raw terminal.
/// Order help is local. CA03 and CA12 reach the authenticated exchange.
pub(crate) fn drive<T>(
    terminal: &mut ratatui::Terminal<T>,
    mut read_event: impl FnMut() -> io::Result<TerminalEvent>,
    image: &Image,
    help: Option<&str>,
    order: bool,
) -> io::Result<Input>
where
    T: ratatui::backend::Backend,
    T::Error: std::error::Error + Send + Sync + 'static,
{
    let mut notice = Notice::new(image, help);
    loop {
        let mut painted = Ok(false);
        terminal
            .draw(|frame| painted = render(frame, image, notice.as_ref()))
            .map_err(io::Error::other)?;
        let usable = painted?;
        let TerminalEvent::Key(key) = read_event()? else {
            continue;
        };
        let Some(mapped) = input(key) else { continue };
        if matches!(mapped, Input::Cancel | Input::EndOfInput) {
            return Ok(mapped);
        }
        if !usable {
            continue;
        }
        if let Some(page) = &mut notice {
            if !page.navigate(&mapped) {
                notice = None;
            }
            continue;
        }
        if order
            && let Input::Event(Event::Function(n)) = mapped
            && !matches!(n, 3 | 12)
        {
            let help = match n {
                1 if image.lines[0].contains("Review order") => {
                    "Check quantities and net. Type Y and press Enter to save. F12 leaves without saving. If prices or stock changed, enter the order again."
                }
                1 => {
                    "Enter a unique order number and customer ID (1 to 10 uppercase letters, digits or underscore). Tab to Quantity. Move with Up/Down. Enter whole units for up to eight items. Enter reviews the order. F12 cancels."
                }
                _ => "Use F1 for help, F3 to exit or F12 to cancel.",
            };
            notice = Notice::new(image, Some(help));
            continue;
        }
        return Ok(mapped);
    }
}

pub(crate) struct OrderDialog<'a, T: ratatui::backend::Backend, F> {
    terminal: &'a mut ratatui::Terminal<T>,
    read_event: F,
    pending: Option<Input>,
}

impl<'a, T: ratatui::backend::Backend, F> OrderDialog<'a, T, F> {
    pub(crate) fn new(terminal: &'a mut ratatui::Terminal<T>, read_event: F) -> Self {
        Self {
            terminal,
            read_event,
            pending: None,
        }
    }
}

impl<T, F> l400::display_exchange::DisplayTransport for OrderDialog<'_, T, F>
where
    F: FnMut() -> io::Result<TerminalEvent>,
    T: ratatui::backend::Backend,
    T::Error: std::error::Error + Send + Sync + 'static,
{
    fn present(&mut self, frame: &Image, help: Option<&str>) -> Result<(), String> {
        if self.pending.take().is_some() {
            return Err("Order display has unread input".into());
        }
        self.pending = Some(
            drive(self.terminal, &mut self.read_event, frame, help, true)
                .map_err(|e| e.to_string())?,
        );
        Ok(())
    }
    fn read(&mut self) -> Result<Input, String> {
        self.pending
            .take()
            .ok_or_else(|| "Order display not presented".into())
    }
}

pub(crate) fn input(key: KeyEvent) -> Option<Input> {
    if key.kind == KeyEventKind::Press {
        match key.code {
            KeyCode::Esc => return Some(Input::Cancel),
            KeyCode::Char('c') if key.modifiers == KeyModifiers::CONTROL => {
                return Some(Input::Cancel);
            }
            KeyCode::Char('d') if key.modifiers == KeyModifiers::CONTROL => {
                return Some(Input::EndOfInput);
            }
            _ => {}
        }
    }
    l400_dspf_tui::translate_key(key)
        .ok()
        .flatten()
        .map(Input::Event)
}

const NOTICE_ROWS: usize = 10;

struct Notice {
    lines: Vec<Line<'static>>,
    page: usize,
}

impl Notice {
    fn new(image: &Image, help: Option<&str>) -> Option<Self> {
        let mut lines = Vec::new();
        // A DSPF keeps its declared width even on a larger terminal. The
        // popup has two cells of margin and a one-cell border on each side.
        let width = if image.lines.len() == 27 { 132 } else { 80 } - 6;
        for message in help
            .into_iter()
            .chain(image.errors.iter().map(|e| e.message.as_str()))
        {
            let mut row = String::new();
            let mut used = 0;
            for word in message.split_inclusive(' ') {
                if used > 0 && used + word.width() > width {
                    lines.push(std::mem::take(&mut row).into());
                    used = 0;
                }
                // Long identifiers can exceed one line. Never split a cell
                // or detach a combining mark from its base character.
                for glyph in Span::raw(word).styled_graphemes(Style::default()) {
                    let n = glyph.symbol.width();
                    if used + n > width {
                        lines.push(std::mem::take(&mut row).into());
                        used = 0;
                    }
                    row.push_str(glyph.symbol);
                    used += n;
                }
            }
            lines.push(row.into());
        }
        (!lines.is_empty()).then_some(Self { lines, page: 0 })
    }

    fn pages(&self) -> usize {
        self.lines.len().div_ceil(NOTICE_ROWS)
    }

    fn navigate(&mut self, key: &Input) -> bool {
        match key {
            Input::Event(Event::PageDown) => self.page = (self.page + 1).min(self.pages() - 1),
            Input::Event(Event::PageUp) => self.page = self.page.saturating_sub(1),
            _ => return false,
        }
        true
    }

    fn draw(&self, frame: &mut Frame, area: Rect) {
        let popup = Rect::new(
            area.x + 2,
            area.y + 2,
            area.width - 4,
            NOTICE_ROWS as u16 + 2,
        );
        let start = self.page * NOTICE_ROWS;
        let end = (start + NOTICE_ROWS).min(self.lines.len());
        let mut block = Block::default()
            .borders(Borders::ALL)
            .title("DSPF help / validation")
            .title_bottom(" Enter returns  Esc cancels ");
        if self.pages() > 1 {
            block = block.title(format!("   PgUp/PgDn {}/{}", self.page + 1, self.pages()));
        }
        frame.render_widget(Clear, popup);
        frame.render_widget(
            Paragraph::new(self.lines[start..end].to_vec())
                .block(block)
                .style(crate::style::STYLE_HELP),
            popup,
        );
    }
}

fn render(frame: &mut Frame, image: &Image, notice: Option<&Notice>) -> io::Result<bool> {
    let (h, w) = match image.lines.len() {
        24 => (24, 80),
        27 => (27, 132),
        _ => return Err(io::Error::other("DSPF dimensions")),
    };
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
    // DSPF regions and cursors are one-based. The shared adapter validates
    // the entire frame and maps each address into the centered viewport.
    let cursor = l400_dspf_tui::paint(
        image,
        area,
        frame.buffer_mut(),
        l400_dspf_tui::Palette {
            base: crate::style::STYLE_NORMAL,
            output: crate::style::STYLE_NORMAL,
            input: crate::style::STYLE_NORMAL.add_modifier(ratatui::style::Modifier::UNDERLINED),
            selected: crate::style::STYLE_SELECTION.add_modifier(ratatui::style::Modifier::BOLD),
            focused: crate::style::STYLE_INPUT_ACTIVE,
            invalid: crate::style::STYLE_ERROR,
        },
    )
    .map_err(io::Error::other)?;
    if let Some(notice) = notice {
        notice.draw(frame, area);
    } else if let Some(position) = cursor {
        frame.set_cursor_position(position);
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

    fn text(t: &Terminal<TestBackend>) -> String {
        t.backend()
            .buffer()
            .content
            .iter()
            .map(|cell| cell.symbol())
            .collect()
    }

    fn events(
        input: impl IntoIterator<Item = TerminalEvent>,
    ) -> impl FnMut() -> io::Result<TerminalEvent> {
        let mut sequence = input.into_iter();
        move || {
            sequence
                .next()
                .ok_or_else(|| io::Error::other("terminal disconnected"))
        }
    }

    fn keys(codes: impl IntoIterator<Item = KeyCode>) -> impl FnMut() -> io::Result<TerminalEvent> {
        events(
            codes
                .into_iter()
                .map(|code| TerminalEvent::Key(code.into())),
        )
    }

    #[test]
    fn paged_help_reaches_the_last_instruction_at_both_screen_sizes() {
        for (w, h) in [(80u16, 24u16), (132, 27)] {
            let mut screen = image();
            screen.lines = vec![" ".repeat(w.into()); h.into()];
            let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
            let long =
                "Extra validation details and a recovery action. ".repeat(72) + "Last action";
            let mut help = Notice::new(&screen, Some(&long)).unwrap();
            t.draw(|f| assert!(render(f, &screen, Some(&help)).unwrap()))
                .unwrap();
            assert!(text(&t).contains("PgDn"));
            assert!(text(&t).contains("Extra validation"));
            assert!(!text(&t).contains("Last action"));
            for _ in 0..help.pages() {
                assert!(help.navigate(&Input::Event(Event::PageDown)));
            }
            assert_eq!(help.page + 1, help.pages());
            t.draw(|f| assert!(render(f, &screen, Some(&help)).unwrap()))
                .unwrap();
            assert!(text(&t).contains("Last action"));
            assert!(text(&t).contains("Enter returns"));
            for _ in 0..help.pages() {
                assert!(help.navigate(&Input::Event(Event::PageUp)));
            }
            assert_eq!(help.page, 0);
            let wide = "界e\u{301}".repeat(120);
            let wide_help = Notice::new(&screen, Some(&wide)).unwrap();
            assert!(
                wide_help
                    .lines
                    .iter()
                    .all(|line| line.width() <= usize::from(w) - 6)
            );
            assert_eq!(
                wide_help
                    .lines
                    .iter()
                    .map(ToString::to_string)
                    .collect::<String>(),
                wide
            );
        }
    }

    #[test]
    fn order_help_and_paging_cannot_submit_an_order_or_skip_the_next_key() {
        use KeyCode::*;
        for (title, expected, key) in [
            ("Order entry", "Enter a unique", F(1)),
            ("Review order", "Check quantities", F(1)),
            ("Order entry", "Use F1 for help", F(7)),
        ] {
            let mut frame = image();
            frame.lines[0] = format!("{title:<80}");
            let mut t = Terminal::new(TestBackend::new(80, 24)).unwrap();
            // Stop while the help is still visible. EOF is not an Enter.
            let error = drive(&mut t, keys([key]), &frame, None, true).unwrap_err();
            assert_eq!(error.to_string(), "terminal disconnected");
            assert!(text(&t).contains(expected));
            let mut input = keys([key, PageDown, PageUp, Enter, Down, Char('7'), Enter]);
            for event in [Event::Down, Event::Character('7'), Event::Enter] {
                assert_eq!(
                    drive(&mut t, &mut input, &frame, None, true).unwrap(),
                    Input::Event(event)
                );
            }
            assert!(!text(&t).contains("DSPF help"));
            assert!(text(&t).contains(title));
        }
    }

    #[test]
    fn validation_errors_and_local_keys_do_not_leak_into_program_input() {
        use l400_dspf::{DisplayPlan, Outcome, ScreenSize, Session, Values};
        let definition = l400_dspf::parse(include_str!(
            "../../dspf_compiler/examples/function_keys.dds"
        ))
        .unwrap();
        let mut session = Session::new(
            &definition,
            DisplayPlan {
                size: ScreenSize::new(24, 80).unwrap(),
                format: "FORM".into(),
                subfile: None,
            },
            Values::from([("NUMBER".into(), "bad".into())]),
            vec![],
        )
        .unwrap();
        let mut t = Terminal::new(TestBackend::new(86, 28)).unwrap();
        let initial = session.render();
        let function = KeyEvent::new(KeyCode::F(5), KeyModifiers::SHIFT);
        let Input::Event(key) = drive(
            &mut t,
            events([TerminalEvent::Key(function)]),
            &initial,
            None,
            false,
        )
        .unwrap() else {
            panic!("Expected a function key");
        };
        assert_eq!(key, Event::Function(17));
        assert_eq!(
            t.backend().buffer()[(6, 3)].fg,
            crate::style::STYLE_INPUT_ACTIVE.fg.unwrap()
        );
        let (row, col) = initial.cursor.unwrap();
        t.backend_mut()
            .assert_cursor_position((col as u16 - 1 + 3, row as u16 - 1 + 2));
        assert!(matches!(
            session.event(key).unwrap(),
            Outcome::ValidationErrors(_)
        ));
        let invalid = session.render();
        assert!(invalid.regions[0].invalid);
        let mut crowded = invalid.clone();
        for i in 2..=256 {
            let mut extra = invalid.errors[0].clone();
            extra.message = format!("Validation {i}");
            crowded.errors.push(extra);
        }
        let help = Notice::new(&crowded, None).unwrap();
        let mut read = keys(std::iter::repeat_n(KeyCode::PageDown, help.pages()));
        assert!(drive(&mut t, &mut read, &crowded, None, false).is_err());
        assert!(text(&t).contains("Validation 256"));
        let next = drive(
            &mut t,
            keys([KeyCode::PageDown, KeyCode::Enter, KeyCode::Backspace]),
            &crowded,
            None,
            false,
        )
        .unwrap();
        assert_eq!(next, Input::Event(Event::Backspace));
        assert_eq!(
            t.backend().buffer()[(6, 3)].fg,
            crate::style::STYLE_ERROR.fg.unwrap()
        );
        assert_eq!(session.render(), invalid);
    }

    #[test]
    fn order_dialog_consumes_one_input_per_presentation_and_discards_stale_input() {
        use KeyCode::*;
        use l400::display_exchange::DisplayTransport;
        let mut t = Terminal::new(TestBackend::new(80, 24)).unwrap();
        let mut dialog = OrderDialog::new(&mut t, keys([Enter, F(12), F(3), Esc]));
        assert!(dialog.read().is_err());
        dialog.present(&image(), None).unwrap();
        assert!(dialog.present(&image(), None).is_err());
        assert!(dialog.read().is_err());
        for expected in [
            Input::Event(Event::Function(12)),
            Input::Event(Event::Function(3)),
            Input::Cancel,
        ] {
            dialog.present(&image(), None).unwrap();
            assert_eq!(dialog.read().unwrap(), expected);
            assert!(dialog.read().is_err());
        }
        assert!(dialog.present(&image(), None).is_err());
        assert!(dialog.read().is_err());
    }

    #[test]
    fn invisible_input_resize_and_paste_never_confirm_an_action() {
        use KeyCode::*;
        let mut t = Terminal::new(TestBackend::new(79, 24)).unwrap();
        assert_eq!(
            drive(&mut t, keys([Char('Y'), Enter, Esc]), &image(), None, true).unwrap(),
            Input::Cancel
        );
        let mut t = Terminal::new(TestBackend::new(80, 24)).unwrap();
        let stream = [
            TerminalEvent::Resize(80, 24),
            TerminalEvent::Paste("Y\r".into()),
            TerminalEvent::Key(KeyEvent::new(Char('x'), KeyModifiers::ALT)),
            TerminalEvent::Key(KeyEvent::new(Char('d'), KeyModifiers::CONTROL)),
        ];
        assert_eq!(
            drive(&mut t, events(stream), &image(), None, true).unwrap(),
            Input::EndOfInput
        );
        for key in [
            F(1),
            PageUp,
            PageDown,
            Home,
            End,
            Up,
            Down,
            Tab,
            BackTab,
            Backspace,
        ] {
            assert_eq!(
                drive(&mut t, keys([key]), &image(), None, false).unwrap(),
                input(key.into()).unwrap()
            );
        }
        let mut bad = image();
        bad.cursor = Some((24, 0));
        assert!(
            drive(
                &mut t,
                || panic!("read despite invalid frame"),
                &bad,
                None,
                true
            )
            .is_err()
        );
    }

    #[test]
    fn last_dspf_cell_is_addressable_in_both_layouts() {
        use l400_dspf::{Region, Target, Usage};
        for (w, h) in [(80usize, 24usize), (132, 27)] {
            let mut screen = image();
            screen.lines = vec![" ".repeat(w); h];
            screen.lines[h - 1].replace_range(w - 1.., "X");
            screen.cursor = Some((h, w));
            screen.regions.push(Region {
                target: Target::Field("EDGE".into()),
                line: h,
                column: w,
                width: 1,
                usage: Usage::Input,
                focused: true,
                selected: false,
                invalid: false,
            });
            let mut t = Terminal::new(TestBackend::new(w as u16, h as u16)).unwrap();
            t.draw(|f| assert!(render(f, &screen, None).unwrap()))
                .unwrap();
            let corner = (w as u16 - 1, h as u16 - 1);
            t.backend_mut().assert_cursor_position(corner);
            let cell = &t.backend().buffer()[corner];
            assert_eq!(cell.symbol(), "X");
            assert_eq!(cell.fg, crate::style::STYLE_INPUT_ACTIVE.fg.unwrap());
            for (line, column, width) in [(0, 1, 1), (1, 0, 1), (h, w, 0), (h, w, 2)] {
                let mut bad = screen.clone();
                let field = &mut bad.regions[0];
                (field.line, field.column, field.width) = (line, column, width);
                assert!(
                    drive(
                        &mut t,
                        || panic!("bad DSPF address accepted input"),
                        &bad,
                        Some("Help"),
                        false
                    )
                    .is_err()
                );
            }
            screen.closed = true;
            assert!(
                drive(
                    &mut t,
                    || panic!("closed DSPF cursor accepted input"),
                    &screen,
                    None,
                    false
                )
                .is_err()
            );
        }
    }

    #[test]
    fn holding_enter_or_a_function_key_cannot_submit_the_next_frame() {
        for code in [KeyCode::Enter, KeyCode::F(3), KeyCode::F(12), KeyCode::Esc] {
            let mut key = KeyEvent::from(code);
            key.kind = KeyEventKind::Repeat;
            assert!(input(key).is_none());
        }
        let mut down = KeyEvent::from(KeyCode::Down);
        down.kind = KeyEventKind::Repeat;
        assert_eq!(input(down), Some(Input::Event(Event::Down)));
        assert!(input(KeyEvent::from(KeyCode::Char('界'))).is_none());
        assert_eq!(
            input(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)),
            Some(Input::Cancel)
        );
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
        t.draw(|f| result = render(f, &image(), None)).unwrap();
        assert!(*result.as_ref().unwrap());
        t.backend_mut().assert_cursor_position((2, 1));
        let mut small = Terminal::new(TestBackend::new(79, 24)).unwrap();
        small.draw(|f| result = render(f, &image(), None)).unwrap();
        assert!(!*result.as_ref().unwrap());
        let mut bad = image();
        bad.lines[0] = "界".repeat(80);
        t.draw(|f| result = render(f, &bad, None)).unwrap();
        assert!(result.is_err());
    }
    #[test]
    fn help_overlay_keeps_the_original_frame_and_validation_visible() {
        let mut t = Terminal::new(TestBackend::new(80, 24)).unwrap();
        let i = image();
        t.draw(|f| {
            assert!(render(f, &i, Notice::new(&i, Some("Own finite help")).as_ref()).unwrap())
        })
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
