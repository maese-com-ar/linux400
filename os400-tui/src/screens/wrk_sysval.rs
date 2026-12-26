//! System values belong to the authenticated service. The offline preview
//! describes this terminal only and cannot claim authority over the host.
use super::{Screen, ScreenResult, classic};
use crate::{
    session::SessionContext,
    style::*,
    widgets::{
        help_bar::{CpfMessage, HelpAction, HelpBar},
        subfile_table::SubfileTable,
    },
};
use crossterm::event::{KeyCode, KeyEvent};
use l400::service::ResultTable;
use ratatui::{
    Frame,
    layout::{Constraint, Layout},
};

#[derive(Clone, Debug, PartialEq, Eq)]
struct SysVal {
    name: String,
    value: String,
    editable: bool,
    description: String,
}

const INVALID: &str = "CPF9898 Inconsistent system values. Refresh with F5.";

fn decode(tables: &[ResultTable]) -> Result<(u64, Vec<SysVal>), String> {
    let [table] = tables else {
        return Err(INVALID.into());
    };
    if table.columns != ["SYSVAL", "VALUE", "CHANGE", "DESCRIPTION", "REVISION"]
        || table.rows.is_empty()
    {
        return Err(INVALID.into());
    }
    let mut revision = None;
    let mut values = Vec::<SysVal>::new();
    for row in &table.rows {
        let [
            Some(name),
            Some(value),
            Some(change),
            Some(description),
            Some(number),
        ] = row.as_slice()
        else {
            return Err(INVALID.into());
        };
        let number = number.parse::<u64>().map_err(|_| INVALID)?;
        if revision.replace(number).is_some_and(|old| old != number)
            || values.iter().any(|v| &v.name == name)
            || !matches!(change.as_str(), "*NO" | "*YES")
            || name.is_empty()
            || name.len() > 10
            || !name
                .bytes()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
            || value.is_empty()
            || value.len() > 64
            || description.len() > 128
            || value
                .chars()
                .chain(description.chars())
                .any(char::is_control)
        {
            return Err(INVALID.into());
        }
        values.push(SysVal {
            name: name.clone(),
            value: value.clone(),
            editable: change == "*YES"
                && matches!(
                    name.as_str(),
                    "QSYSNAME" | "QDATEFMT" | "QTIMZON" | "QSTGLOWLMT"
                ),
            description: description.clone(),
        });
    }
    Ok((revision.ok_or(INVALID)?, values))
}

#[derive(Default)]
enum Action {
    #[default]
    Browse,
    Edit(String),
    Confirm(String),
}

pub struct WrkSysVal {
    session: Option<SessionContext>,
    revision: Option<u64>,
    values: Vec<SysVal>,
    table: SubfileTable,
    action: Action,
    status: String,
}

impl WrkSysVal {
    pub fn new() -> Self {
        Self::create(None)
    }
    pub fn with_session(session: SessionContext) -> Self {
        Self::create(session.uses_runtime().then_some(session))
    }
    fn create(session: Option<SessionContext>) -> Self {
        let mut screen = Self {
            session,
            revision: None,
            values: vec![],
            table: SubfileTable::new(
                vec!["Opt", "Name", "Value", "Change", "Description"],
                vec![3, 10, 21, 6, 34],
            ),
            action: Action::Browse,
            status: String::new(),
        };
        screen.refresh();
        screen
    }

    fn refresh(&mut self) {
        self.action = Action::Browse;
        if self.session.is_some() {
            self.request("WRKSYSVAL", &[]);
            return;
        }
        self.values = vec![SysVal {
            name: "QMODE".into(),
            value: crate::widgets::status_bar::current_mode().label().into(),
            editable: false,
            description: "Local terminal profile".into(),
        }];
        self.status = "Offline preview. Sign on to a runtime to view system values.".into();
        self.sync_table();
    }

    fn request(&mut self, command: &str, args: &[String]) {
        let result = self
            .session
            .as_ref()
            .ok_or_else(|| INVALID.to_owned())
            .and_then(|s| s.execute_runtime(command, args))
            .and_then(|r| decode(&r.tables));
        match result {
            Ok((revision, values)) => {
                self.revision = Some(revision);
                self.values = values;
                self.status = if command == "CHGSYSVAL" {
                    format!("System value changed. Revision {revision}.")
                } else {
                    format!("{} system values. Revision {revision}.", self.values.len())
                };
            }
            Err(error) => {
                self.revision = None;
                self.values.clear();
                self.status = error;
            }
        }
        self.sync_table();
    }

    fn sync_table(&mut self) {
        self.table.set_rows(
            self.values
                .iter()
                .map(|v| {
                    vec![
                        "".into(),
                        v.name.clone(),
                        v.value.clone(),
                        if v.editable { "*YES" } else { "*NO" }.into(),
                        v.description.clone(),
                    ]
                })
                .collect(),
        );
    }

    fn selected(&self) -> Option<&SysVal> {
        self.table.selected().and_then(|n| self.values.get(n))
    }

    fn begin_change(&mut self) {
        let Some(value) = self.selected() else {
            self.status = "No system value selected. Refresh with F5.".into();
            return;
        };
        if !value.editable || self.revision.is_none() || self.session.is_none() {
            self.status = format!("{} is display-only for this job.", value.name);
            return;
        }
        self.status = value.description.clone();
        self.action = Action::Edit(String::new());
    }

