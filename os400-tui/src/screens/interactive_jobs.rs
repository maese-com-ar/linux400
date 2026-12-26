//! Read-only connected jobs. Every drill-down carries the reviewed session,
//! including the return from a job log and every history page.
mod log;
use super::{Screen, ScreenId, ScreenResult, classic};
use crate::{
    session::SessionContext,
    style::STYLE_NORMAL,
    widgets::{
        SubfileTable,
        help_bar::{CpfMessage, HelpAction, HelpBar},
    },
};
use crossterm::event::{KeyCode, KeyEvent};
use l400::service::{InteractiveJob, InteractiveQuery};
use ratatui::{
    Frame,
    layout::{Constraint, Layout},
};

const INVALID: &str = "CPF9898 Interactive job changed. Refresh the original list.";
pub const LIST: &str = "WRKACTJOB TYPE(*INTERACT)";

pub struct Jobs {
    session: SessionContext,
    request: String,
    command: String,
    table: SubfileTable,
    jobs: Vec<InteractiveJob>,
    status: String,
    pages: Vec<u64>,
    through: Option<u64>,
    next: Option<u64>,
    log_id: Option<String>,
}

impl Jobs {
    pub fn new(session: SessionContext, request: &str) -> Self {
        let command = request
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_ascii_uppercase();
        let table = if command == "DSPJOBLOG" {
            SubfileTable::new(
                vec!["Seq", "Req", "Function", "Lvl", "Class", "Message", "Ref"],
                vec![5, 5, 20, 3, 8, 8, 7],
            )
        } else {
            SubfileTable::new(
                vec![
                    "Opt", "Number", "User", "Job", "Status", "Function", "Age(s)",
                ],
                vec![3, 6, 11, 10, 6, 16, 7],
            )
        };
        let mut view = Self {
            session,
            request: request.into(),
            command,
            table,
            jobs: vec![],
            status: String::new(),
            pages: vec![],
            through: None,
            next: None,
            log_id: None,
        };
        view.refresh();
        view
    }

    fn refresh(&mut self) {
        self.jobs.clear();
        self.table.set_rows(vec![]);
        self.log_id = None;
        self.next = None;
        self.status = match self.load() {
            Ok(message) => message,
            Err(e) => e,
        };
    }

    fn load(&mut self) -> Result<String, String> {
        let tokens = crate::cl_parser::checked_command(&self.request).map_err(|e| e.to_string())?;
        let (verb, args) = tokens.split_first().ok_or(INVALID)?;
        if !verb.eq_ignore_ascii_case(&self.command) {
            return Err(INVALID.into());
        }
        let query = InteractiveQuery::parse(&self.command, args)
            .map_err(|e| e.to_string())?
            .ok_or(INVALID)?;
        let mut arguments = args.to_vec();
        if let Some(first) = self.pages.last() {
            arguments.retain(
                |s| !matches!(l400::cl::named_argument(s), Ok(Some((key, _))) if key=="FROM"),
            );
            arguments.push(format!("FROM({first})"));
        }
        let prior = self.session.snapshot();
        let response = self.session.execute_runtime(&self.command, &arguments)?;
        if !response.succeeded() {
            return Err(format!("{} {}", response.code, response.message));
        }
        let info = response.session.as_ref().ok_or(INVALID)?;
        if prior
            .runtime_job_id
            .as_ref()
            .is_some_and(|id| id != &info.job_id || info.profile != prior.user_profile)
        {
            return Err(INVALID.into());
        }
        if let InteractiveQuery::One {
            job,
            session,
            log: Some((start, max)),
        } = &query
        {
            let first = self.pages.last().copied().unwrap_or(*start);
            let page = log::page(&response, session.as_ref(), first, *max, self.through)?;
            if job.is_none() && page.id.as_str() != info.job_id {
                return Err(INVALID.into());
            }
            if session.is_none() {
                self.request
                    .push_str(&format!(" SESSION('{}')", page.id.as_str()));
            }
            self.through = Some(page.through);
            self.next = page.next;
            self.log_id = Some(page.id.as_str().to_string());
            self.table.set_rows(page.rows);
            return Ok(if self.table.is_empty() {
                "No observations at the requested sequence.".into()
            } else {
                format!(
                    "Review through sequence {}. F5 starts a new review.",
                    page.through
                )
            });
        }
        self.jobs = query.jobs(&response).map_err(|e| format!("CPF9898 {e}"))?;
        if self.command == "WRKJOB" {
            let job = &self.jobs[0];
            self.request = format!("WRKJOB {}", job.reference().join(" "));
            return Ok("F10 displays command observations for this connection.".into());
        }
        self.table.set_rows(
            self.jobs
                .iter()
                .map(|job| {
                    vec![
                        String::new(),
                        format!("{:06}", job.number),
                        job.profile.clone(),
                        job.name.clone(),
                        job.status.clone(),
                        job.command.clone().unwrap_or_default(),
                        job.age_seconds.to_string(),
                    ]
                })
                .collect(),
        );
        Ok(format!(
            "{} job(s) for your UID and profile. F5 refreshes this view.",
            self.jobs.len()
        ))
    }

    fn open(&mut self, index: usize, command: &str) -> ScreenResult {
        if let Some(job) = self.jobs.get(index) {
            return ScreenResult::with_data(
                ScreenId::InteractiveJobs,
                format!("{command} {}", job.reference().join(" ")),
            );
        }
        self.status = INVALID.into();
        ScreenResult::none()
    }

