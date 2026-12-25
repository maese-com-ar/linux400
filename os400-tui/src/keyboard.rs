//! Terminal key translation shared by every display.
use std::io;
use std::time::{Duration, Instant};

use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

// On a serial console or SSH an ESC can be the last byte of a read. Crossterm
// reports a standalone Escape in that case, even for an arrow or function key.
// Use one deadline for the whole suffix, never a fresh delay for each byte.
const ESC_WAIT: Duration = Duration::from_millis(100);

#[derive(Default)]
pub(crate) struct Reader {
    pending: Option<Event>,
    lost_paste: bool,
}

fn terminal(timeout: Option<Duration>) -> io::Result<Option<Event>> {
    if let Some(wait) = timeout
        && !event::poll(wait)?
    {
        return Ok(None);
    }
    event::read().map(Some)
}

impl Reader {
    pub(crate) fn poll(&mut self, wait: Duration) -> io::Result<Option<Event>> {
        self.next_with(Some(wait), terminal)
    }

    pub(crate) fn read(&mut self) -> io::Result<Event> {
        loop {
            if let Some(event) = self.next_with(None, terminal)? {
                return Ok(event);
            }
        }
    }

    fn next_with(
        &mut self,
        timeout: Option<Duration>,
        mut next: impl FnMut(Option<Duration>) -> io::Result<Option<Event>>,
    ) -> io::Result<Option<Event>> {
        if self.lost_paste {
            return Err(io::Error::other("Interrupted bracketed paste"));
        }
        let first = match self.pending.take() {
            Some(event) => Some(event),
            None => next(timeout)?,
        };
        if first != Some(Event::Key(KeyCode::Esc.into())) {
            return Ok(first);
        }

        let deadline = Instant::now() + ESC_WAIT;
        let mut suffix = String::new();
        while let Some(event) = next(Some(deadline.saturating_duration_since(Instant::now())))? {
            let Some(c) = ascii(&event) else {
                self.pending = Some(event);
                break;
            };
            if suffix.is_empty() && !matches!(c, '[' | 'O') {
                self.pending = Some(event);
                break;
            }
            suffix.push(c);
            if suffix == "[200" {
                // The paste start was split. Its body could now arrive as
                // ordinary keystrokes. Stop also if a dialog catches the error.
                self.lost_paste = true;
                return Err(io::Error::other("Interrupted bracketed paste"));
            }
            if matches!(suffix.as_str(), "[" | "O" | "[[") {
                continue;
            }
            if ('@'..='~').contains(&c) || suffix.len() >= 8 {
                return Ok(sequence(&suffix).map(Event::Key));
            }
        }
        // A truncated or unrecognised key must not cancel the current screen.
        Ok(if suffix.is_empty() { first } else { None })
    }
}

fn ascii(event: &Event) -> Option<char> {
    let Event::Key(KeyEvent {
        code: KeyCode::Char(c),
        modifiers,
        kind: KeyEventKind::Press,
        ..
    }) = event
    else {
        return None;
    };
    // Crossterm adds Shift even for a plain uppercase byte on Unix.
    (c.is_ascii_graphic()
        && (modifiers.is_empty() || (*modifiers == KeyModifiers::SHIFT && c.is_ascii_uppercase())))
    .then_some(*c)
}

fn sequence(suffix: &str) -> Option<KeyEvent> {
    use KeyCode::*;
    let Some(csi) = suffix.strip_prefix('[') else {
        return cursor_or_function(suffix.strip_prefix('O')?).map(KeyEvent::from);
    };
    if csi == "Z" {
        return Some(KeyEvent::new(BackTab, KeyModifiers::SHIFT));
    }
    if let Some([c @ b'A'..=b'E']) = csi.strip_prefix('[').map(str::as_bytes) {
        return Some(F(c - b'A' + 1).into());
    }
    let (code, shifted) = if let Some(params) = csi.strip_suffix('~') {
        let plain = params.strip_suffix(";2");
        let number = plain.unwrap_or(params);
        if number.len() > 2 || !number.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let code = match number.parse::<u8>().ok()? {
            1 | 7 => Home,
            2 => Insert,
            3 => Delete,
            4 | 8 => End,
            5 => PageUp,
            6 => PageDown,
            n @ 11..=15 => F(n - 10),
            n @ 17..=21 => F(n - 11),
            n @ 23..=26 => F(n - 12),
            n @ 28..=29 => F(n - 15),
            n @ 31..=34 => F(n - 17),
            _ => return None,
        };
        (code, plain.is_some())
    } else {
        // CSI ... R is a cursor position report. Only SS3 R means F3.
        if csi.ends_with('R') {
            return None;
        }
        let plain = csi.strip_prefix("1;2");
        (cursor_or_function(plain.unwrap_or(csi))?, plain.is_some())
    };
    Some(KeyEvent::new(
        code,
        if shifted {
            KeyModifiers::SHIFT
        } else {
            KeyModifiers::NONE
        },
    ))
}

fn cursor_or_function(code: &str) -> Option<KeyCode> {
    use KeyCode::*;
    Some(match code {
        "A" => Up,
        "B" => Down,
        "C" => Right,
        "D" => Left,
        "H" => Home,
        "F" => End,
        "P" => F(1),
        "Q" => F(2),
        "R" => F(3),
        "S" => F(4),
        _ => return None,
    })
}

