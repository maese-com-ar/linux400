//! The list stays compact. Option 5 displays complete, escaped values.
use super::{DEFAULT_PF_MEMBER, DspPfm, Mode};
use crate::{
    screens::classic,
    style::*,
    widgets::{
        HelpBar, ellipsize,
        help_bar::{CpfMessage, HelpAction},
        text::wrapped_rows,
    },
};
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    widgets::{Row, Table},
};

impl DspPfm {
    pub(super) fn draw(&mut self, frame: &mut Frame) {
        let area = crate::screens::screen_area(frame);
        let parts = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(5),
                Constraint::Min(1),
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Length(2),
            ])
            .split(area);
        let detail = matches!(self.mode, Mode::Detail(_));
        let title = if detail {
            "Display Record"
        } else {
            "Display Physical File Member"
        };
        classic::title(frame, area, "DSPPFM", title);
        let width = usize::from(area.width.saturating_sub(2));
        let member = if self.selection.member == "*FIRST" {
            DEFAULT_PF_MEMBER
        } else {
            &self.selection.member
        };
        let heading = format!(
            "File: {} MBR({member}) Count({})",
            self.selection.file,
            self.visible.len()
        );
        classic::line(frame, area, 1, 1, ellipsize(&heading, width), STYLE_NORMAL);
        let lock = if self.selection.update {
            "*UPDATE"
        } else {
            "*NONE"
        };
        let rrn = self
            .selected()
            .map_or(String::new(), |row| row.rrn.to_string());
        classic::line(
            frame,
            area,
            2,
            1,
            format!("LOCK({lock})    Relative record number . . : {rrn}"),
            STYLE_NORMAL,
        );

        let footer = if let Mode::Detail(start) = self.mode {
            self.detail(frame, parts[1], start)
        } else {
            if self.mode == Mode::Browse {
                let filter = self
                    .filter
                    .as_ref()
                    .map(|(k, v)| format!("{k}={v}"))
                    .unwrap_or_else(|| "*ALL".into());
                classic::line(
                    frame,
                    area,
                    3,
                    1,
                    ellipsize(format!("Filter . . . : {filter}"), width),
                    STYLE_NORMAL,
                );
                let choices = if self.lf_detail.is_some() {
                    "5=Display"
                } else {
                    "2=Edit   5=Display"
                };
                classic::line(frame, area, 4, 1, choices, STYLE_NORMAL);
            } else {
                let label = match self.mode {
                    Mode::Filter => "Filter FIELD=VALUE",
                    _ if self.session.uses_runtime() => "Edit record values (JSON)",
                    _ => "Edit KEY DATA",
                };
                classic::line(frame, area, 3, 1, label, STYLE_NORMAL);
                self.input.render(frame, classic::field_area(area, 4, 1));
            }
            self.table(frame, parts[1])
        };
        classic::line(frame, parts[2], 0, 1, footer, STYLE_NORMAL);
        CpfMessage::from_status(self.status.clone()).render(frame, parts[3]);
        let actions = match self.mode {
            Mode::Detail(_) => vec![
                HelpAction::new("F1", "Help"),
                HelpAction::new("PgUp/PgDn", "Page"),
                HelpAction::new("F12", "Return"),
            ],
            Mode::Edit | Mode::Filter => vec![
                HelpAction::new("F1", "Help"),
                HelpAction::new("Enter", "Apply"),
                HelpAction::new("Insert", "Mode"),
                HelpAction::new("F12", "Cancel"),
            ],
            Mode::Browse => vec![
                HelpAction::new("F1", "Help"),
                HelpAction::new("F3", "Exit"),
                HelpAction::new("F5", "Refresh"),
                HelpAction::new("F10/F11", "Columns"),
                HelpAction::new("F12", "Cancel"),
                HelpAction::new("F17", "Filter"),
            ],
        };
        HelpBar::new().actions(actions).render(frame, parts[4]);
    }

    fn detail(&mut self, frame: &mut Frame, area: Rect, start: usize) -> String {
        self.page_size = usize::from(area.height).max(1);
        let Some(row) = self.selected() else {
            return String::new();
        };
        let columns = self
            .headers
            .iter()
            .zip(&row.cells)
            .enumerate()
            .map(|(i, (name, cell))| {
                let display = match row.values.as_ref().and_then(|values| values.get(name)) {
                    Some(None) => "null".to_owned(),
                    _ if i == 0 => cell.clone(),
                    _ => serde_json::to_string(cell).expect("string value"),
                };
                format!("{name} = {display}")
            })
            .collect::<Vec<_>>();
        let lines = wrapped_rows(
            columns.iter().map(String::as_str),
            usize::from(area.width.saturating_sub(2)).max(1),
        );
        self.detail_rows = lines.len();
        let last = lines.len().saturating_sub(1) / self.page_size * self.page_size;
        let start = start.min(last);
        self.mode = Mode::Detail(start);
        for (row, value) in lines.iter().skip(start).take(self.page_size).enumerate() {
            frame.render_widget(
                ratatui::widgets::Paragraph::new(*value).style(STYLE_NORMAL),
                classic::field_area(area, row as u16, 1),
            );
        }
        let end = (start + self.page_size).min(lines.len());
        format!(
            "Lines {}-{} of {}    {}",
            start + 1,
            end,
            lines.len(),
            if end < lines.len() {
                "More..."
            } else {
                "Bottom"
            }
        )
    }

    fn table(&mut self, frame: &mut Frame, area: Rect) -> String {
        self.page_size = usize::from(area.height.saturating_sub(1)).max(1);
        let width = usize::from(area.width);
        self.horizontal = self.horizontal.min(self.headers.len().saturating_sub(1));
        let cols = (width / 18)
            .clamp(1, 6)
            .min(self.headers.len() - self.horizontal)
            .max(1);
        let cell_width = (width / cols).saturating_sub(1).max(1);
        let project = |items: &[String]| {
            Row::new(
                items
                    .iter()
                    .skip(self.horizontal)
                    .take(cols)
                    .map(|cell| ellipsize(cell.replace(char::is_control, " "), cell_width))
                    .collect::<Vec<_>>(),
            )
        };
        let table = Table::new(
            self.visible.iter().map(|row| project(&row.cells)),
            vec![Constraint::Length(cell_width as u16); cols],
        )
        .header(project(&self.headers).style(STYLE_TABLE_HEADER))
        .column_spacing(1)
        .style(STYLE_NORMAL)
        .row_highlight_style(STYLE_TITLE);
        frame.render_stateful_widget(table, area, &mut self.state);
        if self.visible.is_empty() {
            return "No records selected".into();
        }
        let first = self.state.offset();
        let last = (first + self.page_size).min(self.visible.len());
        format!(
            "Rows {}-{} of {}    Columns {}-{} of {}    {}",
            first + 1,
            last,
            self.visible.len(),
            self.horizontal + 1,
            (self.horizontal + cols).min(self.headers.len()),
            self.headers.len(),
            if last < self.visible.len() {
                "More..."
            } else {
                "Bottom"
            }
        )
    }
}
