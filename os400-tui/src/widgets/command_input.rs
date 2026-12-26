use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{
    Frame,
    layout::Rect,
    text::{Line, Span},
    widgets::Paragraph,
};

use crate::keyboard::{FieldAction, field_action};
use crate::style::*;

/// Command lines insert by default. Keep byte offsets for the grammar and
/// use display columns for horizontal scrolling.
#[derive(Clone, Copy, Default)]
pub(crate) struct EditMode {
    pub overwrite: bool,
}

impl EditMode {
    pub fn apply(&mut self, action: FieldAction, value: &mut String, cursor: &mut usize) {
        match action {
            FieldAction::ToggleInsert => self.overwrite = !self.overwrite,
            FieldAction::Reset => self.overwrite = false,
            FieldAction::EraseEnd | FieldAction::Exit => {
                value.truncate(*cursor);
                if action == FieldAction::Exit {
                    *cursor = 0;
                    self.overwrite = false;
                }
            }
            FieldAction::Ignore => {}
        }
    }

    pub fn write(&self, value: &mut String, cursor: &mut usize, c: char, limit: usize) -> bool {
        let end = if self.overwrite {
            next_boundary(value, *cursor)
        } else {
            *cursor
        };
        if c.is_control() || value.len() - (end - *cursor) + c.len_utf8() > limit {
            return false;
        }
        value.replace_range(*cursor..end, c.encode_utf8(&mut [0; 4]));
        *cursor += c.len_utf8();
        true
    }
}

pub(crate) fn viewport(value: &str, cursor: usize, width: usize) -> (String, usize) {
    use unicode_segmentation::UnicodeSegmentation;
    use unicode_width::UnicodeWidthStr;
    if width == 0 {
        return (String::new(), 0);
    }
    let mut start = cursor;
    let mut column = 0;
    for (index, g) in value[..cursor].grapheme_indices(true).rev() {
        let cells = g.width();
        if column + cells >= width {
            break;
        }
        start = index;
        column += cells;
    }
    let mut display = String::new();
    let mut available = width;
    for glyph in value[start..].graphemes(true) {
        let cells = glyph.width();
        if cells > available {
            break;
        }
        display.push_str(glyph);
        available -= cells;
    }
    display.extend(std::iter::repeat_n(' ', available));
    (display, column)
}

/// An embeddable single-line command input with Tab-autocompletion from `*CMD` metadata.
///
/// Can be placed at the bottom of any screen to allow the operator to type
/// commands without leaving the current context.
pub struct CommandInput {
    pub(crate) mode: EditMode,
    /// Current input text.
    pub value: String,
    /// Cursor position (byte offset, always kept on a UTF-8 boundary).
    pub cursor: usize,
    /// Whether the widget is currently focused / active.
    pub active: bool,
    /// Autocompletion candidates (populated on Tab).
    candidates: Vec<String>,
    /// Index into candidates cycle.
    candidate_index: usize,
}

impl CommandInput {
    pub fn new() -> Self {
        Self {
            mode: EditMode::default(),
            value: String::new(),
            cursor: 0,
            active: false,
            candidates: Vec::new(),
            candidate_index: 0,
        }
    }

    /// Handle a key event. Returns `Some(command)` when Enter is pressed
    /// with a non-empty command. Returns `None` otherwise.
    pub fn handle_key(&mut self, key: KeyEvent) -> Option<String> {
        if let Some(action) = field_action(key) {
            self.mode.apply(action, &mut self.value, &mut self.cursor);
            self.candidates.clear();
            return None;
        }
        match key.code {
            KeyCode::Enter => {
                let cmd = self.value.trim().to_string();
                if cmd.is_empty() {
                    return None;
                }
                self.clear();
                Some(cmd)
            }
            KeyCode::Char(c) if (key.modifiers - KeyModifiers::SHIFT).is_empty() => {
                self.candidates.clear();
                self.mode
                    .write(&mut self.value, &mut self.cursor, c, usize::MAX);
                None
            }
            KeyCode::Backspace => {
                self.candidates.clear();
                if self.cursor > 0 {
                    self.cursor = prev_boundary(&self.value, self.cursor);
                    self.value.remove(self.cursor);
                }
                None
            }
            KeyCode::Delete => {
                self.candidates.clear();
                if self.cursor < self.value.len() {
                    self.value.remove(self.cursor);
                }
                None
            }
            KeyCode::Left => {
                self.cursor = prev_boundary(&self.value, self.cursor);
                None
            }
            KeyCode::Right => {
                self.cursor = next_boundary(&self.value, self.cursor);
                None
            }
            KeyCode::Home => {
                self.cursor = 0;
                None
            }
            KeyCode::End => {
                self.cursor = self.value.len();
                None
            }
            KeyCode::Tab => {
                self.autocomplete();
                None
            }
            _ => None,
        }
    }