    fn detail(&self, frame: &mut Frame, area: ratatui::layout::Rect) {
        let Some(job) = self.jobs.first() else {
            return;
        };
        for (i, (label, value)) in [
            ("Job", job.qualified_name()),
            ("Type", "Interactive".into()),
            ("Authenticated UID", job.uid.to_string()),
            (
                "Current connection",
                if job.current { "*YES" } else { "*NO" }.into(),
            ),
            ("Status", job.status.clone()),
            ("Function", job.command.clone().unwrap_or_default()),
            ("Elapsed seconds", job.age_seconds.to_string()),
            ("Session", job.session.as_str().into()),
        ]
        .into_iter()
        .enumerate()
        {
            classic::line(
                frame,
                area,
                3 + i as u16 * 2,
                3,
                format!("{label:.<25}   {value}"),
                STYLE_NORMAL,
            );
        }
    }
}

impl Screen for Jobs {
    #[cfg(feature = "terminal-5250")]
    fn device_table(&mut self) -> Option<&mut SubfileTable> {
        (self.command == "WRKACTJOB").then_some(&mut self.table)
    }
    fn displayed_status(&self) -> Option<&str> {
        Some(&self.status)
    }
    fn contextual_help(&self) -> Vec<String> {
        [
            "Connected jobs for this authenticated UID and profile",
            "5 displays a job. 10 or F10 opens its command history.",
            "WAIT means the connection awaits a request. ACTIVE includes delivery.",
            "A number identifies a live connection in the interactive view.",
            "Batch controls operate in a separate list. F12 returns to the parent.",
            "Use Page Up and Page Down within a set. F7 and F8 move between sets.",
            "F5 starts a new review. Each page checks the same session again.",
            "Command observations contain no arguments and do not prove effects.",
        ]
        .into_iter()
        .map(String::from)
        .collect()
    }
    fn activate(&mut self) -> ScreenResult {
        self.refresh();
        ScreenResult::none()
    }
    fn render(&mut self, frame: &mut Frame) {
        let area = super::screen_area(frame);
        let title = match self.command.as_str() {
            "WRKJOB" => "Display Interactive Job",
            "DSPJOBLOG" => "Interactive Job Log",
            _ => "Work with Interactive Jobs",
        };
        classic::title(frame, area, &self.command, title);
        let [_, table, message, help] = Layout::vertical([
            Constraint::Length(5),
            Constraint::Min(3),
            Constraint::Length(1),
            Constraint::Length(2),
        ])
        .areas(area);
        let mut actions = vec![
            HelpAction::new("F1", "Help"),
            HelpAction::new("F3", "Exit"),
            HelpAction::new("F5", "Refresh"),
        ];
        match self.command.as_str() {
            "WRKJOB" => self.detail(frame, area),
            "DSPJOBLOG" => {
                if let Some(id) = &self.log_id {
                    classic::line(frame, area, 2, 1, format!("Session   {id}"), STYLE_NORMAL);
                    classic::line(
                        frame,
                        area,
                        3,
                        1,
                        "Page Up/Down scroll. Command observations exclude arguments.",
                        STYLE_NORMAL,
                    );
                }
                self.table.render(frame, table);
                if !self.pages.is_empty() {
                    actions.push(HelpAction::new("F7", "Previous"));
                }
                if self.next.is_some() {
                    actions.push(HelpAction::new("F8", "More"));
                }
            }
            _ => {
                let current = self
                    .jobs
                    .iter()
                    .find(|j| j.current)
                    .map(InteractiveJob::qualified_name)
                    .unwrap_or_else(|| "Outside selection".into());
                classic::line(
                    frame,
                    area,
                    2,
                    1,
                    format!("Current job   {current}"),
                    STYLE_NORMAL,
                );
                classic::line(
                    frame,
                    area,
                    3,
                    1,
                    "Type one option, press Enter.   5=Display   10=Job log",
                    STYLE_NORMAL,
                );
                self.table.render(frame, table);
                actions.push(HelpAction::new("F4", "Prompt"));
            }
        }
        if self.command != "DSPJOBLOG" {
            actions.push(HelpAction::new("F10", "Job log"));
        }
        actions.push(HelpAction::new("F12", "Back"));
        CpfMessage::from_status(self.status.clone()).render(frame, message);
        HelpBar::new().actions(actions).render(frame, help);
    }
    fn handle_key(&mut self, key: KeyEvent) -> ScreenResult {
        if self.command == "WRKACTJOB" && self.table.edit_option(key) {
            return ScreenResult::none();
        }
        match key.code {
            KeyCode::Esc | KeyCode::F(3) | KeyCode::F(12) => return ScreenResult::back(),
            KeyCode::F(4) if self.command == "WRKACTJOB" => {
                return ScreenResult::with_data(ScreenId::CommandPrompt, self.request.clone());
            }
            KeyCode::F(5) => {
                self.pages.clear();
                self.through = None;
                self.refresh();
            }
            KeyCode::F(7) if !self.pages.is_empty() => {
                self.pages.pop();
                self.refresh();
            }
            KeyCode::F(8) if self.next.is_some() => {
                self.pages.push(self.next.unwrap());
                self.refresh();
            }
            KeyCode::F(10) if self.command != "DSPJOBLOG" => {
                return self.open(self.table.selected().unwrap_or_default(), "DSPJOBLOG");
            }
            KeyCode::Enter if self.command == "WRKACTJOB" => {
                match self.table.take_options().as_slice() {
                    [(index, opt)] if opt == "5" => return self.open(*index, "WRKJOB"),
                    [(index, opt)] if opt == "10" => return self.open(*index, "DSPJOBLOG"),
                    _ => self.status = "CPF0006 Enter one option, 5 or 10.".into(),
                }
            }
            KeyCode::Up => self.table.select_prev(),
            KeyCode::Down => self.table.select_next(),
            KeyCode::PageUp => self.table.page_up(),
            KeyCode::PageDown => self.table.page_down(),
            _ => {}
        }
        ScreenResult::none()
    }
}
