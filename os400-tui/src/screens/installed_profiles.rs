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

mod authorities;
mod credential;
#[cfg(test)]
mod tests;

const ERROR: &str = "CPF9898 Check WRKUSRPRF and the installed supervisor.";
const INSTRUCTIONS: &str =
    "F5=Refresh F6=Create F7=Password F8=Status F9=Retire F11=Authority F12=Back";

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
    uid: Option<u32>,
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
            KeyCode::Tab | KeyCode::Down | KeyCode::BackTab | KeyCode::Up if self.uid.is_some() => {
                self.index = if self.index == 2 { 3 } else { 2 }
            }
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
            Line::styled(
                if self.uid.is_some() {
                    "Change Local Password"
                } else {
                    "Create Local Operator"
                },
                STYLE_TITLE,
            ),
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
            if index == 1
                && let Some(uid) = self.uid
            {
                rows.push(Line::from(format!("  {:<20} {uid}", "Current UID")));
                continue;
            }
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
        if self.uid.is_some() {
            rows.push(Line::from(
                "Only the local password changes. Existing jobs and SSH keys remain.",
            ));
        } else {
            rows.push(Line::from(
                "The profile signs on locally. No remote key is added.",
            ));
            rows.push(Line::from(
                "Leave group blank for none. A new group is created if needed.",
            ));
        }
        rows.push(if self.review {
            Line::styled(
                if self.uid.is_some() {
                    "Confirm the name and UID before changing this local password."
                } else {
                    "Review the profile and group before activation."
                },
                STYLE_WARNING,
            )
        } else {
            Line::from("Passwords require 12 to 128 printable ASCII characters, no spaces.")
        });
        rows
    }
}

#[derive(Clone, Eq, PartialEq)]
struct Profile {
    name: String,
    uid: u32,
    status: String,
    access: String,
    role: String,
}
impl Profile {
    fn parse(row: &[Option<String>]) -> Option<Self> {
        let [
            Some(name),
            Some(uid),
            Some(status),
            Some(access),
            Some(role),
        ] = row
        else {
            return None;
        };
        let valid = |s: &str| {
            (1..=10).contains(&s.len())
                && s.as_bytes()[0].is_ascii_uppercase()
                && s.bytes()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
        };
        let number = uid.parse::<u32>().ok()?;
        if number.to_string() != *uid || !valid(name) || (role != "*NONE" && !valid(role)) {
            return None;
        }
        if name == "QSECOFR" {
            if (number, status.as_str(), access.as_str(), role.as_str())
                != (0, "ADMIN", "CONSOLE", "*NONE")
            {
                return None;
            }
        } else if !(1000..=59999).contains(&number)
            || !matches!(
                status.as_str(),
                "ENABLED" | "DISABLED" | "PENDING" | "LOCKED" | "RETIRED"
            )
            || !matches!(access.as_str(), "LOCAL" | "LOCAL+KEY")
        {
            return None;
        }
        Some(Self {
            name: name.clone(),
            uid: number,
            status: status.clone(),
            access: access.clone(),
            role: role.clone(),
        })
    }
}

#[derive(Clone, Copy)]
enum Action {
    Enable,
    Disable,
    Retire,
}
impl Action {
    fn label(self) -> &'static str {
        match self {
            Self::Enable => "Enable sign-on",
            Self::Disable => "Disable sign-on",
            Self::Retire => "Permanently retire profile",
        }
    }
}

pub struct InstalledProfiles {
    session: SessionContext,
    rows: Vec<Profile>,
    cursor: usize,
    confirm: Option<(Action, Profile)>,
    job: Option<String>,
    offset: usize,
    page: usize,
    message: String,
    form: Option<Form>,
    authorities: Option<authorities::Authorities>,
}

impl InstalledProfiles {
    pub fn new(session: SessionContext) -> Self {
        let mut page = Self {
            session,
            rows: vec![],
            cursor: 0,
            confirm: None,
            job: None,
            offset: 0,
            page: 10,
            message: String::new(),
            form: None,
            authorities: None,
        };
        page.refresh();
        page
    }

