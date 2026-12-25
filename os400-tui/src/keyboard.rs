//! Terminal key translation shared by every display.
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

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
