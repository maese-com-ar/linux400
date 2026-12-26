use ratatui::{
    Frame,
    layout::Rect,
    text::{Line, Span},
    widgets::{Paragraph, TableState},
};

use crate::style::*;
use crate::widgets::ellipsize;

/// A reusable paginated table widget that replaces the duplicated
/// `Table`+`TableState` pattern found in ObjectBrowser, WorkManagement,
/// SpoolOutq and WrkMbrPdm.
///
/// Features:
/// - Column headers with configurable widths
/// - Numeric options on individual rows
/// - Selection highlight
/// - Scroll with page up/down
/// - Auto-selects first row when non-empty
pub struct SubfileTable {
    headers: Vec<String>,
    widths: Vec<u16>,
    rows: Vec<Vec<String>>,
    state: TableState,
    title: Option<String>,
    options: Vec<String>,
    page_size: usize,
    #[cfg(feature = "terminal-5250")]
    device_area: Rect,
}

impl SubfileTable {
    pub fn new(headers: Vec<impl Into<String>>, widths: Vec<u16>) -> Self {
        Self {
            headers: headers.into_iter().map(Into::into).collect(),
            widths,
            rows: Vec::new(),
            state: TableState::default(),
            title: None,
            options: Vec::new(),
            page_size: 10,
            #[cfg(feature = "terminal-5250")]
            device_area: Rect::default(),
        }
    }

    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn set_widths(&mut self, widths: Vec<u16>) {
        self.widths = widths;
    }

    /// Replace all rows. Auto-selects the first row if available.
    pub fn set_rows(&mut self, rows: Vec<Vec<String>>) {
        self.rows = rows;
        self.options = vec![String::new(); self.rows.len()];
        if self.rows.is_empty() {
            self.state.select(None);
        } else if self.state.selected().is_none() {
            self.state.select(Some(0));
        } else if let Some(index) = self.state.selected()
            && index >= self.rows.len()
        {
            self.state.select(Some(self.rows.len().saturating_sub(1)));
        }
    }

    /// Get the currently selected row index.
    pub fn selected(&self) -> Option<usize> {
        self.state.selected()
    }

    /// Get the data of the currently selected row.
    pub fn selected_row(&self) -> Option<&Vec<String>> {
        self.state.selected().and_then(|index| self.rows.get(index))
    }

    /// Move selection up by one row.
    pub fn select_prev(&mut self) {
        if let Some(current) = self.state.selected() {
            self.state.select(Some(current.saturating_sub(1)));
        }
    }

    /// Move selection down by one row.
    pub fn select_next(&mut self) {
        if let Some(current) = self.state.selected() {
            let max = self.rows.len().saturating_sub(1);
            self.state.select(Some(current.saturating_add(1).min(max)));
        }
    }

    /// Move selection up by a page.
    pub fn page_up(&mut self) {
        if let Some(current) = self.state.selected() {
            self.state
                .select(Some(current.saturating_sub(self.page_size)));
        }
    }

    /// Move selection down by a page.
    pub fn page_down(&mut self) {
        if let Some(current) = self.state.selected() {
            let max = self.rows.len().saturating_sub(1);
            self.state
                .select(Some(current.saturating_add(self.page_size).min(max)));
        }
    }

