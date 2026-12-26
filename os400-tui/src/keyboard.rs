//! Terminal key translation shared by every display.
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

/// These keys belong to a writable field. Do not turn them into text, a tab,
/// or a submission when the display has no editable target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FieldAction {
    EraseEnd,
    Exit,
    ToggleInsert,
    Reset,
    Ignore,
}

pub(crate) fn field_action(key: KeyEvent) -> Option<FieldAction> {
    let action = match (key.code, key.modifiers) {
        (KeyCode::Char('e'), KeyModifiers::CONTROL) => FieldAction::EraseEnd,
        (KeyCode::Char('k'), KeyModifiers::CONTROL) => FieldAction::Exit,
        (KeyCode::Insert, KeyModifiers::NONE) => FieldAction::ToggleInsert,
        (KeyCode::Char('r'), KeyModifiers::CONTROL) => FieldAction::Reset,
        _ => return None,
    };
    Some(if key.kind == KeyEventKind::Press {
        action
    } else {
        FieldAction::Ignore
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
    #[test]
    fn field_actions_belong_to_one_press_and_preserve_plain_characters() {
        for (c, action) in [
            ('e', FieldAction::EraseEnd),
            ('k', FieldAction::Exit),
            ('r', FieldAction::Reset),
        ] {
            let mut key = KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL);
            assert_eq!(field_action(key), Some(action));
            for kind in [KeyEventKind::Repeat, KeyEventKind::Release] {
                key.kind = kind;
                assert_eq!(field_action(key), Some(FieldAction::Ignore));
            }
            assert_eq!(field_action(KeyCode::Char(c).into()), None);
        }
        assert_eq!(
            field_action(KeyCode::Insert.into()),
            Some(FieldAction::ToggleInsert)
        );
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