    /// Cycle through autocompletion candidates from `COMMAND_METADATA`.
    fn autocomplete(&mut self) {
        if self.candidates.is_empty() {
            let prefix = self.value.trim().to_uppercase();
            if prefix.is_empty() {
                return;
            }
            self.candidates = l400::COMMAND_METADATA
                .iter()
                .filter(|meta| meta.name.starts_with(&prefix))
                .map(|meta| meta.name.to_string())
                .collect();
            self.candidate_index = 0;
        } else {
            self.candidate_index = (self.candidate_index + 1) % self.candidates.len();
        }

        if let Some(candidate) = self.candidates.get(self.candidate_index) {
            self.value = candidate.clone();
            self.cursor = self.value.len();
        }
    }

    /// Clear the input.
    pub fn clear(&mut self) {
        self.mode = EditMode::default();
        self.value.clear();
        self.cursor = 0;
        self.candidates.clear();
    }

    /// Render the command input as a single-line prompt.
    pub fn render(&self, frame: &mut Frame, area: Rect) {
        let prompt_style = if self.active {
            STYLE_INPUT_ACTIVE
        } else {
            STYLE_INPUT_PROTECTED
        };

        let width = area.width as usize;
        let prefix = if self.mode.overwrite {
            "OVR> "
        } else {
            "===> "
        };
        let prefix_len = prefix.len();
        let available = width.saturating_sub(prefix_len);
        let (display, visible_cursor) = viewport(&self.value, self.cursor, available);

        let spans = vec![
            Span::styled(prefix, STYLE_NORMAL),
            Span::styled(display, prompt_style),
        ];

        frame.render_widget(Paragraph::new(Line::from(spans)), area);

        if self.active {
            let cursor_x = area.x + prefix_len as u16 + visible_cursor as u16;
            if cursor_x < area.x + area.width {
                frame.set_cursor_position((cursor_x, area.y));
            }
        }
    }
}

fn prev_boundary(value: &str, cursor: usize) -> usize {
    value[..cursor]
        .char_indices()
        .last()
        .map(|(index, _)| index)
        .unwrap_or(0)
}

fn next_boundary(value: &str, cursor: usize) -> usize {
    value[cursor..]
        .char_indices()
        .nth(1)
        .map(|(index, _)| cursor + index)
        .unwrap_or(value.len())
}

impl Default for CommandInput {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyModifiers;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn enter_returns_command_and_clears() {
        let mut input = CommandInput::new();
        input.value = "WRKOBJ".to_string();
        input.cursor = 6;
        let result = input.handle_key(key(KeyCode::Enter));
        assert_eq!(result.as_deref(), Some("WRKOBJ"));
        assert!(input.value.is_empty());
        assert_eq!(input.cursor, 0);
    }

    #[test]
    fn enter_on_empty_returns_none() {
        let mut input = CommandInput::new();
        assert_eq!(input.handle_key(key(KeyCode::Enter)), None);
    }

