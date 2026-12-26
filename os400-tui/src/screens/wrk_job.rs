use crate::session::SessionContext;
use crossterm::event::{KeyCode, KeyEvent};
use l400::{WorkloadJob, list_jobs};
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    text::{Line, Text},
    widgets::{Block, Borders, Paragraph},
};

use crate::screens::{Screen, ScreenResult};
use crate::style::*;
use crate::widgets::help_bar::{HelpAction, HelpBar};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum JobTab {
    Detail,
    Wait,
    Log,
    Spool,
    Lifecycle,
    CallStack,
}

pub struct WrkJob {
    pid: u64,
    selector: Option<l400::service::JobSelector>,
    job: Option<WorkloadJob>,
    tab: JobTab,
    scroll: usize,
    visible_rows: usize,
    max_scroll: usize,
    status: String,
    session: Option<SessionContext>,
    durable: Option<l400::service::JobView>,
    runtime_lines: Vec<String>,
}

// JobView has already validated the selected number and the complete
// observation table. A missing legacy table is not a statement of success.
fn lifecycle_lines(response: &l400::service::Response) -> Vec<String> {
    let Some(table) = response.tables.get(1) else {
        return vec!["No lifecycle observations reported for this job.".into()];
    };
    table
        .rows
        .iter()
        .map(|row| {
            let label = row[0].as_deref().unwrap_or_default().replace('_', " ");
            let value = match row[1].as_deref().unwrap_or_default() {
                "RetainOnly" => "Retain only".into(),
                "NotRecorded" => "Not recorded".into(),
                "NotAttested" => "Not attested".into(),
                value => value.replace('_', " ").to_ascii_lowercase(),
            };
            format!("{label:<31} {value}")
        })
        .collect()
}

impl WrkJob {
    pub fn new(pid: u64) -> Self {
        Self::create(pid, None, None)
    }
    pub fn with_session(number: u64, session: SessionContext) -> Self {
        Self::create(number, Some(session), None)
    }
    pub fn selected(value: &str, session: SessionContext) -> Self {
        let selector = value.parse::<l400::service::JobSelector>().ok();
        Self::create(
            selector.as_ref().map_or(0, |s| s.number()),
            Some(session),
            selector,
        )
    }
    fn authenticated(&self) -> bool {
        self.session
            .as_ref()
            .is_some_and(SessionContext::uses_runtime)
    }
    fn create(
        pid: u64,
        session: Option<SessionContext>,
        selector: Option<l400::service::JobSelector>,
    ) -> Self {
        let mut screen = Self {
            pid,
            selector,
            job: None,
            tab: JobTab::Detail,
            scroll: 0,
            visible_rows: 1,
            max_scroll: 0,
            status: String::new(),
            session,
            durable: None,
            runtime_lines: vec![],
        };
        screen.refresh();
        screen
    }

    fn refresh(&mut self) {
        if self.authenticated() {
            self.refresh_runtime();
            return;
        }
        self.job = list_jobs()
            .ok()
            .and_then(|jobs| jobs.into_iter().find(|job| job.pid == self.pid));
        self.status = if self.job.is_some() {
            "Job refreshed.".to_string()
        } else {
            format!("Job PID {} not found.", self.pid)
        };
    }