    fn refresh(&mut self) {
        self.rows.clear();
        self.confirm = None;
        self.form = None;
        self.authorities = None;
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
        let mut names = std::collections::BTreeSet::new();
        let mut uids = std::collections::BTreeSet::new();
        let Some(rows) = response.tables[0]
            .rows
            .iter()
            .map(|row| Profile::parse(row))
            .collect::<Option<Vec<_>>>()
        else {
            self.message = ERROR.into();
            return;
        };
        if rows
            .iter()
            .any(|p| !names.insert(p.name.as_str()) || !uids.insert(p.uid))
            || !names.contains("QSECOFR")
        {
            self.message = ERROR.into();
            return;
        }
        self.job = Some(info.job_id);
        self.rows = rows;
        self.cursor = self.cursor.min(self.rows.len().saturating_sub(1));
    }

    fn submit(&mut self) {
        let Some(form) = self.form.take() else {
            return;
        };
        let Some(job) = self.job.as_deref() else {
            self.message = ERROR.into();
            return;
        };
        let result = credential::submit(&self.session, job, &form);
        let updated = form.uid.is_some();
        let name = form.name.clone();
        drop(form);
        self.refresh();
        if self.job.is_some() {
            if let Some(index) = self.rows.iter().position(|row| row.name == name) {
                self.cursor = index;
            }
            self.message = match result {
                Ok(()) if updated => "Local password changed. Verify local sign-on.".into(),
                Ok(()) => "Operator enrolled. Verify local sign-on.".into(),
                Err(msg) => msg.into(),
            };
        }
    }

    fn prepare(&mut self, key: u8) {
        let Some(row) = self.rows.get(self.cursor) else {
            return;
        };
        self.message.clear();
        let action = match (key, row.status.as_str()) {
            (7, "ENABLED") => {
                self.form = Some(Form {
                    uid: Some(row.uid),
                    name: row.name.clone(),
                    index: 2,
                    ..Default::default()
                });
                return;
            }
            (8, "ENABLED") => Action::Disable,
            (8, "DISABLED") => Action::Enable,
            (9, "DISABLED") => Action::Retire,
            (9, "ENABLED") => {
                self.message = "Disable sign-on before retiring this operator.".into();
                return;
            }
            _ => {
                self.message =
                    "Choose an eligible operator. Check the current status with F5.".into();
                return;
            }
        };
        self.confirm = Some((action, row.clone()));
    }

    fn change(&mut self, action: Action, row: Profile) {
        let mut args = vec![
            format!("USRPRF({})", row.name),
            format!("UID({})", row.uid),
            "CONFIRM(*YES)".into(),
        ];
        let command = match action {
            Action::Enable => {
                args.push("STATUS(*ENABLED)".into());
                "CHGUSRPRF"
            }
            Action::Disable => {
                args.push("STATUS(*DISABLED)".into());
                "CHGUSRPRF"
            }
            Action::Retire => "DLTUSRPRF",
        };
        self.apply_profile(command, args);
    }

    fn apply_profile(&mut self, command: &str, args: Vec<String>) {
        let Some(job) = self.job.as_deref() else {
            return;
        };
        if self.session.snapshot().runtime_job_id.as_deref() != Some(job) {
            self.refresh();
            self.message = ERROR.into();
            return;
        }
        let result = self.session.execute_runtime(command, &args);
        let message = match result {
            Ok(reply)
                if reply.succeeded()
                    && reply.session.as_ref().is_some_and(|s| {
                        s.uid == 0 && s.profile == "QSECOFR" && s.job_id == job
                    }) =>
            {
                reply.message
            }
            _ => "Change unconfirmed. Refresh and review the profile before retrying.".into(),
        };
        self.refresh();
        if self.job.is_some() {
            self.message = message;
        }
    }

