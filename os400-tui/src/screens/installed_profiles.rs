//! Profiles in an installed session are OS terminal accounts. Never use
//! development catalog placeholders or place credentials on a command line.
use crate::{
    screens::{Screen, ScreenResult, screen_area},
    session::SessionContext,
    style::{STYLE_HELP, STYLE_INPUT_ACTIVE, STYLE_NORMAL, STYLE_TITLE, STYLE_WARNING},
};
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    text::Line,
    widgets::Paragraph,
};
use zeroize::Zeroizing;

mod credential;
#[cfg(test)]
mod tests;

const ERROR: &str = "CPF9898 Check WRKUSRPRF and the installed supervisor.";
const INSTRUCTIONS: &str = "F3=Exit  F5=Refresh  F6=Create or resume  PgUp/PgDn  F12=Return";

struct Secret {
    // Fixed allocation. Typing, correcting and moving fields never leave
    // earlier copies in growable input buffers.
    bytes: Box<Zeroizing<[u8; 128]>>,
    used: usize,
    invalid: bool,
}

impl Default for Secret {
    fn default() -> Self {
        Self {
            bytes: Box::new(Zeroizing::new([0; 128])),
            used: 0,
            invalid: false,
        }
    }
}

impl Secret {
    fn value(&self) -> &[u8] {
        &self.bytes[..self.used]
    }

    fn edit(&mut self, key: KeyCode) {
        match key {
            KeyCode::Char(c) if c.is_ascii_graphic() && self.used < self.bytes.len() => {
                self.bytes[self.used] = c as u8;
                self.used += 1;
            }
            KeyCode::Char(_) => self.invalid = true,
            KeyCode::Backspace if self.used != 0 => {
                self.used -= 1;
                self.bytes[self.used] = 0;
            }
            _ => {}
        }
    }
}

#[derive(Default)]
struct Form {
    name: String,
    role: String,
    passwords: [Secret; 2],
    index: usize,
    review: bool,
    invalid_name: bool,
}

impl Form {
    fn edit(&mut self, key: KeyCode) {
        match key {
            KeyCode::Tab | KeyCode::Down => self.index = (self.index + 1) % 4,
            KeyCode::BackTab | KeyCode::Up => self.index = (self.index + 3) % 4,
            _ if self.index < 2 => {
                let text = if self.index == 0 {
                    &mut self.name
                } else {
                    &mut self.role
                };
                match key {
                    KeyCode::Backspace => {
                        text.pop();
                    }
                    KeyCode::Char(c)
                        if text.len() < 10
                            && (c.is_ascii_alphabetic()
                                || !text.is_empty() && c.is_ascii_digit()) =>
                    {
                        text.push(c.to_ascii_uppercase());
                    }
                    KeyCode::Char(_) => self.invalid_name = true,
                    _ => {}
                }
            }
            _ => self.passwords[self.index - 2].edit(key),
        }
    }

    fn review(&mut self) -> Result<(), &'static str> {
        if self.invalid_name {
            *self = Self::default();
            return Err("Use 1 to 10 letters or digits. Start each name with a letter.");
        }
        if self.name.is_empty() || self.name == self.role {
            self.index = 0;
            return Err("Use a new profile and a different application group.");
        }
        if self.passwords.iter().any(|s| s.invalid)
            || self.passwords[0].used < 12
            || self.passwords[0].value() != self.passwords[1].value()
        {
            self.passwords = Default::default();
            self.index = 2;
            return Err("Retype matching passwords, 12 to 128 printable ASCII, no spaces.");
        }
        self.review = true;
        Ok(())
    }

    fn group(&self) -> &str {
        if self.role.is_empty() {
            "*NONE"
        } else {
            &self.role
        }
    }

    fn lines(&self) -> Vec<Line<'_>> {
        let mut rows = vec![
            Line::styled("Create Local Operator", STYLE_TITLE),
            Line::from(""),
        ];
        for (index, name) in [
            "Profile",
            "Application group",
            "Local password",
            "Repeat password",
        ]
        .iter()
        .enumerate()
        {
            let text = match index {
                0 => &self.name,
                1 if self.review => self.group(),
                1 => &self.role,
                i if self.passwords[i - 2].used != 0 => "********",
                _ => "",
            };
            let (marker, style) = if self.index == index && !self.review {
                (">", STYLE_INPUT_ACTIVE)
            } else {
                (" ", STYLE_NORMAL)
            };
            rows.push(Line::styled(
                format!("{marker} {name:<20} {text:<12}"),
                style,
            ));
        }
        rows.push(Line::from(""));
        rows.push(Line::from(
            "The profile signs on locally. No remote key is added.",
        ));
        rows.push(Line::from(
            "Leave group blank for none. A new group is created if needed.",
        ));
        if self.review {
            rows.push(Line::styled(
                "Review the profile and group before activation.",
                STYLE_WARNING,
            ));
        } else {
            rows.push(Line::from(
                "Passwords require 12 to 128 printable ASCII characters, no spaces.",
            ));
        }
        rows
    }
}

pub struct InstalledProfiles {
    session: SessionContext,
    rows: Vec<String>,
    job: Option<String>,
    offset: usize,
    page: usize,
    message: String,
    form: Option<Form>,
}