    fn refresh_runtime(&mut self) {
        self.durable = None;
        let session = self.session.as_ref().unwrap().clone();
        let result = (|| -> Result<Vec<String>, String> {
            let reference = self
                .selector
                .as_ref()
                .map_or_else(|| self.pid.to_string(), ToString::to_string);
            let response = session.execute_runtime("WRKJOB", &[format!("JOB({reference})")])?;
            let response_of_job = &response;
            let mut jobs =
                l400::service::JobView::decode(&response).map_err(|error| error.to_string())?;
            if jobs.len() != 1
                || jobs[0].number != self.pid
                || self
                    .selector
                    .as_ref()
                    .is_some_and(|s| !s.matches(jobs[0].number, &jobs[0].user, &jobs[0].name))
            {
                return Err("Runtime returned another job identity".into());
            }
            let job = jobs.remove(0);
            let lines = match self.tab {
                JobTab::Detail => {
                    let mut lines = vec![
                        format!("Job        : {}", job.qualified_name()),
                        format!("Number     : {}", job.number),
                        format!("Name       : {}", job.name),
                        format!("User       : {}", job.user),
                        format!("State      : {:?}", job.state),
                        format!("Queue      : {}", job.queue),
                        format!("Subsystem  : {}", job.subsystem),
                        format!(
                            "Worker PID : {}",
                            job.process_id
                                .map_or_else(|| "-".into(), |pid| pid.to_string())
                        ),
                        format!(
                            "Linux execution budget: {}",
                            job.execution_seconds.map_or_else(
                                || "Unavailable".into(),
                                |v| format!("{v}s (captured)")
                            )
                        ),
                        format!(
                            "Process observation: {}",
                            job.observation.as_deref().unwrap_or("Unavailable")
                        ),
                        job.sample
                            .as_ref()
                            .map(|s| {
                                format!("Linux state: {} CPU ms(process): {}", s.state, s.cpu_ms)
                            })
                            .unwrap_or_else(|| "No current process measurements".into()),
                        job.sample
                            .as_ref()
                            .map(|s| {
                                format!(
                                    "RSS KiB(estimate): {} Virtual KiB: {}",
                                    s.rss_kib, s.virtual_kib
                                )
                            })
                            .unwrap_or_default(),
                        format!(
                            "Database   : {} (at job start)",
                            match job.database_context {
                                Some(true) => "PostgreSQL",
                                Some(false) => "None",
                                None => "Unknown",
                            }
                        ),
                        format!("Command    : {}", job.command),
                        format!(
                            "Result     : {}",
                            job.result.as_deref().unwrap_or("Pending")
                        ),
                    ];
                    if let Some(priority) = &job.priority {
                        lines.splice(7..7, priority.detail_lines());
                    }
                    lines
                }
                JobTab::Wait => {
                    let response = session
                        .execute_runtime("L400DSPWAIT", &[format!("JOB({})", job.number)])?;
                    let wait = l400::service::JobWaitView::decode(&response, job.number)
                        .map_err(|e| e.to_string())?;
                    let index = response_of_job.tables[0]
                        .columns
                        .iter()
                        .position(|c| c == "SESSION_ID")
                        .ok_or_else(|| "Runtime omitted job session association".to_string())?;
                    {
                        let expected = response_of_job.tables[0].rows[0][index].as_deref();
                        if expected != wait.session.as_ref().map(|id| id.as_str()) {
                            return Err("Job session changed while querying wait; refresh".into());
                        }
                    }
                    vec![
                        format!("Wait state : {}", wait.state),
                        if wait.state == "HISTORY_REMOVED" {
                            "Message history removed; no reply content available.".into()
                        } else {
                            "Observation does not consume message history.".into()
                        },
                        format!("Active     : {}", if wait.active { "YES" } else { "NO" }),
                        format!(
                            "Session    : {}",
                            wait.session.as_ref().map_or("-", |s| s.as_str())
                        ),
                        format!("Message Q  : {}", wait.queue.as_deref().unwrap_or("-")),
                        format!(
                            "Message key: {}",
                            wait.message.map_or_else(|| "-".into(), |n| n.to_string())
                        ),
                        "Observation only; F5 revalidates. No automatic retry.".into(),
                    ]
                }
                JobTab::Log => session
                    .execute_runtime("DSPJOBLOG", &[format!("JOB({})", job.number)])?
                    .message
                    .lines()
                    .map(String::from)
                    .collect(),
                JobTab::Spool => {
                    let table = &response_of_job.tables[0];
                    let index = table
                        .columns
                        .iter()
                        .position(|c| c == "SESSION_ID")
                        .ok_or_else(|| "Runtime omitted job session association".to_string())?;
                    let expected = table.rows[0][index].as_deref();
                    let response =
                        session.execute_runtime("WRKSPLF", &[format!("JOB({})", job.number)])?;
                    super::spool::job_spool_lines(&response, &job, expected)?
                }
                JobTab::Lifecycle | JobTab::CallStack => lifecycle_lines(response_of_job),
            };
            self.durable = Some(job);
            Ok(lines)
        })();
        match result {
            Ok(lines) => {
                self.runtime_lines = lines;
                self.status = format!("Job number {} refreshed.", self.pid);
            }
            Err(error) => {
                self.scroll = 0;
                self.status = format!("Error loading job number {}: {error}", self.pid);
                self.runtime_lines = vec![self.status.clone()];
            }
        }
    }

