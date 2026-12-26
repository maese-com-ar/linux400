use crate::{AdapterError, keyboard};
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use keyboard::FieldAction;
use l400_dspf::Event;

/// Translate an already decoded terminal key. No reading/polling or application
/// dispatch: callers retain their existing typed/business validation path.
pub fn translate_key(key: KeyEvent) -> Result<Option<Event>, AdapterError> {
    let Some(mut key) = keyboard::translate(key) else {
        return Ok(None);
    };
    if let Some(edit) = keyboard::field_action(key) {
        return Ok(match edit {
            FieldAction::Ignore => None,
            FieldAction::ToggleInsert => Some(Event::Insert),
            FieldAction::Reset => Some(Event::Reset),
            FieldAction::EraseEnd => Some(Event::EraseEnd),
            FieldAction::Exit => Some(Event::FieldExit),
        });
    }
    let sign = match (key.code, key.modifiers) {
        (KeyCode::Char('x'), KeyModifiers::CONTROL) => Some(Event::FieldPlus),
        (KeyCode::Char('m'), KeyModifiers::ALT) => Some(Event::FieldMinus),
        _ => None,
    };
    if sign.is_some() {
        return Ok(sign.filter(|_| key.kind == KeyEventKind::Press));
    }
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
        KeyCode::Left => Event::Left,
        KeyCode::Right => Event::Right,
        KeyCode::Delete => Event::Delete,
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
        _ => return Err(AdapterError("Unsupported display key. Use printable ASCII, field editing, navigation, Enter or F1 through F24.".into())),
    };
    // Key repeat edits/navigates, but must not submit or close a subsequent form.
    if key.kind == KeyEventKind::Repeat && matches!(event, Event::Enter | Event::Function(_)) {
        return Ok(None);
    }
    Ok(Some(event))
}