pub fn translate(mut key: KeyEvent) -> Option<KeyEvent> {
    if key.kind == KeyEventKind::Release {
        return None;
    }
    if let KeyCode::F(number @ 1..=12) = key.code
        && key.modifiers.contains(KeyModifiers::SHIFT)
    {
        key.code = KeyCode::F(number + 12);
        key.modifiers.remove(KeyModifiers::SHIFT);
    }
    if key.code == KeyCode::Tab && key.modifiers.contains(KeyModifiers::SHIFT) {
        key.code = KeyCode::BackTab;
        key.modifiers.remove(KeyModifiers::SHIFT);
    }
    Some(key)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fragment(suffix: &str) -> impl Iterator<Item = Event> + '_ {
        std::iter::once(Event::Key(KeyCode::Esc.into())).chain(suffix.chars().map(|ch| {
            let modifiers = if ch.is_ascii_uppercase() {
                KeyModifiers::SHIFT
            } else {
                KeyModifiers::NONE
            };
            Event::Key(KeyEvent::new(KeyCode::Char(ch), modifiers))
        }))
    }

    #[test]
    fn order_cursor_down_leaves_the_next_quantity_and_enter_untouched() {
        let mut reader = Reader::default();
        let mut input = fragment("[B7").chain([Event::Key(KeyCode::Enter.into())]);
        for expected in [KeyCode::Down, KeyCode::Char('7'), KeyCode::Enter] {
            let got = reader.next_with(None, |_| Ok(input.next())).unwrap();
            assert_eq!(got, Some(Event::Key(expected.into())));
        }
        assert!(input.next().is_none());
    }

    #[test]
    fn split_navigation_and_shifted_functions_use_one_deadline() {
        use KeyCode::*;
        for (suffix, code) in [
            ("[A", Up),
            ("OD", Left),
            ("[C", Right),
            ("[Z", BackTab),
            ("[5~", PageUp),
            ("[6~", PageDown),
            ("OP", F(1)),
            ("OR", F(3)),
            ("[[E", F(5)),
            ("[24~", F(12)),
            ("[1;2P", F(13)),
            ("[15;2~", F(17)),
            ("[24;2~", F(24)),
        ] {
            let mut input = fragment(suffix);
            let mut waits = Vec::new();
            let got = Reader::default()
                .next_with(None, |timeout| {
                    waits.push(timeout);
                    Ok(input.next())
                })
                .unwrap();
            let Some(Event::Key(key)) = got else {
                panic!("{suffix}")
            };
            assert_eq!(translate(key).unwrap().code, code, "{suffix}");
            assert_eq!(waits.len(), suffix.len() + 1);
            assert_eq!(waits[0], None);
            let mut remaining = ESC_WAIT;
            for wait in &waits[1..] {
                assert!(wait.unwrap() <= remaining);
                remaining = wait.unwrap();
            }
        }
    }

    #[test]
    fn escape_is_delivered_and_the_next_event_survives_a_screen_change() {
        let esc = Event::Key(KeyCode::Esc.into());
        for next in [
            None,
            Some(Event::Resize(132, 27)),
            Some(Event::Paste("[B7\r".into())),
            Some(Event::Key(KeyEvent::new(
                KeyCode::Char('c'),
                KeyModifiers::CONTROL,
            ))),
            Some(Event::Key(KeyCode::Char('7').into())),
        ] {
            let mut input = [Some(esc.clone()), next.clone()].into_iter();
            let mut reader = Reader::default();
            assert_eq!(
                reader
                    .next_with(None, |_| Ok(input.next().unwrap()))
                    .unwrap(),
                Some(esc.clone())
            );
            if next.is_some() {
                assert_eq!(
                    reader
                        .next_with(None, |_| panic!("read past pending event"))
                        .unwrap(),
                    next
                );
            }
        }
    }

    #[test]
    fn truncated_unrecognised_and_non_key_sequences_do_not_cancel_or_execute() {
        for suffix in [
            "[", "O", "[24", "[1;5D", "[99~", "[1;2R", "[+11~", "[9999999",
        ] {
            let mut input = fragment(suffix);
            let got = Reader::default().next_with(None, |_| Ok(input.next()));
            assert_eq!(got.unwrap(), None, "{suffix}");
        }
    }

    #[test]
    fn split_paste_cannot_inject_commands_after_a_dialog_returns() {
        let mut input = fragment("[200~CALL").chain([Event::Key(KeyCode::Enter.into())]);
        let mut reader = Reader::default();
        assert!(reader.next_with(None, |_| Ok(input.next())).is_err());
        assert!(
            reader
                .next_with(None, |_| panic!("paste body read as input"))
                .is_err()
        );
    }

    #[test]
    fn complete_key_and_paste_have_no_lookahead() {
        for expected in [
            Event::Key(KeyCode::Down.into()),
            Event::Paste("\x1b[B7\r".into()),
        ] {
            let mut available = Some(expected.clone());
            assert_eq!(
                Reader::default()
                    .next_with(None, |wait| {
                        assert_eq!(wait, None);
                        Ok(Some(available.take().unwrap()))
                    })
                    .unwrap(),
                Some(expected)
            );
        }
    }

    #[test]
    fn shifted_function_keys_reach_the_second_bank_without_double_translation() {
        for number in 1..=12 {
            let key = KeyEvent::new(KeyCode::F(number), KeyModifiers::SHIFT);
            let translated = translate(key).unwrap();
            assert_eq!(translated.code, KeyCode::F(number + 12));
            assert_eq!(translate(translated).unwrap(), translated);
        }
        assert_eq!(
            translate(KeyEvent::new(KeyCode::Tab, KeyModifiers::SHIFT))
                .unwrap()
                .code,
            KeyCode::BackTab
        );
    }
    #[test]
    fn releases_do_not_execute_commands_twice() {
        let mut key = KeyEvent::from(KeyCode::Enter);
        key.kind = KeyEventKind::Release;
        assert!(translate(key).is_none());
    }
}