    #[test]
    fn overwrite_and_exit_keep_utf8_and_do_not_submit() {
        let mut input = CommandInput::new();
        for c in "AéZ".chars() {
            input.handle_key(key(KeyCode::Char(c)));
        }
        input.handle_key(key(KeyCode::Home));
        input.handle_key(key(KeyCode::Right));
        input.handle_key(key(KeyCode::Insert));
        input.handle_key(key(KeyCode::Char('界')));
        assert_eq!(input.value, "A界Z");
        assert!(input.mode.overwrite);
        for (letter, expected, cursor) in [('e', "A界", 4), ('r', "A界", 4), ('k', "A界", 0)] {
            assert_eq!(
                input.handle_key(KeyEvent::new(KeyCode::Char(letter), KeyModifiers::CONTROL)),
                None
            );
            assert_eq!((input.value.as_str(), input.cursor), (expected, cursor));
        }
        assert!(!input.mode.overwrite);
        input.handle_key(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::CONTROL));
        assert_eq!(input.value, "A界");
    }

    #[test]
    fn viewport_uses_terminal_cells_and_leaves_a_cursor_column() {
        assert_eq!(viewport("A界Z", 4, 5), ("A界Z ".into(), 3));
        assert_eq!(viewport("A界Z", 4, 3), ("界Z".into(), 2));
        assert_eq!(viewport("A界Z", 5, 3), ("Z  ".into(), 1));
        let accented = "e\u{301}";
        assert_eq!(
            viewport(accented, accented.len(), 2),
            (format!("{accented} "), 1)
        );
        assert_eq!(viewport("A", 1, 0), (String::new(), 0));
    }

    #[test]
    fn typing_preserves_literal_case() {
        let mut input = CommandInput::new();
        input.handle_key(key(KeyCode::Char('w')));
        input.handle_key(key(KeyCode::Char('r')));
        input.handle_key(key(KeyCode::Char('k')));
        assert_eq!(input.value, "wrk");
    }

    #[test]
    fn backspace_deletes_before_cursor() {
        let mut input = CommandInput::new();
        input.value = "ABC".to_string();
        input.cursor = 3;
        input.handle_key(key(KeyCode::Backspace));
        assert_eq!(input.value, "AB");
    }

    #[test]
    fn unicode_editing_keeps_cursor_on_char_boundary() {
        let mut input = CommandInput::new();
        input.handle_key(key(KeyCode::Char('ñ')));
        input.handle_key(key(KeyCode::Char('A')));
        input.handle_key(key(KeyCode::Left));
        input.handle_key(key(KeyCode::Backspace));
        assert_eq!(input.value, "A");
        assert!(input.value.is_char_boundary(input.cursor));
    }

    #[test]
    fn tab_autocompletes_from_metadata() {
        let mut input = CommandInput::new();
        input.value = "WRKOBJ".to_string();
        input.cursor = 6;
        input.handle_key(key(KeyCode::Tab));
        // Should match at least WRKOBJ from COMMAND_METADATA
        assert!(input.value.starts_with("WRKOBJ"));
    }

    #[test]
    fn delete_removes_char_at_cursor() {
        let mut input = CommandInput::new();
        input.value = "ABC".to_string();
        input.cursor = 1;
        input.handle_key(key(KeyCode::Delete));
        assert_eq!(input.value, "AC");
    }

    #[test]
    fn delete_at_end_does_nothing() {
        let mut input = CommandInput::new();
        input.value = "ABC".to_string();
        input.cursor = 3;
        input.handle_key(key(KeyCode::Delete));
        assert_eq!(input.value, "ABC");
    }

    #[test]
    fn left_arrow_moves_cursor_left() {
        let mut input = CommandInput::new();
        input.value = "ABC".to_string();
        input.cursor = 2;
        input.handle_key(key(KeyCode::Left));
        assert_eq!(input.cursor, 1);
    }

    #[test]
    fn right_arrow_moves_cursor_right() {
        let mut input = CommandInput::new();
        input.value = "ABC".to_string();
        input.cursor = 1;
        input.handle_key(key(KeyCode::Right));
        assert_eq!(input.cursor, 2);
    }

    #[test]
    fn left_arrow_at_beginning_stays() {
        let mut input = CommandInput::new();
        input.value = "ABC".to_string();
        input.cursor = 0;
        input.handle_key(key(KeyCode::Left));
        assert_eq!(input.cursor, 0);
    }

    #[test]
    fn right_arrow_at_end_stays() {
        let mut input = CommandInput::new();
        input.value = "ABC".to_string();
        input.cursor = 3;
        input.handle_key(key(KeyCode::Right));
        assert_eq!(input.cursor, 3);
    }

    #[test]
    fn home_moves_cursor_to_beginning() {
        let mut input = CommandInput::new();
        input.value = "ABC".to_string();
        input.cursor = 2;
        input.handle_key(key(KeyCode::Home));
        assert_eq!(input.cursor, 0);
    }

    #[test]
    fn end_moves_cursor_to_end() {
        let mut input = CommandInput::new();
        input.value = "ABC".to_string();
        input.cursor = 1;
        input.handle_key(key(KeyCode::End));
        assert_eq!(input.cursor, 3);
    }

    #[test]
    fn insert_char_in_middle() {
        let mut input = CommandInput::new();
        input.value = "ABC".to_string();
        input.cursor = 1;
        input.handle_key(key(KeyCode::Char('X')));
        assert_eq!(input.value, "AXBC");
        assert_eq!(input.cursor, 2);
    }

    #[test]
    fn backspace_clears_candidates() {
        let mut input = CommandInput::new();
        input.value = "WRK".to_string();
        input.cursor = 3;
        input.handle_key(key(KeyCode::Tab)); // Populate candidates
        assert!(!input.candidates.is_empty());
        input.handle_key(key(KeyCode::Backspace)); // Should clear candidates
        assert!(input.candidates.is_empty());
    }
}