    fn next_tab(&mut self) {
        self.tab = match self.tab {
            JobTab::Detail => JobTab::Wait,
            JobTab::Wait => JobTab::Log,
            JobTab::Log => JobTab::Spool,
            JobTab::Spool if self.authenticated() => JobTab::Lifecycle,
            JobTab::Spool => JobTab::CallStack,
            JobTab::Lifecycle | JobTab::CallStack => JobTab::Detail,
        };
        self.scroll = 0;
        if self.authenticated() {
            self.refresh();
        }
    }

    fn prev_tab(&mut self) {
        self.tab = match self.tab {
            JobTab::Detail if self.authenticated() => JobTab::Lifecycle,
            JobTab::Detail => JobTab::CallStack,
            JobTab::Log => JobTab::Wait,
            JobTab::Wait => JobTab::Detail,
            JobTab::Spool => JobTab::Log,
            JobTab::Lifecycle | JobTab::CallStack => JobTab::Spool,
        };
        self.scroll = 0;
        if self.authenticated() {
            self.refresh();
        }
    }

    fn body_lines(&self) -> Vec<String> {
        if self.authenticated() {
            return self.runtime_lines.clone();
        }
        let Some(job) = &self.job else {
            return vec![self.status.clone()];
        };
        match self.tab {
            JobTab::Detail => vec![
                format!("Name       : {}", job.name),
                format!("User       : {}", job.user),
                format!("PID        : {}", job.pid),
                format!("Status     : {}", job.status),
                format!("Subsystem  : {}", job.subsystem),
                format!("Command    : {}", job.command),
                format!(
                    "Submitted  : {}",
                    job.submitted_at.as_deref().unwrap_or("-")
                ),
                format!("Started    : {}", job.started_at.as_deref().unwrap_or("-")),
                format!("Ended      : {}", job.ended_at.as_deref().unwrap_or("-")),
                format!(
                    "Log path   : {}",
                    job.log_path
                        .as_ref()
                        .map(|path| path.display().to_string())
                        .unwrap_or_else(|| "-".to_string())
                ),
            ],
            JobTab::Wait => {
                vec!["Authenticated wait observation requires the runtime service.".into()]
            }
            JobTab::Log => job
                .log_path
                .as_ref()
                .and_then(|path| std::fs::read_to_string(path).ok())
                .map(|content| content.lines().map(str::to_string).collect())
                .unwrap_or_else(|| vec!["No job log available.".to_string()]),
            JobTab::Spool => list_job_spool(&job.name),
            JobTab::Lifecycle | JobTab::CallStack => vec![
                "Native Linux process call stack is not captured yet.".to_string(),
                format!("Command: {}", job.command),
            ],
        }
    }
}

impl Screen for WrkJob {
    fn displayed_status(&self) -> Option<&str> {
        Some(self.status.as_str())
    }

    fn contextual_help(&self) -> Vec<String> {
        let mut help = vec![
            "F11 advances to the next tab. F12 returns to the previous tab.".into(),
            "Use Up/Down or PgUp/PgDn to read. Home and End go to the first and last rows.".into(),
            "F5 refreshes the current view. F3 or Esc returns to the previous screen.".into(),
        ];
        if self.authenticated() {
            help.push(
                "For more history, use DSPJOBLOG JOB(n) FROM(sequence) on the command line.".into(),
            );
        }
        if let Some(job) = &self.durable
            && job.state == l400::scheduler::JobState::Interrupted
        {
            if job.result.as_deref() == Some("InterruptedAcknowledged") {
                help.push("Interruption already acknowledged. The job was not replayed.".into());
            } else {
                help.push(
                    "Interrupted. Review the log, database, files and spool before taking action."
                        .into(),
                );
                help.push("A committed change may remain. Do not submit the job again.".into());
                help.push(
                    "RCVJOB requires queue *ALL and explicit confirmation after review.".into(),
                );
            }
        }
        help
    }