impl InstalledProfiles {
    pub fn new(session: SessionContext) -> Self {
        let mut page = Self {
            session,
            rows: vec![],
            job: None,
            offset: 0,
            page: 10,
            message: String::new(),
            form: None,
        };
        page.refresh();
        page
    }

    fn refresh(&mut self) {
        self.rows.clear();
        self.job = None;
        self.message.clear();
        let response = self.session.execute_runtime("WRKUSRPRF", &[]);
        let Ok(response) = response else {
            self.message =
                "CPF2204 Check the local QSECOFR session and WRKUSRPRF authority.".into();
            return;
        };
        let Some(info) = response.session else {
            self.message = ERROR.into();
            return;
        };
        if info.uid != 0
            || info.profile != "QSECOFR"
            || info.job_id.is_empty()
            || response.code != "CPF0000"
            || response.tables.len() != 1
            || response.tables[0].columns != ["PROFILE", "UID", "STATUS", "ACCESS", "GROUP"]
        {
            self.message = ERROR.into();
            return;
        }
        self.job = Some(info.job_id);
        self.rows = response.message.lines().map(str::to_owned).collect();
        self.offset = self.offset.min(self.rows.len().saturating_sub(2));
    }

    fn submit(&mut self) {
        let Some(form) = self.form.take() else {
            return;
        };
        let Some(job) = self.job.as_deref() else {
            self.message = ERROR.into();
            return;
        };
        let result = credential::enroll(
            &self.session,
            job,
            &form.name,
            form.group(),
            form.passwords[0].value(),
        );
        drop(form);
        self.refresh();
        if self.job.is_some() {
            self.offset = 0;
            self.message = match result {
                Ok(()) => "Operator enrolled. Verify local sign-on.".into(),
                Err(msg) => msg.into(),
            };
        }
    }

    fn draw_list(&mut self, frame: &mut Frame, body: Rect) {
        self.page = usize::from(body.height.saturating_sub(2)).max(1);
        let heading = format!(
            "Work with Installed Profiles     {} profiles",
            self.rows.len().saturating_sub(1)
        );
        let mut lines = vec![Line::styled(heading, STYLE_TITLE)];
        if let Some(title) = self.rows.first() {
            lines.push(Line::styled(title.as_str(), STYLE_HELP));
            lines.extend(
                self.rows
                    .iter()
                    .skip(self.offset + 1)
                    .take(self.page)
                    .map(|row| Line::from(row.as_str())),
            );
        }
        frame.render_widget(Paragraph::new(lines).style(STYLE_NORMAL), body);
    }
}

impl Screen for InstalledProfiles {
    fn contextual_help(&self) -> Vec<String> {
        [
            "WRKUSRPRF shows installed local operators. LOCAL+KEY indicates enrollment.",
            "F6 creates a profile. An existing account is never reset or overwritten.",
            "For PENDING, use F6 with the original name and group to complete the request.",
            "Confirm from the console. Use GRTOBJAUT separately to allow application objects.",
        ]
        .into_iter()
        .map(String::from)
        .collect()
    }
    fn render(&mut self, frame: &mut Frame) {
        let areas = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Min(0),
                Constraint::Length(2),
                Constraint::Length(1),
            ])
            .split(screen_area(frame));
        let help = if let Some(form) = self.form.as_ref() {
            frame.render_widget(Paragraph::new(form.lines()).style(STYLE_NORMAL), areas[0]);
            if form.review {
                "F10=Create  F12=Cancel"
            } else {
                "Tab=Next  Enter=Review  F12=Cancel"
            }
        } else {
            self.draw_list(frame, areas[0]);
            if self.job.is_none() {
                "F5=Refresh  F12=Return"
            } else {
                INSTRUCTIONS
            }
        };
        frame.render_widget(
            Paragraph::new(self.message.as_str()).style(STYLE_WARNING),
            areas[1],
        );
        frame.render_widget(Paragraph::new(help).style(STYLE_HELP), areas[2]);
    }

    fn handle_key(&mut self, key: KeyEvent) -> ScreenResult {
        let cancel = matches!(key.code, KeyCode::Esc | KeyCode::F(3) | KeyCode::F(12));
        if let Some(form) = self.form.as_mut() {
            if cancel {
                self.form = None;
                self.message = "Enrollment cancelled.".into();
            } else if form.review {
                if key.code == KeyCode::F(10) {
                    self.submit();
                }
            } else if key.code == KeyCode::Enter {
                self.message = form.review().err().unwrap_or_default().into();
            } else {
                form.edit(key.code);
            }
            return ScreenResult::none();
        }
        match key.code {
            _ if cancel => return ScreenResult::back(),
            KeyCode::F(5) => self.refresh(),
            KeyCode::F(6) if self.job.is_some() => {
                self.form = Some(Form::default());
                self.message.clear();
            }
            KeyCode::PageDown => {
                if self.offset + self.page + 1 < self.rows.len() {
                    self.offset += self.page;
                }
            }
            KeyCode::PageUp => self.offset = self.offset.saturating_sub(self.page),
            _ => {}
        }
        ScreenResult::none()
    }
}