    /// Total number of rows.
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// Whether the table is empty.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn select(&mut self, index: usize) {
        if index < self.rows.len() {
            self.state.select(Some(index));
        }
    }

    /// Edit numeric options without executing them. Return true when consumed.
    pub fn edit_option(&mut self, key: crossterm::event::KeyEvent) -> bool {
        use crossterm::event::{KeyCode, KeyModifiers};
        if self.headers.first().is_none_or(|header| header != "Opt") {
            return false;
        }
        if key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            return false;
        }
        let value = self
            .state
            .selected()
            .and_then(|index| self.options.get_mut(index));
        match key.code {
            KeyCode::Char(c) if c.is_ascii_digit() => {
                if let Some(value) = value
                    && value.len() < 2
                {
                    value.push(c);
                }
                true
            }
            KeyCode::Backspace | KeyCode::Delete => {
                if let Some(value) = value {
                    value.pop();
                }
                true
            }
            _ => false,
        }
    }

    pub fn has_options(&self) -> bool {
        self.options.iter().any(|option| !option.is_empty())
    }

    /// Snapshot every entered option in display order before refreshing any rows.
    pub fn take_options(&mut self) -> Vec<(usize, String)> {
        self.options
            .iter_mut()
            .enumerate()
            .filter_map(|(index, value)| {
                (!value.is_empty()).then(|| (index, std::mem::take(value)))
            })
            .collect()
    }

    /// Collect an option in the unprotected Opt field; Enter submits it.
    pub fn confirm_option(
        &mut self,
        key: crossterm::event::KeyEvent,
    ) -> Option<crossterm::event::KeyEvent> {
        use crossterm::event::{KeyCode, KeyEvent};
        if self.headers.first().is_none_or(|header| header != "Opt") {
            return Some(key);
        }
        let selected = self.state.selected();
        match key.code {
            KeyCode::Char(c) if c.is_ascii_digit() => {
                if let Some(value) = selected.and_then(|index| self.options.get_mut(index))
                    && value.len() < 2
                {
                    value.push(c);
                }
                None
            }
            KeyCode::Backspace | KeyCode::Delete => {
                if let Some(value) = selected.and_then(|index| self.options.get_mut(index)) {
                    value.pop();
                }
                None
            }
            KeyCode::Enter => {
                let index = self.options.iter().position(|value| !value.is_empty())?;
                self.state.select(Some(index));
                let value = std::mem::take(&mut self.options[index]);
                let code = if value == "12" {
                    KeyCode::F(6)
                } else if value.len() == 1 {
                    KeyCode::Char(value.chars().next()?)
                } else {
                    KeyCode::Null
                };
                Some(KeyEvent::from(code))
            }
            _ => Some(key),
        }
    }

    #[cfg(feature = "terminal-5250")]
    pub(crate) fn device_fields(&self) -> Vec<crate::app::block::Input> {
        let area = self.device_area;
        if area.height < 3
            || area.width < 4
            || self.headers.first().is_none_or(|h| h != "Opt")
            || self.widths.first().is_none_or(|width| *width < 2)
        {
            return Vec::new();
        }
        let first = self.selected().unwrap_or(0) / self.page_size * self.page_size;
        self.options
            .iter()
            .enumerate()
            .skip(first)
            .take(self.page_size)
            .map(|(id, value)| crate::app::block::Input {
                id,
                numeric: true,
                row: area.y + 2 + (id - first) as u16,
                col: area.x + 2,
                width: 2,
                cursor: (self.selected() == Some(id)).then_some(value.len()),
                value: value.clone(),
            })
            .collect()
    }

    #[cfg(feature = "terminal-5250")]
    pub(crate) fn device_edit(&mut self, id: usize, value: Option<&str>, focus: bool) {
        if let Some(value) = value {
            self.options[id] = value.trim().into();
        }
        if focus {
            self.select(id);
        }
    }

    pub fn render(&mut self, frame: &mut Frame, area: Rect) {
        #[cfg(feature = "terminal-5250")]
        {
            self.device_area = area;
        }
        if area.height < 3 || area.width == 0 {
            return;
        }
        self.page_size = usize::from(area.height - 2);
        let first = self.selected().unwrap_or(0) / self.page_size * self.page_size;
        let draw_row =
            |frame: &mut Frame, row: u16, values: &[String], header: bool, selected: bool| {
                let mut spans = Vec::new();
                for (index, value) in values.iter().enumerate() {
                    let width = usize::from(self.widths.get(index).copied().unwrap_or(12));
                    let text = ellipsize(value, width);
                    let style = if header {
                        STYLE_TABLE_HEADER
                    } else if index == 0 && self.headers.first().is_some_and(|h| h == "Opt") {
                        if selected {
                            STYLE_INPUT_ACTIVE
                        } else {
                            STYLE_INPUT_PROTECTED
                        }
                    } else if index == 0 && selected {
                        STYLE_TITLE
                    } else {
                        STYLE_NORMAL
                    };
                    spans.push(Span::styled(format!("{text:<width$} "), style));
                }
                frame.render_widget(
                    Paragraph::new(Line::from(spans)).style(STYLE_NORMAL),
                    Rect::new(area.x + 1, area.y + row, area.width.saturating_sub(1), 1),
                );
            };
        draw_row(frame, 0, &self.headers, true, false);
        for (index, row) in self
            .rows
            .iter()
            .enumerate()
            .skip(first)
            .take(self.page_size)
        {
            let mut values = row.clone();
            if self.headers.first().is_some_and(|h| h == "Opt") && !values.is_empty() {
                values[0] = self.options[index].clone();
            }
            draw_row(
                frame,
                (index - first) as u16 + 1,
                &values,
                false,
                self.selected() == Some(index),
            );
        }
        let footer = if first + self.page_size >= self.rows.len() {
            "Bottom"
        } else {
            "More..."
        };
        frame.render_widget(
            Paragraph::new(footer).style(STYLE_NORMAL),
            Rect::new(
                area.right().saturating_sub(8),
                area.bottom() - 1,
                8.min(area.width),
                1,
            ),
        );
        if let Some(index) = self.selected()
            && index >= first
            && index < first + self.page_size
        {
            let offset = if self.headers.first().is_some_and(|h| h == "Opt") {
                self.options[index].len() as u16
            } else {
                0
            };
            frame.set_cursor_position((area.x + 1 + offset, area.y + 1 + (index - first) as u16));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn option_is_visible_and_requires_enter() {
        use crossterm::event::{KeyCode, KeyEvent};
        let mut table = SubfileTable::new(vec!["Opt", "Object"], vec![3, 10]);
        table.set_rows(vec![vec!["".into(), "TEST".into()]]);
        assert!(
            table
                .confirm_option(KeyEvent::from(KeyCode::Char('4')))
                .is_none()
        );
        assert_eq!(table.options[0], "4");
        assert_eq!(
            table
                .confirm_option(KeyEvent::from(KeyCode::Enter))
                .unwrap()
                .code,
            KeyCode::Char('4')
        );
        assert!(table.options[0].is_empty());
        assert!(
            table
                .confirm_option(KeyEvent::from(KeyCode::Enter))
                .is_none()
        );
    }
    #[test]
    fn rendered_height_controls_page_navigation() {
        let mut table = SubfileTable::new(vec!["Object"], vec![10]);
        table.set_rows((0..30).map(|i| vec![i.to_string()]).collect());
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 16)).unwrap();
        terminal
            .draw(|frame| table.render(frame, frame.area()))
            .unwrap();
        table.page_down();
        assert_eq!(table.selected(), Some(14));
        table.page_up();
        assert_eq!(table.selected(), Some(0));
    }

    #[test]
    fn auto_selects_first_row() {
        let mut table = SubfileTable::new(vec!["A", "B"], vec![10, 10]);
        table.set_rows(vec![vec!["1".to_string(), "2".to_string()]]);
        assert_eq!(table.selected(), Some(0));
    }

    #[test]
    fn empty_table_has_no_selection() {
        let mut table = SubfileTable::new(vec!["A"], vec![10]);
        table.set_rows(vec![]);
        assert_eq!(table.selected(), None);
    }

    #[test]
    fn navigation_clamps_to_bounds() {
        let mut table = SubfileTable::new(vec!["A"], vec![10]);
        table.set_rows(vec![
            vec!["a".to_string()],
            vec!["b".to_string()],
            vec!["c".to_string()],
        ]);

        table.select_prev(); // already at 0
        assert_eq!(table.selected(), Some(0));

        table.select_next();
        table.select_next();
        assert_eq!(table.selected(), Some(2));

        table.select_next(); // clamps at 2
        assert_eq!(table.selected(), Some(2));
    }

    #[test]
    fn page_navigation() {
        let mut table = SubfileTable::new(vec!["A"], vec![10]);
        let rows: Vec<Vec<String>> = (0..25).map(|i| vec![i.to_string()]).collect();
        table.set_rows(rows);

        table.page_down();
        assert_eq!(table.selected(), Some(10));

        table.page_down();
        assert_eq!(table.selected(), Some(20));

        table.page_down(); // clamps to 24
        assert_eq!(table.selected(), Some(24));

        table.page_up();
        assert_eq!(table.selected(), Some(14));
    }

    #[test]
    fn selection_clamps_when_rows_shrink() {
        let mut table = SubfileTable::new(vec!["A"], vec![10]);
        table.set_rows(vec![vec!["a".to_string()], vec!["b".to_string()]]);
        table.select_next(); // at index 1
        assert_eq!(table.selected(), Some(1));

        table.set_rows(vec![vec!["a".to_string()]]); // shrink
        assert_eq!(table.selected(), Some(0)); // clamped
    }

    #[test]
    fn table_cells_are_ellipsized_to_column_width() {
        assert_eq!(ellipsize("ABCDEFGHIJK", 8), "ABCDE...");
    }
    #[test]
    fn options_survive_paging_and_are_snapshotted_together() {
        use crossterm::event::{KeyCode, KeyEvent};
        let mut table = SubfileTable::new(vec!["Opt", "Name"], vec![3, 12]);
        table.set_rows(
            (0..30)
                .map(|i| vec![String::new(), i.to_string()])
                .collect(),
        );
        table.edit_option(KeyEvent::from(KeyCode::Char('5')));
        table.page_down();
        table.edit_option(KeyEvent::from(KeyCode::Char('1')));
        table.edit_option(KeyEvent::from(KeyCode::Char('4')));
        assert_eq!(
            table.take_options(),
            vec![(0, "5".into()), (10, "14".into())]
        );
        assert!(table.take_options().is_empty());
    }

    #[test]
    fn lists_without_options_show_the_selected_row_and_cursor() {
        let mut table = SubfileTable::new(vec!["Source file"], vec![20]);
        table.set_rows(vec![vec!["QCLSRC".into()], vec!["QCSRC".into()]]);
        table.select_next();
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
        terminal
            .draw(|frame| table.render(frame, frame.area()))
            .unwrap();
        assert_eq!(
            terminal.backend().buffer()[(1, 1)].fg,
            ratatui::style::Color::Green
        );
        assert_eq!(
            terminal.backend().buffer()[(1, 2)].fg,
            ratatui::style::Color::White
        );
        let position =
            ratatui::backend::Backend::get_cursor_position(terminal.backend_mut()).unwrap();
        assert_eq!(position, ratatui::layout::Position::new(1, 2));
    }
}