    fn render(&mut self, frame: &mut Frame) {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(4),
                Constraint::Min(0),
                Constraint::Length(3),
                Constraint::Length(3),
            ])
            .split(crate::screens::screen_area(frame));

        self.render_header(frame, chunks[0]);
        self.render_body(frame, chunks[1]);
        self.render_status(frame, chunks[2]);
        self.render_help(frame, chunks[3]);
    }

    fn handle_key(&mut self, key: KeyEvent) -> ScreenResult {
        match key.code {
            KeyCode::F(3) | KeyCode::Esc => ScreenResult::back(),
            KeyCode::F(5) => {
                self.refresh();
                ScreenResult::none()
            }
            KeyCode::F(11) => {
                self.next_tab();
                ScreenResult::none()
            }
            KeyCode::F(12) => {
                self.prev_tab();
                ScreenResult::none()
            }
            KeyCode::Home | KeyCode::End => {
                self.scroll = if key.code == KeyCode::Home {
                    0
                } else {
                    self.max_scroll
                };
                ScreenResult::none()
            }
            KeyCode::Up | KeyCode::PageUp | KeyCode::Down | KeyCode::PageDown => {
                let amount = match key.code {
                    KeyCode::PageUp | KeyCode::PageDown => self.visible_rows,
                    _ => 1,
                };
                self.scroll = match key.code {
                    KeyCode::Up | KeyCode::PageUp => self.scroll.saturating_sub(amount),
                    _ => self.scroll.saturating_add(amount).min(self.max_scroll),
                };
                ScreenResult::none()
            }
            _ => ScreenResult::none(),
        }
    }
}

impl WrkJob {
    fn render_header(&self, frame: &mut Frame, area: Rect) {
        let block = Block::default()
            .title(format!(
                " WRKJOB {} {} ",
                if self.authenticated() {
                    "Number"
                } else {
                    "PID"
                },
                self.pid
            ))
            .style(STYLE_HEADER)
            .borders(Borders::ALL)
            .border_style(STYLE_BORDER);
        frame.render_widget(block, area);
        let tabs = if self.authenticated() {
            "Detail   Wait   Log   Spool   Lifecycle"
        } else {
            "Detail   Wait   Log   Spool   Call stack"
        };
        let inner = Rect::new(area.x + 1, area.y + 1, area.width.saturating_sub(2), 2);
        frame.render_widget(
            Paragraph::new(format!("Tab: {:?}    {tabs}", self.tab)).style(STYLE_NORMAL),
            inner,
        );
    }

    fn render_body(&mut self, frame: &mut Frame, area: Rect) {
        self.visible_rows = usize::from(area.height.saturating_sub(2)).max(1);
        let body = self.body_lines();
        let width = usize::from(area.width.saturating_sub(2));
        let rows = crate::widgets::text::wrapped_rows(body.iter().map(String::as_str), width);
        self.max_scroll = rows.len().saturating_sub(self.visible_rows);
        self.scroll = self.scroll.min(self.max_scroll);
        let mut block = Block::default()
            .borders(Borders::ALL)
            .border_style(STYLE_BORDER);
        if self.max_scroll > 0 {
            block = block.title(format!(
                " PgUp/PgDn {}-{}/{} ",
                self.scroll + 1,
                self.scroll + self.visible_rows,
                rows.len()
            ));
        }
        let text: Text = rows
            .into_iter()
            .skip(self.scroll)
            .take(self.visible_rows)
            .map(Line::from)
            .collect();
        frame.render_widget(Paragraph::new(text).style(STYLE_NORMAL).block(block), area);
    }

    fn render_status(&self, frame: &mut Frame, area: Rect) {
        frame.render_widget(
            Paragraph::new(self.status.clone())
                .style(STYLE_NORMAL)
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .border_style(STYLE_BORDER),
                ),
            area,
        );
    }

    fn render_help(&self, frame: &mut Frame, area: Rect) {
        HelpBar::new()
            .command("WRKJOB")
            .actions(vec![
                HelpAction::new("F3", "Back"),
                HelpAction::new("F5", "Refresh"),
                HelpAction::new("F11/F12", "Tabs"),
                HelpAction::new("Up/Down", "Roll"),
                HelpAction::new("Esc", "Cancel"),
            ])
            .render(frame, area);
    }
}