    fn draw_list(&mut self, frame: &mut Frame, body: Rect) {
        self.page = usize::from(body.height.saturating_sub(2)).max(1);
        self.offset = self
            .offset
            .min(self.cursor)
            .max((self.cursor + 1).saturating_sub(self.page));
        let heading = format!(
            "Work with Installed Profiles     {} profiles",
            self.rows.len()
        );
        let mut lines = vec![Line::styled(heading, STYLE_TITLE)];
        if self.job.is_some() {
            lines.push(Line::styled(
                "  Profile    UID    Status    Access     Group",
                STYLE_HELP,
            ));
            for (i, row) in self
                .rows
                .iter()
                .enumerate()
                .skip(self.offset)
                .take(self.page)
            {
                let (marker, style) = if i == self.cursor {
                    (">", STYLE_INPUT_ACTIVE)
                } else {
                    (" ", STYLE_NORMAL)
                };
                lines.push(Line::styled(
                    format!(
                        "{marker} {:<10} {:<6} {:<9} {:<10} {}",
                        row.name, row.uid, row.status, row.access, row.role
                    ),
                    style,
                ));
            }
        }
        frame.render_widget(Paragraph::new(lines).style(STYLE_NORMAL), body);
    }
}

impl Screen for InstalledProfiles {
    fn contextual_help(&self) -> Vec<String> {
        [
            "WRKUSRPRF shows installed local operators. LOCAL+KEY indicates enrollment.",
            "F6 creates a profile. F7 replaces the selected local password.",
            "F8 disables or enables new sign-ons. Check current jobs in WRKUSRJOB.",
            "F9 retires a disabled operator. Its UID remains reserved for ownership.",
            "F11 reviews special authorities. Select changes, press Enter, then F10.",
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
        let help = if let Some(authorities) = self.authorities.as_ref() {
            authorities.draw(frame, areas[0])
        } else if let Some(form) = self.form.as_ref() {
            frame.render_widget(Paragraph::new(form.lines()).style(STYLE_NORMAL), areas[0]);
            if form.review {
                if form.uid.is_some() {
                    "F10=Change password  F12=Cancel"
                } else {
                    "F10=Create  F12=Cancel"
                }
            } else {
                "Tab=Next  Enter=Review  F12=Cancel"
            }
        } else if let Some((action, row)) = &self.confirm {
            let mut lines = vec![
                Line::styled(action.label(), STYLE_TITLE),
                Line::from(""),
                Line::from(format!(
                    "Profile {}   UID {}   Status {}",
                    row.name, row.uid, row.status
                )),
                Line::from("Active jobs continue. Review them separately in WRKUSRJOB."),
            ];
            if matches!(action, Action::Retire) {
                lines.push(Line::styled(
                    "Permanent. The local password is lost and the UID remains reserved.",
                    STYLE_WARNING,
                ));
                lines.push(Line::from(
                    "Existing ownership, object authorities and audit records remain.",
                ));
            }
            frame.render_widget(Paragraph::new(lines).style(STYLE_NORMAL), areas[0]);
            "F10=Confirm  F12=Cancel"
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
        if self.authorities.is_some() {
            self.edit_authorities(key.code, cancel);
            return ScreenResult::none();
        }
        if self.confirm.is_some() {
            if cancel {
                self.confirm = None;
                self.message = "Change cancelled.".into();
            } else if key.code == KeyCode::F(10)
                && let Some((action, row)) = self.confirm.take()
            {
                self.change(action, row);
            }
            return ScreenResult::none();
        }
        if let Some(form) = self.form.as_mut() {
            if cancel {
                self.message = if form.uid.is_some() {
                    "Change cancelled."
                } else {
                    "Enrollment cancelled."
                }
                .into();
                self.form = None;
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
            KeyCode::F(11) if self.job.is_some() => self.inspect_authorities(),
            KeyCode::F(k @ 7..=9) if self.job.is_some() => self.prepare(k),
            KeyCode::PageDown | KeyCode::Down => {
                let steps = if key.code == KeyCode::PageDown {
                    self.page
                } else {
                    1
                };
                self.cursor = (self.cursor + steps).min(self.rows.len().saturating_sub(1));
                self.message.clear();
            }
            KeyCode::PageUp | KeyCode::Up => {
                let steps = if key.code == KeyCode::PageUp {
                    self.page
                } else {
                    1
                };
                self.cursor = self.cursor.saturating_sub(steps);
                self.message.clear();
            }
            _ => {}
        }
        ScreenResult::none()
    }
}