    fn change_args(&self, next: &str) -> Option<[String; 3]> {
        let selected = self.selected()?;
        if !selected.editable
            || next.is_empty()
            || next.len() > 10
            || self.session.is_none()
            || !next
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"+-".contains(&b))
        {
            return None;
        }
        Some([
            format!("SYSVAL({})", selected.name),
            format!("VALUE({next})"),
            format!("REVISION({})", self.revision?),
        ])
    }

    fn edit(&mut self, key: KeyCode) {
        let current = std::mem::take(&mut self.action);
        self.action = match (current, key) {
            (_, KeyCode::F(3) | KeyCode::F(12) | KeyCode::Esc) => {
                self.status = "Change cancelled.".into();
                Action::Browse
            }
            (Action::Edit(mut input), KeyCode::Char(c)) => {
                if input.len() < 10 && (c.is_ascii_alphanumeric() || "+-".contains(c)) {
                    input.push(c.to_ascii_uppercase());
                }
                Action::Edit(input)
            }
            (Action::Edit(mut input), KeyCode::Backspace) => {
                input.pop();
                Action::Edit(input)
            }
            (Action::Edit(input), KeyCode::Enter) if self.change_args(&input).is_some() => {
                self.status =
                    "Review both values. F10 changes the system for all operators.".into();
                Action::Confirm(input)
            }
            (Action::Confirm(next), KeyCode::F(10)) => {
                if let Some(args) = self.change_args(&next) {
                    self.request("CHGSYSVAL", &args);
                }
                Action::Browse
            }
            (other, _) => other,
        };
    }
}

impl Default for WrkSysVal {
    fn default() -> Self {
        Self::new()
    }
}

impl Screen for WrkSysVal {
    fn displayed_status(&self) -> Option<&str> {
        Some(self.status.as_str())
    }

    fn contextual_help(&self) -> Vec<String> {
        vec![
            "WRKSYSVAL - Work with System Values".into(),
            "Type 5 and Enter for details. F5 reloads values and the current revision.".into(),
            "2 and Enter or F4 opens a change. Enter reviews, F10 applies, F12 cancels.".into(),
            "Only the interactive service owner with authority may change values.".into(),
            "QDATEFMT and QTIMZON format the operator clock. Job schedules stay in UTC.".into(),
            "QSTGLOWLMT warns when free space falls below the selected percentage.".into(),
            "Use WRKSYSSTS to inspect storage before releasing held output.".into(),
            "After an error refresh first and check whether the change already took effect.".into(),
        ]
    }
    fn render(&mut self, frame: &mut Frame) {
        let area = super::screen_area(frame);
        let name = self
            .values
            .iter()
            .find(|v| v.name == "QSYSNAME")
            .map_or("L400", |v| v.value.as_str());
        classic::title_on(frame, area, "WRKSYSVAL", "Work with System Values", name);
        let [_, table, entry, message, help] = Layout::vertical([
            Constraint::Length(5),
            Constraint::Min(2),
            Constraint::Length(2),
            Constraint::Length(1),
            Constraint::Length(2),
        ])
        .areas(area);
        classic::line(
            frame,
            area,
            3,
            1,
            "Type 2=Change or 5=Display and press Enter.",
            STYLE_NORMAL,
        );
        self.table.render(frame, table);
        let mut actions = vec![HelpAction::new("F1", "Help")];
        match &self.action {
            Action::Browse => {
                actions.extend([
                    HelpAction::new("F3", "Exit"),
                    HelpAction::new("F4", "Change"),
                    HelpAction::new("F5", "Refresh"),
                    HelpAction::new("F12", "Back"),
                ]);
            }
            action => {
                if let Some(v) = self.selected() {
                    let prefix = format!("{}   Current  {}   New  ", v.name, v.value);
                    let (input, review) = match action {
                        Action::Edit(input) => (input, false),
                        Action::Confirm(next) => (next, true),
                        Action::Browse => unreachable!(),
                    };
                    classic::line(frame, entry, 0, 1, &prefix, STYLE_NORMAL);
                    classic::line(
                        frame,
                        entry,
                        0,
                        1 + prefix.len() as u16,
                        format!("{input:<10}"),
                        STYLE_INPUT_ACTIVE,
                    );
                    if !review
                        && entry.height > 0
                        && entry.width > (prefix.len() + input.len() + 1) as u16
                    {
                        frame.set_cursor_position((
                            entry.x + 1 + (prefix.len() + input.len()) as u16,
                            entry.y,
                        ));
                    }
                    actions.push(if review {
                        HelpAction::new("F10", "Apply")
                    } else {
                        HelpAction::new("Enter", "Review")
                    });
                }
                actions.push(HelpAction::new("F12", "Cancel"));
            }
        }
        CpfMessage::from_status(self.status.clone()).render(frame, message);
        HelpBar::new().actions(actions).render(frame, help);
    }

    fn handle_key(&mut self, key: KeyEvent) -> ScreenResult {
        if !matches!(self.action, Action::Browse) {
            self.edit(key.code);
            return ScreenResult::none();
        }
        let Some(key) = self.table.confirm_option(key) else {
            return ScreenResult::none();
        };
        match key.code {
            KeyCode::F(3) | KeyCode::F(12) | KeyCode::Esc => return ScreenResult::back(),
            KeyCode::F(4) | KeyCode::Char('2') => self.begin_change(),
            KeyCode::F(5) => self.refresh(),
            KeyCode::Up => self.table.select_prev(),
            KeyCode::Down => self.table.select_next(),
            KeyCode::PageUp => self.table.page_up(),
            KeyCode::PageDown => self.table.page_down(),
            KeyCode::Char('5') => {
                if let Some(v) = self.selected() {
                    self.status = format!("{}  {}", v.name, v.description);
                }
            }
            KeyCode::Char(_) | KeyCode::Null => self.status = "CPF0006 Use 2 or 5.".into(),
            _ => {}
        }
        ScreenResult::none()
    }
}

#[cfg(test)]
mod tests;