fn list_job_spool(job_name: &str) -> Vec<String> {
    let root = l400::resolve_l400_root();
    let candidates = [
        std::env::var_os("L400_SPOOL_DIR").map(std::path::PathBuf::from),
        Some(root.join("QUSRSYS").join("QSPL")),
    ];
    let mut lines = Vec::new();
    for dir in candidates.into_iter().flatten().filter(|dir| dir.exists()) {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file()
                    && std::fs::read_to_string(&path)
                        .map(|content| content.contains(&format!("job={job_name}")))
                        .unwrap_or(false)
                {
                    lines.push(path.display().to_string());
                }
            }
        }
    }
    if lines.is_empty() {
        lines.push("No spool files for this job.".to_string());
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::job_test_support::{job, rows, server, status};
    use l400::scheduler::JobState;

    #[test]
    fn complete_output_preserves_the_private_call_diagnostic_and_last_log_row() {
        use ratatui::{Terminal, backend::TestBackend};
        let diagnostic = "CPF0001 Private CALL cancelled before result delivery (elapsed execution deadline exceeded). Check committed effects. No replay.";
        for (width, height) in [(80, 24), (132, 27)] {
            let view = job(77, JobState::Interrupted, Some(9001));
            let message = format!("{diagnostic}\n\n{}FINAL-ROW", "row ".repeat(1024));
            let (_root, session, worker) = server(vec![
                rows(std::slice::from_ref(&view)),
                rows(std::slice::from_ref(&view)),
                status("CPF0000", &message),
                status("CPF0001", "Revoked"),
            ]);
            let mut screen = WrkJob::with_session(77, session);
            screen.tab = JobTab::Log;
            screen.refresh();
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            let mut draw = |screen: &mut WrkJob| {
                terminal.draw(|frame| screen.render(frame)).unwrap();
                terminal
                    .backend()
                    .buffer()
                    .content()
                    .iter()
                    .map(|c| c.symbol())
                    .collect::<String>()
            };
            let first = draw(&mut screen);
            assert!(
                first.contains("Check committed effects. No replay."),
                "width {width}"
            );
            assert!(!first.contains("FINAL-ROW"));
            for _ in 0..10 {
                screen.handle_key(KeyEvent::from(KeyCode::PageDown));
            }
            assert!(draw(&mut screen).contains("FINAL-ROW"));
            for _ in 0..10 {
                screen.handle_key(KeyEvent::from(KeyCode::PageUp));
            }
            assert_eq!(draw(&mut screen), first);
            screen.handle_key(KeyEvent::from(KeyCode::End));
            assert!(draw(&mut screen).contains("FINAL-ROW"));
            screen.handle_key(KeyEvent::from(KeyCode::Home));
            assert_eq!(draw(&mut screen), first);
            screen.handle_key(KeyEvent::from(KeyCode::F(5)));
            let revoked = draw(&mut screen);
            assert!(revoked.contains("Revoked"));
            assert!(!revoked.contains("CPF0001 Private CALL"));
            assert_eq!(worker.join().unwrap().len(), 4);
        }
    }

    #[test]
    fn interrupted_job_help_distinguishes_acknowledgement_and_forgets_revoked_data() {
        let mut view = job(77, JobState::Interrupted, Some(9001));
        view.result = Some("Interrupted".into());
        let first = rows(std::slice::from_ref(&view));
        view.result = Some("InterruptedAcknowledged".into());
        let (_root, session, worker) =
            server(vec![first, rows(&[view]), status("CPF0001", "Revoked")]);
        let mut screen = WrkJob::with_session(77, session);
        assert!(screen.contextual_help().join(" ").contains("RCVJOB"));
        screen.refresh();
        let help = screen.contextual_help().join(" ");
        assert!(help.contains("already acknowledged"));
        assert!(!help.contains("RCVJOB"));
        screen.refresh();
        let help = screen.contextual_help().join(" ");
        assert!(!help.contains("acknowledged") && !help.contains("RCVJOB"));
        let requests = worker.join().unwrap();
        assert_eq!(requests.len(), 3);
        assert!(requests.iter().all(|request| request.command == "WRKJOB"));
    }

    #[test]
    fn lifecycle_never_invents_legacy_facts_and_revocation_clears_the_page() {
        let view = job(77, JobState::Completed, Some(9001));
        let (_root, session, worker) = server(vec![
            rows(std::slice::from_ref(&view)),
            rows(&[view]),
            status("CPF0001", "Revoked"),
        ]);
        let mut screen = WrkJob::with_session(77, session);
        screen.prev_tab();
        assert_eq!(screen.tab, JobTab::Lifecycle);
        assert_eq!(
            screen.body_lines(),
            ["No lifecycle observations reported for this job."]
        );
        screen.scroll = 5;
        screen.refresh();
        assert_eq!(screen.scroll, 0);
        assert!(screen.durable.is_none());
        assert!(screen.body_lines()[0].contains("Revoked"));
        assert!(worker.join().unwrap().iter().all(|r| r.command == "WRKJOB"));
    }

    #[test]
    fn authenticated_detail_and_log_use_number_and_cache_rendering() {
        let view = job(77, JobState::Completed, Some(9001));
        let (_root, session, worker) = server(vec![
            rows(std::slice::from_ref(&view)),
            rows(&[view]),
            status("CPF0000", "private log\nExit(0)"),
        ]);
        let mut screen = WrkJob::with_session(77, session);
        assert!(screen.body_lines().contains(&"Number     : 77".into()));
        assert!(screen.body_lines().contains(&"Worker PID : 9001".into()));
        screen.tab = JobTab::Log;
        screen.refresh();
        assert_eq!(screen.body_lines(), ["private log", "Exit(0)"]);
        assert_eq!(screen.body_lines(), ["private log", "Exit(0)"]);
        let requests = worker.join().unwrap();
        assert_eq!(requests.len(), 3);
        assert!(
            requests
                .iter()
                .all(|request| request.arguments == ["JOB(77)"])
        );
        assert_eq!(requests[2].command, "DSPJOBLOG");
    }

    #[test]
    fn dispatch_aging_detail_renders_80x24_and_partial_refresh_purges_old_credit() {
        let view = job(77, JobState::Queued, None);
        let mut response = rows(&[view]);
        response.tables[0].columns.extend(
            [
                "JOBPTY",
                "EFFECTIVE_JOBPTY",
                "AGESTEP",
                "AGECREDIT",
                "RUNPTY",
                "NICE_TARGET",
            ]
            .map(String::from),
        );
        response.tables[0].rows[0].extend(["3", "1", "1", "2", "99", "19"].map(|v| Some(v.into())));
        let mut bad: l400::service::Response =
            serde_json::from_slice(&serde_json::to_vec(&response).unwrap()).unwrap();
        bad.tables[0].columns.pop();
        bad.tables[0].rows[0].pop();
        let (_root, session, worker) = server(vec![response, bad]);
        let mut screen = WrkJob::with_session(77, session);
        for (width, height) in [(80, 24), (132, 27)] {
            let mut terminal =
                ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
            terminal.draw(|frame| screen.render(frame)).unwrap();
            let text = terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|c| c.symbol())
                .collect::<String>();
            for expected in [
                "JOBPTY base: 3 Effective: 1",
                "Aging: 2 lost dispatches; 1/point",
                "RUNPTY: 99 Linux nice target: 19",
            ] {
                assert!(text.contains(expected), "{expected}");
            }
        }
        screen.refresh();
        assert!(screen.durable.is_none());
        assert!(
            screen
                .body_lines()
                .iter()
                .any(|l| l.contains("Incomplete dispatch priority group"))
        );
        assert!(!screen.body_lines().iter().any(|l| l.contains("Aging: 2")));
        assert_eq!(worker.join().unwrap().len(), 2);
    }

    #[test]
    fn revoked_authority_clears_cached_detail_and_log() {
        let (_root, session, worker) = server(vec![
            rows(&[job(77, JobState::Queued, None)]),
            status("CPF0001", "Not authorized"),
        ]);
        let mut screen = WrkJob::with_session(77, session);
        screen.tab = JobTab::Log;
        screen.refresh();
        assert!(screen.durable.is_none());
        assert!(screen.body_lines()[0].contains("CPF0001"));
        assert!(!screen.body_lines()[0].contains("CALL PGM"));
        assert_eq!(worker.join().unwrap().len(), 2);
    }

    #[test]
    fn wrong_identity_is_rejected_and_spool_does_not_scan_local_files() {
        let (_root, session, worker) = server(vec![
            rows(&[job(78, JobState::Queued, None)]),
            with_binding(rows(&[job(77, JobState::Queued, None)])),
            status("CPF0001", "Spool unavailable"),
        ]);
        let mut screen = WrkJob::with_session(77, session);
        assert!(screen.body_lines()[0].contains("another job identity"));
        screen.tab = JobTab::Spool;
        screen.refresh();
        assert!(screen.body_lines()[0].contains("CPF0001"));
        let requests = worker.join().unwrap();
        assert_eq!(requests.len(), 3);
        assert_eq!(requests[2].command, "WRKSPLF");
        assert_eq!(requests[2].arguments, ["JOB(77)"]);
    }
    fn with_binding(mut response: l400::service::Response) -> l400::service::Response {
        let table = &mut response.tables[0];
        table.columns.push("SESSION_ID".into());
        for row in &mut table.rows {
            row.push(Some("00000000000000000000000000000007".into()));
        }
        response
    }
    fn wait_response(state: &str) -> l400::service::Response {
        l400::service::Response {
            tables: vec![l400::service::ResultTable {
                columns: ["JOB", "SESSION_ID", "MSGQ", "MSGKEY", "STATE", "ACTIVE"]
                    .into_iter()
                    .map(String::from)
                    .collect(),
                rows: vec![vec![
                    Some("77".into()),
                    Some("00000000000000000000000000000007".into()),
                    Some("QSYS/FIXMSG".into()),
                    Some("9".into()),
                    Some(state.into()),
                    Some(if state == "WAITING" { "YES" } else { "NO" }.into()),
                ]],
            }],
            ..status("CPF0000", "wait")
        }
    }
    #[test]
    fn removed_wait_history_renders_without_delivery_or_retry() {
        let j = job(77, JobState::Completed, None);
        let (_root, session, worker) = server(vec![
            with_binding(rows(std::slice::from_ref(&j))),
            with_binding(rows(&[j])),
            wait_response("HISTORY_REMOVED"),
        ]);
        let mut screen = WrkJob::with_session(77, session);
        screen.next_tab();
        let lines = screen.body_lines();
        assert!(lines.iter().any(|l| l == "Wait state : HISTORY_REMOVED"));
        assert!(lines.iter().any(|l| l == "Active     : NO"));
        assert!(
            lines
                .iter()
                .any(|l| l.contains("no reply content available"))
        );
        for (width, height) in [(80, 24), (132, 27)] {
            let mut terminal =
                ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
            terminal.draw(|frame| screen.render(frame)).unwrap();
            let display = terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|cell| cell.symbol())
                .collect::<String>();
            assert!(display.contains("HISTORY_REMOVED"));
            assert!(display.contains("no reply content available"));
        }
        let requests = worker.join().unwrap();
        assert_eq!(requests.len(), 3);
        assert_eq!(requests[2].command, "L400DSPWAIT");
    }
    #[test]
    fn wait_tab_revalidates_and_clears_cached_metadata_on_revocation() {
        let j = job(77, JobState::Running, Some(9001));
        let (_root, session, worker) = server(vec![
            with_binding(rows(std::slice::from_ref(&j))),
            with_binding(rows(std::slice::from_ref(&j))),
            wait_response("WAITING"),
            with_binding(rows(&[j])),
            status("CPF0001", "Not authorized"),
        ]);
        let mut screen = WrkJob::with_session(77, session);
        screen.next_tab();
        assert!(
            screen
                .body_lines()
                .iter()
                .any(|l| l == "Wait state : WAITING")
        );
        assert_eq!(screen.body_lines(), screen.body_lines());
        screen.refresh();
        assert!(screen.durable.is_none());
        assert!(screen.body_lines()[0].contains("CPF0001"));
        assert!(!screen.body_lines()[0].contains("QSYS/FIXMSG"));
        let requests = worker.join().unwrap();
        assert_eq!(requests[2].command, "L400DSPWAIT");
        assert_eq!(requests[4].command, "L400DSPWAIT");
    }
    #[test]
    fn wait_tab_rejects_changed_session_and_uncertain_transport_without_retry() {
        for bad in [false, true] {
            let j = job(77, JobState::Running, Some(9001));
            let mut w = wait_response("WAITING");
            if bad {
                w.tables[0].rows[0][1] = Some("00000000000000000000000000000008".into());
            } else {
                w = status("CPF0001", "transport uncertain");
            }
            let (_root, session, worker) = server(vec![
                with_binding(rows(std::slice::from_ref(&j))),
                with_binding(rows(&[j])),
                w,
            ]);
            let mut screen = WrkJob::with_session(77, session);
            screen.next_tab();
            assert!(screen.durable.is_none());
            assert!(!screen.body_lines()[0].contains("QSYS/FIXMSG"));
            assert_eq!(worker.join().unwrap().len(), 3);
        }
    }
}
