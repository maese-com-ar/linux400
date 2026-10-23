use crate::{AdapterError, keyboard};
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use l400_dspf::Event;

/// Translate an already decoded terminal key. No reading/polling or application
/// dispatch: callers retain their existing typed/business validation path.
pub fn translate_key(key: KeyEvent) -> Result<Option<Event>, AdapterError> {
    let Some(mut key) = keyboard::translate(key) else {
        return Ok(None);
    };
    // Crossterm backends may report Shift+Tab either as Tab+SHIFT or BackTab+SHIFT.
    if key.code == KeyCode::BackTab && key.modifiers == KeyModifiers::SHIFT {
        key.modifiers = KeyModifiers::NONE;
    }
    let text_shift = matches!(key.code, KeyCode::Char(_)) && key.modifiers == KeyModifiers::SHIFT;
    if !key.modifiers.is_empty() && !text_shift {
        return Err(AdapterError("Unsupported DSPF key modifiers".into()));
    }
    let event = match key.code {
        KeyCode::Char(c) if c.is_ascii() && !c.is_ascii_control() => Event::Character(c),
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
        KeyCode::F(number @ 1..=24) => Event::Function(number),
        _ => return Err(AdapterError("Unsupported DSPF key; use printable ASCII, Backspace, Tab/Shift+Tab, row navigation, Enter or F1..F24 (validated by the display)".into())),
    };
    // Key repeat edits/navigates, but must not submit or close a subsequent form.
    if key.kind == KeyEventKind::Repeat && matches!(event, Event::Enter | Event::Function(_)) {
        return Ok(None);
    }
    Ok(Some(event))
}
