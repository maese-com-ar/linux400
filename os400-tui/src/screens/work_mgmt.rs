use crate::screens::classic;
use crate::session::SessionContext;
use crossterm::event::{KeyCode, KeyEvent};
use l400::{WorkloadJob, end_job, hold_job, kill_job, list_jobs, release_job};
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    widgets::{Block, Borders, Paragraph},
};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::screens::{Screen, ScreenId, ScreenResult};
use crate::style::*;
use crate::widgets::help_bar::{HelpAction, HelpBar};
use crate::widgets::subfile_table::SubfileTable;

#[derive(Clone, Debug)]
pub struct JobInfo {
    pub name: String,
    pub user: String,
    pub type_: String,
    pub status: String,
    pub subsystem: String,
    pub pid: u64,
    pub command: String,
    pub log_path: String,
    pub submitted_at: Option<String>,
    pub durable: Option<l400::service::JobView>,
}
impl JobInfo {
    fn reference(&self) -> u64 {
        self.durable.as_ref().map_or(self.pid, |job| job.number)
    }
    fn can_end(&self) -> bool {
        self.durable
            .as_ref()
            .map_or(self.status == "ACTIVE", |job| job.can_end())
    }
    fn from_durable(job: l400::service::JobView) -> Self {
        Self {
            name: job.name.clone(),
            user: job.user.clone(),
            type_: "BATCH".into(),
            status: job.state.to_string(),
            subsystem: job.subsystem.clone(),
            pid: job.process_id.map_or(0, u64::from),
            command: job.command.clone(),
            log_path: "-".into(),
            submitted_at: None,
            durable: Some(job),
        }
    }
}

pub struct WorkManagement {
    jobs: Vec<JobInfo>,
    filtered_indices: Vec<usize>,
    table: SubfileTable,
    subsystem_filter: Option<String>,
    user_filter: Option<String>,
    status_filter: Option<String>,
    auto_refresh: bool,
    last_refresh: Instant,
    detail: Option<String>,
    pending_action: Option<PendingJobAction>,
    queued: VecDeque<(JobInfo, String)>,
    active: Option<JobInfo>,
    child_open: bool,
    detail_open: bool,
    session: Option<SessionContext>,
    query_command: String,
    query_arguments: Vec<String>,
    query_error: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PendingJobAction {
    EndControlled(u64),
    EndImmediate(u64),
}

impl WorkManagement {
    pub fn new() -> Self {
        Self::create(None, "WRKUSRJOB".into(), vec!["USER(*ALL)".into()], None)
    }
    pub fn with_session(session: SessionContext) -> Self {
        Self::create(
            Some(session),
            "WRKUSRJOB".into(),
            vec!["USER(*ALL)".into()],
            None,
        )
    }
    pub fn with_command(raw: Option<&str>, session: SessionContext) -> Self {
        let raw = raw.unwrap_or("WRKACTJOB");
        let config = (|| -> Result<(String, Vec<String>), String> {
            let tokens = l400::cl::tokenize(raw).map_err(|e| e.to_string())?;
            let cmd = tokens
                .first()
                .ok_or("Job command required")?
                .to_ascii_uppercase();
            if !["WRKACTJOB", "WRKUSRJOB"].contains(&cmd.as_str()) {
                return Err("Unsupported job view".into());
            }
            if tokens[1..]
                .iter()
                .any(|t| l400::cl::named_argument(t).ok().flatten().is_none())
            {
                return Err("Keyword job view parameters required".into());
            }
            let fields =
                l400::cl::parse_fields(&tokens[1..].join(" ")).map_err(|e| e.to_string())?;
            if cmd == "WRKACTJOB" {
                if !session.uses_runtime() && !fields.is_empty() {
                    return Err("WRKACTJOB filters require an authenticated job".into());
                }
                l400::service::ActiveJobQuery::parse(&fields).map_err(|e| e.to_string())?;
                return Ok((cmd, tokens[1..].to_vec()));
            }
            if fields.keys().any(|k| k != "USER") {
                return Err("Unsupported WRKUSRJOB parameter".into());
            }
            let user = fields
                .get("USER")
                .map(String::as_str)
                .unwrap_or("*CURRENT")
                .parse::<l400::service::JobUserFilter>()
                .map_err(|e| e.to_string())?;
            Ok((cmd, vec![format!("USER({user})")]))
        })();
        match config {
            Ok((cmd, args)) => Self::create(Some(session), cmd, args, None),
            Err(e) => Self::create(Some(session), "WRKACTJOB".into(), vec![], Some(e)),
        }
    }
    fn authenticated(&self) -> bool {
        self.session
            .as_ref()
            .is_some_and(SessionContext::uses_runtime)
    }
    fn create(
        session: Option<SessionContext>,
        query_command: String,
        query_arguments: Vec<String>,
        query_error: Option<String>,
    ) -> Self {
        let authenticated = session.as_ref().is_some_and(SessionContext::uses_runtime);
        let mut screen = Self {
            jobs: Vec::new(),
            filtered_indices: Vec::new(),
            table: if authenticated {
                SubfileTable::new(
                    vec!["Opt", "Number", "Job", "User", "Status", "JobQ"],
                    vec![3, 20, 14, 12, 14, 10],
                )
                .with_title("Durable jobs")
            } else {
                SubfileTable::new(
                    vec!["Opt", "Job", "User", "Type", "Status", "Subsystem", "PID"],
                    vec![3, 14, 12, 10, 14, 12, 8],
                )
                .with_title("Active jobs")
            },
            subsystem_filter: None,
            user_filter: None,
            status_filter: None,
            auto_refresh: true,
            last_refresh: Instant::now(),
            detail: None,
            pending_action: None,
            queued: VecDeque::new(),
            active: None,
            child_open: false,
            detail_open: false,
            session,
            query_command,
            query_arguments,
            query_error,
        };
        screen.refresh();
        screen
    }

    fn map_job(job: WorkloadJob) -> JobInfo {
        JobInfo {
            submitted_at: job.submitted_at,
            durable: None,
            name: job.name,
            user: job.user,
            type_: match job.workload {
                l400::WorkloadType::Interactive => "INTERACT".to_string(),
                l400::WorkloadType::Batch => "BATCH".to_string(),
            },
            status: job.status.to_string(),
            subsystem: job.subsystem,
            pid: job.pid,
            command: job.command,
            log_path: job
                .log_path
                .map(|path| path.display().to_string())
                .unwrap_or_else(|| "-".to_string()),
        }
    }

    fn load_jobs(&self) -> Result<Vec<JobInfo>, String> {
        if let Some(error) = &self.query_error {
            return Err(error.clone());
        }
        if self.authenticated() {
            let response = self
                .session
                .as_ref()
                .unwrap()
                .execute_runtime(&self.query_command, &self.query_arguments)?;
            return l400::service::JobView::decode(&response)
                .and_then(|jobs| {
                    if self.query_command == "WRKACTJOB"
                        && jobs.iter().any(|j| {
                            !matches!(
                                j.state,
                                l400::scheduler::JobState::Starting
                                    | l400::scheduler::JobState::Running
                                    | l400::scheduler::JobState::RunningHeld
                                    | l400::scheduler::JobState::Ending
                            )
                        })
                    {
                        return Err(std::io::Error::other(
                            "Non-active job in WRKACTJOB response",
                        ));
                    }
                    if self.query_command == "WRKACTJOB" {
                        let fields = l400::cl::parse_fields(&self.query_arguments.join(" "))
                            .map_err(std::io::Error::other)?;
                        let selection = l400::service::ActiveJobQuery::parse(&fields)?;
                        let current = self.session.as_ref().unwrap().snapshot().user_profile;
                        if jobs.iter().any(|job| !selection.accepts(job, &current)) {
                            return Err(std::io::Error::other(
                                "Job outside the requested selection",
                            ));
                        }
                    }
                    Ok(jobs.into_iter().map(JobInfo::from_durable).collect())
                })
                .map_err(|error| error.to_string());
        }
        list_jobs()
            .map(|jobs| jobs.into_iter().map(Self::map_job).collect())
            .map_err(|error| error.to_string())
    }

    fn refresh(&mut self) {
        let selected = self.selected_job().cloned();
        match self.load_jobs() {
            Ok(jobs) => self.jobs = jobs,
            Err(error) => {
                self.jobs.clear();
                self.queued.clear();
                self.detail = Some(format!("Error loading jobs: {error}"));
            }
        }
        self.apply_filters();
        if let Some(target) = selected.as_ref()
            && let Some(index) = self.target_index(target)
        {
            self.table.select(index);
        }
        self.last_refresh = Instant::now();
    }

    fn apply_filters(&mut self) {
        self.filtered_indices = self
            .jobs
            .iter()
            .enumerate()
            .filter(|(_, job)| {
                self.subsystem_filter
                    .as_deref()
                    .map(|value| job.subsystem.eq_ignore_ascii_case(value))
                    .unwrap_or(true)
                    && self
                        .user_filter
                        .as_deref()
                        .map(|value| job.user.eq_ignore_ascii_case(value))
                        .unwrap_or(true)
                    && self
                        .status_filter
                        .as_deref()
                        .map(|value| job.status.eq_ignore_ascii_case(value))
                        .unwrap_or(true)
            })
            .map(|(index, _)| index)
            .collect();

        let rows = self
            .filtered_indices
            .iter()
            .filter_map(|index| self.jobs.get(*index))
            .map(|job| {
                if let Some(durable) = &job.durable {
                    return vec![
                        " ".into(),
                        format!("{:06}", durable.number),
                        job.name.clone(),
                        job.user.clone(),
                        job.status.clone(),
                        durable.queue.clone(),
                    ];
                }
                vec![
                    " ".to_string(),
                    job.name.clone(),
                    job.user.clone(),
                    job.type_.clone(),
                    job.status.clone(),
                    job.subsystem.clone(),
                    job.reference().to_string(),
                ]
            })
            .collect::<Vec<_>>();
        self.table.set_rows(rows);
    }

    fn selected_job(&self) -> Option<&JobInfo> {
        let visible_index = self.table.selected()?;
        let job_index = *self.filtered_indices.get(visible_index)?;
        self.jobs.get(job_index)
    }

    fn cycle_subsystem_filter(&mut self) {
        if self.authenticated() {
            let names: std::collections::BTreeSet<_> =
                self.jobs.iter().map(|job| job.subsystem.clone()).collect();
            self.subsystem_filter = names.into_iter().find(|name| {
                self.subsystem_filter
                    .as_ref()
                    .is_none_or(|current| name > current)
            });
            self.apply_filters();
            return;
        }
        self.subsystem_filter = match self.subsystem_filter.as_deref() {
            None => Some("QINTER".to_string()),
            Some("QINTER") => Some("QBATCH".to_string()),
            _ => None,
        };
        self.apply_filters();
    }

    fn cycle_status_filter(&mut self) {
        self.status_filter = match self.status_filter.as_deref() {
            None => Some("ACTIVE".to_string()),
            Some("ACTIVE") => Some("HELD".to_string()),
            _ => None,
        };
        self.apply_filters();
    }

    fn cycle_user_filter(&mut self) {
        self.user_filter = match self.user_filter.as_deref() {
            None => Some(
                self.session
                    .as_ref()
                    .map_or_else(l400::current_l400_user, |session| {
                        session.snapshot().user_profile
                    }),
            ),
            Some(_) => None,
        };
        self.apply_filters();
    }

    fn show_detail(&mut self) {
        self.detail = self.selected_job().map(|job| {
            if let Some(durable) = &job.durable {
                let mut text = format!(
                    "Job  {}  State  {:?}\nQueue  {}  Subsystem  {}\nCommand  {}\nResult  {}\nProcess observation  {}",
                    durable.qualified_name(), durable.state, durable.queue, durable.subsystem,
                    durable.command, durable.result.as_deref().unwrap_or("Pending"),
                    durable.observation.as_deref().unwrap_or("Unavailable")
                );
                if let Some(seconds) = durable.execution_seconds {
                    text.push_str(&format!(" (Linux budget: {seconds}s)"));
                }
                if let Some(priority) = &durable.priority {
                    text.push('\n');
                    text.push_str(&priority.detail_lines().join("\n"));
                }
                if let Some(sample) = &durable.sample {
                    text.push_str(&format!(
                        "\nLinux state: {} CPU ms(process): {}\nRSS KiB(estimate): {} Virtual KiB: {}",
                        sample.state, sample.cpu_ms, sample.rss_kib, sample.virtual_kib
                    ));
                }
                return text;
            }
            format!(
                "Job: {}  PID: {}  User: {}  Status: {}  SBS: {}\nCommand: {}\nLog: {}",
                job.name, job.pid, job.user, job.status, job.subsystem, job.command, job.log_path
            )
        });
        if self.detail.is_none() {
            self.detail = Some("No job selected.".to_string());
        }
    }

    fn hold_selected_job(&mut self) {
        if !self.validate_active() {
            return;
        }
        let Some(job) = self.selected_job() else {
            self.detail = Some("No job selected.".to_string());
            return;
        };
        let pid = job.reference();
        let name = job.name.clone();
        let result = if self.authenticated() {
            self.runtime_control("HLDJOB", pid, None)
        } else {
            hold_job(pid)
                .map(|_| "Hold acknowledged".to_string())
                .map_err(|error| error.to_string())
        };
        self.detail = match result {
            Ok(message) => Some(format!("Job {name}: {message}")),
            Err(error) => Some(format!("Error holding job {name}: {error}")),
        };
        if self
            .detail
            .as_deref()
            .is_some_and(|text| text.starts_with("Error"))
        {
            self.queued.clear();
        }
        self.refresh();
    }

    fn release_selected_job(&mut self) {
        if !self.validate_active() {
            return;
        }
        let Some(job) = self.selected_job() else {
            self.detail = Some("No job selected.".to_string());
            return;
        };
        let pid = job.reference();
        let name = job.name.clone();
        let result = if self.authenticated() {
            self.runtime_control("RLSJOB", pid, None)
        } else {
            release_job(pid)
                .map(|_| "Release acknowledged".to_string())
                .map_err(|error| error.to_string())
        };
        self.detail = match result {
            Ok(message) => Some(format!("Job {name}: {message}")),
            Err(error) => Some(format!("Error releasing job {name}: {error}")),
        };
        if self
            .detail
            .as_deref()
            .is_some_and(|text| text.starts_with("Error"))
        {
            self.queued.clear();
        }
        self.refresh();
    }

    fn request_end_selected_job(&mut self, immediate: bool) {
        let Some(job) = self.selected_job() else {
            self.detail = Some("No job selected.".to_string());
            return;
        };
        if !job.can_end() {
            let message = format!("Job {} cannot be ended in state {}.", job.name, job.status);
            self.queued.clear();
            self.detail = Some(message);
            return;
        }
        let pid = job.reference();
        let label = if job.durable.is_some() {
            "number"
        } else {
            "PID"
        };
        let name = job.name.clone();
        self.pending_action = Some(if immediate {
            PendingJobAction::EndImmediate(pid)
        } else {
            PendingJobAction::EndControlled(pid)
        });
        self.detail = Some(format!(
            "Confirm {} end for job {} {}={}. Enter=Confirm F12=Cancel.",
            if immediate { "*IMMED" } else { "*CNTRLD" },
            name,
            label,
            pid
        ));
    }

    fn confirm_end_job(&mut self) {
        if !self.validate_active() {
            self.pending_action = None;
            return;
        }
        let Some(action) = self.pending_action.take() else {
            return;
        };
        let refusal = match self.selected_job() {
            Some(job) if job.can_end() => None,
            Some(job) => Some(format!(
                "Job {} cannot be ended in state {}. Remaining options cancelled.",
                job.name, job.status
            )),
            None => Some("No job selected; remaining options cancelled.".to_string()),
        };
        if let Some(message) = refusal {
            self.queued.clear();
            self.detail = Some(message);
            return;
        }
        let pid = match action {
            PendingJobAction::EndControlled(pid) | PendingJobAction::EndImmediate(pid) => pid,
        };
        let name = self
            .jobs
            .iter()
            .find(|job| job.reference() == pid)
            .map(|job| job.name.clone())
            .unwrap_or_else(|| pid.to_string());
        let result = if self.authenticated() {
            self.runtime_control(
                "ENDJOB",
                pid,
                Some(match action {
                    PendingJobAction::EndControlled(_) => "*CNTRLD",
                    PendingJobAction::EndImmediate(_) => "*IMMED",
                }),
            )
        } else {
            match action {
                PendingJobAction::EndControlled(_) => end_job(pid),
                PendingJobAction::EndImmediate(_) => kill_job(pid),
            }
            .map(|_| "Local end requested".to_string())
            .map_err(|error| error.to_string())
        };
        self.detail = match result {
            Ok(message) => Some(format!("Job {name}: {message}")),
            Err(error) => Some(format!("Error ending job {name}: {error}")),
        };
        if self
            .detail
            .as_deref()
            .is_some_and(|text| text.starts_with("Error"))
        {
            self.queued.clear();
        }
        self.refresh();
    }
    fn runtime_control(
        &self,
        command: &str,
        number: u64,
        option: Option<&str>,
    ) -> Result<String, String> {
        let selected = self
            .selected_job()
            .and_then(|j| j.durable.as_ref())
            .filter(|j| j.number == number)
            .ok_or("Selected job identity unavailable")?;
        let identity = selected
            .qualified_name()
            .parse::<l400::service::JobSelector>()
            .map_err(|error| error.to_string())?;
        let mut arguments = vec![format!("JOB({identity})")];
        if let Some(option) = option {
            arguments.push(format!("OPTION({option})"));
        }
        self.session
            .as_ref()
            .ok_or("Runtime context missing")?
            .execute_runtime(command, &arguments)
            .map(|response| response.message)
    }
    fn same_target(left: &JobInfo, right: &JobInfo) -> bool {
        match (&left.durable, &right.durable) {
            (Some(left), Some(right)) => {
                left.number == right.number
                    && left.uid == right.uid
                    && left.name == right.name
                    && left.user == right.user
                    && left.command == right.command
                    && left.queue == right.queue
            }
            (None, None) => {
                left.pid == right.pid
                    && left.name == right.name
                    && left.user == right.user
                    && left.submitted_at == right.submitted_at
                    && left.command == right.command
            }
            _ => false,
        }
    }

    fn target_index(&self, target: &JobInfo) -> Option<usize> {
        self.filtered_indices
            .iter()
            .position(|index| Self::same_target(&self.jobs[*index], target))
    }

    fn validate_active(&mut self) -> bool {
        let Some(target) = self.active.clone() else {
            return true;
        };
        self.refresh();
        if let Some(index) = self.target_index(&target) {
            self.table.select(index);
            true
        } else {
            self.queued.clear();
            self.detail = Some(format!(
                "Error: job {} changed or disappeared, or could not be revalidated; remaining options cancelled. {}",
                target.name,
                self.detail.as_deref().unwrap_or("")
            ));
            false
        }
    }

    fn process_options(&mut self) -> ScreenResult {
        while let Some((target, option)) = self.queued.pop_front() {
            self.active = Some(target.clone());
            let Some(index) = self.target_index(&target) else {
                self.queued.clear();
                self.detail =
                    Some("Error: selected job disappeared; remaining options cancelled.".into());
                return ScreenResult::none();
            };
            self.table.select(index);
            match option.as_str() {
                "3" => self.hold_selected_job(),
                "4" => self.request_end_selected_job(false),
                "5" => {
                    self.show_detail();
                    self.detail_open = true;
                }
                "6" => self.release_selected_job(),
                "8" => {
                    self.child_open = true;
                    return ScreenResult::with_data(
                        ScreenId::WrkJob,
                        target
                            .durable
                            .as_ref()
                            .map(l400::service::JobView::qualified_name)
                            .unwrap_or_else(|| target.reference().to_string()),
                    );
                }
                _ => {
                    self.queued.clear();
                    self.detail = Some(format!(
                        "Invalid option {option}; remaining options cancelled."
                    ));
                }
            }
            if self.pending_action.is_some() || self.detail_open {
                return ScreenResult::none();
            }
        }
        self.active = None;
        ScreenResult::none()
    }
}

impl Screen for WorkManagement {
    #[cfg(feature = "terminal-5250")]
    fn device_table(&mut self) -> Option<&mut crate::widgets::SubfileTable> {
        (self.detail.is_none()
            && !self.detail_open
            && self.pending_action.is_none()
            && !self.child_open)
            .then_some(&mut self.table)
    }

    fn displayed_status(&self) -> Option<&str> {
        self.detail.as_deref()
    }

    fn activate(&mut self) -> ScreenResult {
        if self.child_open {
            self.child_open = false;
            self.refresh();
            return self.process_options();
        }
        ScreenResult::none()
    }

    fn contextual_help(&self) -> Vec<String> {
        vec![if self.pending_action.is_some() {
            "Enter ends the captured job. F12/Esc cancels this operation and the remaining options."
        } else if self.detail_open {
            "F12/Esc closes job details and continues the remaining options."
        } else {
            "Enter submits all Opt rows in order: 3=Hold 4=End 5=Display 6=Release 8=Work with job. Each end requires confirmation."
        }.into()]
    }

    fn render(&mut self, frame: &mut Frame) {
        if self.auto_refresh
            && self.pending_action.is_none()
            && !self.detail_open
            && self.queued.is_empty()
            && !self.table.has_options()
            && self.last_refresh.elapsed() >= Duration::from_secs(5)
        {
            self.refresh();
        }

        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(7), // Header
                Constraint::Min(0),    // Jobs table
                Constraint::Length(1), // Ruler line
                Constraint::Length(2), // Help
            ])
            .split(crate::screens::screen_area(frame));

        self.render_header(frame, chunks[0]);
        self.render_jobs(frame, chunks[1]);
        render_ruler(frame, chunks[2]);
        self.render_help(frame, chunks[3]);
    }

    fn handle_key(&mut self, key: KeyEvent) -> ScreenResult {
        if self.detail_open {
            if matches!(key.code, KeyCode::F(12) | KeyCode::Esc) {
                self.detail_open = false;
                self.detail = None;
                return self.process_options();
            }
            return ScreenResult::none();
        }
        if self.pending_action.is_some() {
            return match key.code {
                KeyCode::Enter => {
                    self.confirm_end_job();
                    self.process_options()
                }
                KeyCode::F(12) | KeyCode::Esc => {
                    self.pending_action = None;
                    self.queued.clear();
                    self.active = None;
                    self.detail = Some("End job cancelled.".to_string());
                    ScreenResult::none()
                }
                _ => ScreenResult::none(),
            };
        }

        if self.table.edit_option(key) {
            return ScreenResult::none();
        }
        if key.code == KeyCode::Enter {
            self.queued = self
                .table
                .take_options()
                .into_iter()
                .filter_map(|(index, option)| {
                    self.filtered_indices
                        .get(index)
                        .and_then(|index| self.jobs.get(*index))
                        .cloned()
                        .map(|job| (job, option))
                })
                .collect();
            return self.process_options();
        }
        match key.code {
            KeyCode::F(3) | KeyCode::F(12) => ScreenResult::back(),
            KeyCode::F(4) if self.authenticated() && self.query_error.is_none() => {
                let command = std::iter::once(self.query_command.clone())
                    .chain(self.query_arguments.iter().cloned())
                    .collect::<Vec<_>>()
                    .join(" ");
                ScreenResult::with_data(ScreenId::CommandPrompt, command)
            }
            KeyCode::F(4) => ScreenResult::goto(ScreenId::CommandLine),
            KeyCode::Up => {
                self.table.select_prev();
                ScreenResult::none()
            }
            KeyCode::Down => {
                self.table.select_next();
                ScreenResult::none()
            }
            KeyCode::PageUp => {
                self.table.page_up();
                ScreenResult::none()
            }
            KeyCode::PageDown => {
                self.table.page_down();
                ScreenResult::none()
            }
            KeyCode::F(5) => {
                self.refresh();
                ScreenResult::none()
            }
            KeyCode::F(9) if self.authenticated() => ScreenResult::goto(ScreenId::InteractiveJobs),
            KeyCode::F(6) => {
                self.cycle_subsystem_filter();
                ScreenResult::none()
            }
            KeyCode::F(7) => {
                self.cycle_status_filter();
                ScreenResult::none()
            }
            KeyCode::F(8) => {
                self.cycle_user_filter();
                ScreenResult::none()
            }
            KeyCode::F(21) => {
                self.auto_refresh = !self.auto_refresh;
                self.detail = Some(format!(
                    "Auto-refresh {}.",
                    if self.auto_refresh {
                        "enabled"
                    } else {
                        "disabled"
                    }
                ));
                ScreenResult::none()
            }
            KeyCode::F(11) => {
                self.show_detail();
                self.detail_open = true;
                ScreenResult::none()
            }
            KeyCode::F(10) => {
                self.active = self.selected_job().cloned();
                self.request_end_selected_job(true);
                ScreenResult::none()
            }
            _ => ScreenResult::none(),
        }
    }
}

impl WorkManagement {
    fn render_header(&self, frame: &mut Frame, area: Rect) {
        classic::title(
            frame,
            area,
            "",
            if self.authenticated() {
                if self.query_command == "WRKACTJOB" {
                    "Work with Active Jobs"
                } else {
                    "Work with User Jobs"
                }
            } else {
                "Work with Active Jobs"
            },
        );
        classic::line(
            frame,
            area,
            2,
            1,
            format!(
                "Subsystem: {}   User: {}   Status: {}",
                self.subsystem_filter.as_deref().unwrap_or("*ALL"),
                self.user_filter.as_deref().unwrap_or("*ALL"),
                self.status_filter.as_deref().unwrap_or("*ALL")
            ),
            STYLE_NORMAL,
        );
        if self.authenticated() && !self.query_arguments.is_empty() {
            let filters = self
                .query_arguments
                .iter()
                .filter(|arg| !arg.to_ascii_uppercase().starts_with("OBJID("))
                .cloned()
                .collect::<Vec<_>>()
                .join(" ");
            classic::line(frame, area, 3, 1, format!("Query  {filters}"), STYLE_NORMAL);
        }
        classic::line(
            frame,
            area,
            4,
            1,
            if self.authenticated() {
                "Type options, press Enter. F4=Prompt query   F9=Interactive jobs"
            } else {
                "Type options, press Enter."
            },
            STYLE_NORMAL,
        );
        classic::line(
            frame,
            area,
            5,
            1,
            "3=Hold  4=End  5=Display details  6=Release  8=Work with job",
            STYLE_NORMAL,
        );
    }

    fn render_jobs(&mut self, frame: &mut Frame, area: Rect) {
        self.table.render(frame, area);

        if let Some(detail) = &self.detail {
            // Durable jobs also include priority and process observations.
            // Size the detail to its content so those lines remain visible.
            let desired = if self.detail_open {
                detail
                    .lines()
                    .count()
                    .saturating_add(2)
                    .min(u16::MAX as usize) as u16
            } else {
                5
            };
            let height = desired.min(area.height);
            let popup = Rect::new(
                area.x.saturating_add(2),
                area.y.saturating_add(area.height.saturating_sub(height)),
                area.width.saturating_sub(4),
                height,
            );
            let block = Block::default()
                .title(" Job detail ")
                .borders(Borders::ALL)
                .border_style(STYLE_BORDER);
            let inner = block.inner(popup);
            frame.render_widget(block, popup);
            frame.render_widget(Paragraph::new(detail.clone()).style(STYLE_NORMAL), inner);
        }
    }

    fn render_help(&self, frame: &mut Frame, area: Rect) {
        let actions = if self.pending_action.is_some() {
            vec![
                HelpAction::new("F1", "Help"),
                HelpAction::new("Enter", "Confirm"),
                HelpAction::new("F12", "Cancel batch"),
            ]
        } else if self.detail_open {
            vec![
                HelpAction::new("F1", "Help"),
                HelpAction::new("F12", "Continue"),
            ]
        } else {
            vec![
                HelpAction::new("F1", "Help"),
                HelpAction::new("F3", "Back"),
                HelpAction::new("F5", "Refresh"),
                HelpAction::new("F6/F7/F8", "Filters"),
                HelpAction::new("F21", "Auto"),
                HelpAction::new("3/4/5/6/8", "Options"),
                HelpAction::new("F10", "End immed"),
                HelpAction::new("F12", "Cancel"),
            ]
        };
        HelpBar::new()
            .command(&self.query_command)
            .actions(actions)
            .render(frame, area);
    }
}

impl Default for WorkManagement {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::WorkManagement;
    use crate::screens::Screen;
    use crossterm::event::{KeyCode, KeyEvent};

    #[test]
    fn empty_subfile_has_no_action_and_direct_end_reports_missing_job() {
        let mut screen = WorkManagement::new();
        screen.jobs.clear();
        screen.apply_filters();
        screen.handle_key(KeyEvent::from(KeyCode::Char('3')));
        screen.handle_key(KeyEvent::from(KeyCode::Enter));
        assert!(screen.detail.is_none());
        screen.handle_key(KeyEvent::from(KeyCode::F(10)));
        assert_eq!(screen.detail.as_deref(), Some("No job selected."));
    }

    #[test]
    fn auto_refresh_toggle_changes_state() {
        let mut screen = WorkManagement::new();
        assert!(screen.auto_refresh);
        screen.handle_key(KeyEvent::from(KeyCode::F(21)));
        assert!(!screen.auto_refresh);
    }
    fn fixture() -> WorkManagement {
        let mut screen = WorkManagement::new();
        screen.auto_refresh = false;
        screen.jobs = ["AA", "BB"]
            .into_iter()
            .enumerate()
            .map(|(index, name)| super::JobInfo {
                name: name.into(),
                user: "TEST".into(),
                type_: "BATCH".into(),
                status: "ACTIVE".into(),
                subsystem: "QBATCH".into(),
                pid: 90000000 + index as u64,
                command: "TEST".into(),
                log_path: "-".into(),
                submitted_at: Some("fixture".into()),
                durable: None,
            })
            .collect();
        screen.apply_filters();
        screen
    }

    fn option(screen: &mut WorkManagement, index: usize, option: char) {
        screen.table.select(index);
        screen.handle_key(KeyEvent::from(KeyCode::Char(option)));
    }

    #[test]
    fn details_continue_in_row_order_before_end_confirmation() {
        let mut screen = fixture();
        option(&mut screen, 0, '5');
        option(&mut screen, 1, '4');
        screen.handle_key(KeyEvent::from(KeyCode::Enter));
        assert!(screen.detail.as_deref().unwrap().contains("AA"));
        for (width, height) in [(80, 24), (132, 27)] {
            let mut terminal =
                ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
            terminal.draw(|frame| screen.render(frame)).unwrap();
            let text: String = terminal
                .backend()
                .buffer()
                .content
                .iter()
                .map(|cell| cell.symbol())
                .collect();
            assert!(text.contains("Continue"));
        }
        screen.handle_key(KeyEvent::from(KeyCode::F(12)));
        assert!(screen.pending_action.is_some());
        assert!(screen.detail.as_deref().unwrap().contains("BB"));
        assert!(screen.contextual_help()[0].contains("ends"));
        screen.handle_key(KeyEvent::from(KeyCode::Esc));
        assert!(screen.queued.is_empty());
    }

    #[test]
    fn vanished_job_during_end_confirmation_cancels_next_option() {
        let mut screen = fixture();
        option(&mut screen, 0, '4');
        option(&mut screen, 1, '5');
        screen.handle_key(KeyEvent::from(KeyCode::Enter));
        // Fictitious PIDs never exist in the registry; validation must fail before signalling.
        screen.handle_key(KeyEvent::from(KeyCode::Enter));
        assert!(
            screen
                .detail
                .as_deref()
                .unwrap()
                .contains("changed or disappeared")
        );
        assert!(screen.queued.is_empty());
        assert!(!screen.detail_open);
    }

    #[test]
    fn invalid_option_stops_batch_and_same_pid_replacement_is_distinct() {
        let mut screen = fixture();
        option(&mut screen, 0, '9');
        option(&mut screen, 1, '4');
        screen.handle_key(KeyEvent::from(KeyCode::Enter));
        assert!(screen.pending_action.is_none());
        assert!(screen.queued.is_empty());
        let original = screen.jobs[0].clone();
        screen.jobs[0].submitted_at = Some("replacement".into());
        assert!(screen.target_index(&original).is_none());
    }

    #[test]
    fn child_job_display_resumes_batch_on_activation() {
        let mut screen = fixture();
        option(&mut screen, 0, '8');
        option(&mut screen, 1, '5');
        let result = screen.handle_key(KeyEvent::from(KeyCode::Enter));
        assert_eq!(result.next, Some(crate::screens::ScreenId::WrkJob));
        assert_eq!(result.data.as_deref(), Some("90000000"));
        assert_eq!(screen.queued.len(), 1);
        screen.activate();
        assert!(!screen.child_open);
        assert!(screen.queued.is_empty());
        assert!(screen.detail.as_deref().unwrap().contains("disappeared"));
    }
    #[test]
    fn expanded_details_show_process_metrics_after_priority_lines() {
        for (width, height) in [(80, 24), (132, 27)] {
            let mut screen = fixture();
            screen.auto_refresh = false;
            screen.detail_open = true;
            screen.detail = Some("Job: DBDEMO\nCommand: CALL\nResult: Pending\nProcess observation: CURRENT\nBudget: 30s\nPriority requested: 20\nPriority effective: 0\nLinux state: S CPU ms(process): 5\nRSS KiB(estimate): 100 Virtual KiB: 200".into());
            let mut terminal =
                ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
            terminal.draw(|frame| screen.render(frame)).unwrap();
            let text: String = terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|cell| cell.symbol())
                .collect();
            assert!(text.contains("CPU ms(process)"), "{text}");
            assert!(text.contains("RSS KiB(estimate)"), "{text}");
        }
    }
    #[test]
    fn automatic_refresh_preserves_unsubmitted_options() {
        let mut screen = fixture();
        screen.auto_refresh = true;
        screen.last_refresh = std::time::Instant::now() - std::time::Duration::from_secs(10);
        option(&mut screen, 1, '4');
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
        terminal.draw(|frame| screen.render(frame)).unwrap();
        assert_eq!(screen.table.take_options(), vec![(1, "4".into())]);
        assert_eq!(screen.jobs.len(), 2);
    }
    #[test]
    fn durable_selection_survives_pid_and_state_changes_without_crossing_backends() {
        use super::super::job_test_support::job;
        use l400::scheduler::JobState;
        let pending = super::JobInfo::from_durable(job(77, JobState::Queued, None));
        let running = super::JobInfo::from_durable(job(77, JobState::Running, Some(8888)));
        assert!(WorkManagement::same_target(&pending, &running));
        assert_eq!(running.reference(), 77);
        let replacement = super::JobInfo::from_durable(job(78, JobState::Running, Some(8888)));
        assert!(!WorkManagement::same_target(&running, &replacement));
        assert!(!WorkManagement::same_target(&running, &fixture().jobs[0]));
    }
    #[test]
    fn authenticated_hold_uses_number_and_refreshes_observed_server_state() {
        use super::super::job_test_support::{job, rows, server, status};
        use l400::scheduler::JobState;
        let queued = job(77, JobState::Queued, None);
        let held = job(77, JobState::Held, None);
        let (_root, session, worker) = server(vec![
            rows(std::slice::from_ref(&queued)),
            rows(&[queued]),
            status("CPF0000", "Hold acknowledged"),
            rows(&[held]),
        ]);
        let mut screen = WorkManagement::with_session(session);
        screen.auto_refresh = false;
        option(&mut screen, 0, '3');
        screen.handle_key(KeyEvent::from(KeyCode::Enter));
        assert_eq!(
            screen.jobs[0].durable.as_ref().unwrap().state,
            JobState::Held
        );
        let requests = worker.join().unwrap();
        assert_eq!(requests.len(), 4);
        assert_eq!(requests[2].command, "HLDJOB");
        assert_eq!(requests[2].arguments, ["JOB(000077/USER/TEST)"]);
    }
    #[test]
    fn pending_end_can_be_cancelled_without_sending_a_control() {
        use super::super::job_test_support::{job, rows, server};
        use l400::scheduler::JobState;
        let (_root, session, worker) = server(vec![rows(&[job(77, JobState::Queued, None)])]);
        let mut screen = WorkManagement::with_session(session);
        option(&mut screen, 0, '4');
        screen.handle_key(KeyEvent::from(KeyCode::Enter));
        assert_eq!(
            screen.pending_action,
            Some(super::PendingJobAction::EndControlled(77))
        );
        assert!(screen.detail.as_deref().unwrap().contains("number=77"));
        screen.handle_key(KeyEvent::from(KeyCode::F(12)));
        assert!(screen.pending_action.is_none());
        assert_eq!(worker.join().unwrap().len(), 1);
    }
    #[test]
    fn changed_durable_owner_during_confirmation_stops_the_batch() {
        use super::super::job_test_support::{job, rows, server};
        use l400::scheduler::JobState;
        let original = job(77, JobState::Queued, None);
        let mut changed = original.clone();
        changed.uid = 2002;
        let (_root, session, worker) = server(vec![rows(&[original]), rows(&[changed])]);
        let mut screen = WorkManagement::with_session(session);
        option(&mut screen, 0, '4');
        screen.handle_key(KeyEvent::from(KeyCode::Enter));
        screen.handle_key(KeyEvent::from(KeyCode::Enter));
        assert!(screen.pending_action.is_none());
        assert!(
            screen
                .detail
                .as_deref()
                .unwrap()
                .contains("remaining options cancelled")
        );
        assert!(
            worker
                .join()
                .unwrap()
                .iter()
                .all(|request| request.command == "WRKUSRJOB")
        );
    }
    #[test]
    fn end_confirmation_revalidates_identity_for_controlled_and_immediate_requests() {
        use super::super::job_test_support::{job, rows, server_until_disconnect, status};
        use l400::scheduler::JobState;
        for immediate in [false, true] {
            let original = job(77, JobState::Queued, None);
            let mut replacement = original.clone();
            replacement.uid = 2002;
            let mut queries = 0;
            let (_root, session, worker) = server_until_disconnect(move |request| {
                if request.command == "WRKUSRJOB" {
                    queries += 1;
                    rows(std::slice::from_ref(if queries == 1 {
                        &original
                    } else {
                        &replacement
                    }))
                } else {
                    status("CPF0000", "fixture control acknowledged")
                }
            });
            let mut screen = WorkManagement::with_session(session);
            if immediate {
                screen.handle_key(KeyEvent::from(KeyCode::F(10)));
            } else {
                option(&mut screen, 0, '4');
                screen.handle_key(KeyEvent::from(KeyCode::Enter));
            }
            assert!(screen.pending_action.is_some());
            screen.handle_key(KeyEvent::from(KeyCode::Enter));
            let detail = screen.detail.clone();
            let pending = screen.pending_action.is_some();
            drop(screen);
            let requests = worker.join().unwrap();
            assert_eq!(requests.len(), 2, "immediate={immediate}: {requests:?}");
            assert!(
                requests
                    .iter()
                    .all(|request| request.command == "WRKUSRJOB")
            );
            assert!(!pending);
            assert!(detail.unwrap().contains("changed or disappeared"));
        }
    }

    #[test]
    fn end_confirmation_rejects_newly_ineligible_state_and_cancels_later_options() {
        use super::super::job_test_support::{job, rows, server_until_disconnect, status};
        use l400::scheduler::JobState;
        for immediate in [false, true] {
            for state in [
                JobState::Starting,
                JobState::Ending,
                JobState::Ended,
                JobState::Completed,
                JobState::Failed,
                JobState::Cancelled,
                JobState::Interrupted,
            ] {
                let original = job(77, JobState::Queued, None);
                let changed = job(77, state, Some(1234));
                let next = job(78, JobState::Queued, None);
                let mut queries = 0;
                let (_root, session, worker) = server_until_disconnect(move |request| {
                    if request.command == "WRKUSRJOB" {
                        queries += 1;
                        rows(&[
                            if queries == 1 {
                                original.clone()
                            } else {
                                changed.clone()
                            },
                            next.clone(),
                        ])
                    } else {
                        status("CPF0000", "fixture control acknowledged")
                    }
                });
                let mut screen = WorkManagement::with_session(session);
                if immediate {
                    screen.handle_key(KeyEvent::from(KeyCode::F(10)));
                } else {
                    option(&mut screen, 0, '4');
                    option(&mut screen, 1, '3');
                    screen.handle_key(KeyEvent::from(KeyCode::Enter));
                }
                screen.handle_key(KeyEvent::from(KeyCode::Enter));
                let detail = screen.detail.clone();
                let stopped = screen.pending_action.is_none() && screen.queued.is_empty();
                drop(screen);
                let requests = worker.join().unwrap();
                assert_eq!(requests.len(), 2, "{state:?}: {requests:?}");
                assert!(
                    requests
                        .iter()
                        .all(|request| request.command == "WRKUSRJOB")
                );
                assert!(stopped);
                assert!(detail.unwrap().contains("cannot be ended"));
            }
        }
    }

    #[test]
    fn end_confirmation_accepts_eligible_state_change_and_sends_once_by_number() {
        use super::super::job_test_support::{job, rows, server_until_disconnect, status};
        use l400::scheduler::JobState;
        for (immediate, expected_option) in [(false, "*CNTRLD"), (true, "*IMMED")] {
            let original = job(77, JobState::Queued, None);
            let running = job(77, JobState::RunningHeld, Some(1234));
            let mut queries = 0;
            let (_root, session, worker) = server_until_disconnect(move |request| {
                if request.command == "WRKUSRJOB" {
                    queries += 1;
                    rows(std::slice::from_ref(if queries == 1 {
                        &original
                    } else {
                        &running
                    }))
                } else {
                    status("CPF0000", "End requested")
                }
            });
            let mut screen = WorkManagement::with_session(session);
            if immediate {
                screen.handle_key(KeyEvent::from(KeyCode::F(10)));
            } else {
                option(&mut screen, 0, '4');
                screen.handle_key(KeyEvent::from(KeyCode::Enter));
            }
            screen.handle_key(KeyEvent::from(KeyCode::Enter));
            let observed = screen.jobs[0].durable.as_ref().unwrap().state;
            drop(screen);
            let requests = worker.join().unwrap();
            assert_eq!(requests.len(), 4, "immediate={immediate}: {requests:?}");
            assert_eq!(requests[0].command, "WRKUSRJOB");
            assert_eq!(requests[1].command, "WRKUSRJOB");
            assert_eq!(requests[2].command, "ENDJOB");
            assert_eq!(
                requests[2].arguments,
                [
                    "JOB(000077/USER/TEST)",
                    &format!("OPTION({expected_option})")
                ]
            );
            assert_eq!(requests[3].command, "WRKUSRJOB");
            assert_eq!(observed, JobState::RunningHeld);
        }
    }

    #[test]
    fn authenticated_subsystem_filter_cycles_actual_names_and_all() {
        use super::super::job_test_support::{job, rows, server};
        use l400::scheduler::JobState;
        let first = job(77, JobState::Queued, None);
        let mut second = job(78, JobState::Queued, None);
        second.subsystem = "NIGHTSBS".into();
        let (_root, session, worker) = server(vec![rows(&[first, second])]);
        let mut screen = WorkManagement::with_session(session);
        screen.cycle_subsystem_filter();
        assert_eq!(screen.subsystem_filter.as_deref(), Some("NIGHTSBS"));
        assert_eq!(screen.selected_job().unwrap().reference(), 78);
        screen.cycle_subsystem_filter();
        assert_eq!(screen.subsystem_filter.as_deref(), Some("QBATCHSBS"));
        assert_eq!(screen.selected_job().unwrap().reference(), 77);
        screen.cycle_subsystem_filter();
        assert!(screen.subsystem_filter.is_none());
        assert_eq!(screen.filtered_indices.len(), 2);
        assert_eq!(worker.join().unwrap().len(), 1);
    }
    #[test]
    fn runtime_denial_is_visible_and_never_an_empty_success_or_local_fallback() {
        use super::super::job_test_support::{server, status};
        let (_root, session, worker) = server(vec![status("CPF0001", "authority denied")]);
        let screen = WorkManagement::with_session(session);
        assert!(screen.jobs.is_empty());
        assert!(
            screen
                .detail
                .as_deref()
                .unwrap()
                .contains("CPF0001 authority denied")
        );
        assert_eq!(worker.join().unwrap()[0].command, "WRKUSRJOB");
    }
    #[test]
    fn active_and_user_job_routes_preserve_query_and_completed_jobs_leave_active_panel() {
        use crate::screens::job_test_support::{job, rows, server};
        use l400::scheduler::JobState;
        let (_root, session, worker) = server(vec![
            rows(&[job(7, JobState::Running, Some(1234))]),
            rows(&[]),
        ]);
        let mut screen = WorkManagement::with_command(Some("WRKACTJOB"), session);
        assert_eq!(screen.jobs.len(), 1);
        screen.refresh();
        assert!(screen.jobs.is_empty());
        for r in worker.join().unwrap() {
            assert_eq!(r.command, "WRKACTJOB");
            assert!(r.arguments.is_empty());
        }
        let (_root, session, worker) =
            server(vec![rows(&[job(7, JobState::Completed, Some(1234))])]);
        let screen = WorkManagement::with_command(Some("WRKUSRJOB USER(*CURRENT)"), session);
        assert_eq!(screen.jobs.len(), 1);
        let r = worker.join().unwrap();
        assert_eq!(r[0].command, "WRKUSRJOB");
        assert_eq!(r[0].arguments, ["USER(*CURRENT)"]);
    }
    #[test]
    fn active_view_rejects_terminal_response_and_invalid_parameters_without_fallback() {
        use crate::screens::job_test_support::{job, rows, server};
        use l400::scheduler::JobState;
        let (_root, session, worker) =
            server(vec![rows(&[job(7, JobState::Completed, Some(1234))])]);
        let screen = WorkManagement::with_command(Some("WRKACTJOB"), session);
        assert!(screen.jobs.is_empty());
        assert!(screen.detail.as_ref().unwrap().contains("Non-active"));
        assert_eq!(worker.join().unwrap().len(), 1);
        for raw in [
            "WRKACTJOB USER(*ALL)",
            "WRKUSRJOB USER(*UNKNOWN)",
            "WRKUSRJOB USER(*ALL) USER(*CURRENT)",
            "WRKJOB JOB(1)",
        ] {
            let session = crate::SessionContext::new(0);
            let screen = WorkManagement::with_command(Some(raw), session);
            assert!(screen.query_error.is_some());
            assert!(screen.jobs.is_empty());
        }
    }

    #[test]
    fn active_filter_survives_prompt_and_refresh_and_rejects_out_of_scope_results() {
        use crate::screens::job_test_support::{job, rows, server};
        use l400::scheduler::JobState;
        let jobs = job(7, JobState::Running, Some(1234));
        let (_root, session, worker) = server(vec![
            rows(&[jobs]),
            rows(&[job(8, JobState::Running, Some(1))]),
        ]);
        let command = "WRKACTJOB SBS(QSYS/QBATCHSBS) USER(USER) JOB(000007/USER/TEST) SEQ(*CPU) OBJID('idABC')";
        let mut screen = WorkManagement::with_command(Some(command), session);
        assert_eq!(screen.jobs.len(), 1);
        let result = screen.handle_key(KeyCode::F(4).into());
        assert_eq!(result.next, Some(crate::screens::ScreenId::CommandPrompt));
        assert_eq!(result.data.as_deref(), Some(command));
        screen.refresh();
        assert!(screen.jobs.is_empty());
        assert!(screen.detail.unwrap().contains("outside"));
        let r = worker.join().unwrap();
        assert_eq!(r[0].arguments, r[1].arguments);
        assert_eq!(
            l400::cl::parse_fields(&r[0].arguments.join(" ")).unwrap()["OBJID"],
            "idABC"
        );
    }
    #[test]
    fn named_user_route_and_refresh_preserve_shared_canonical_selector() {
        use crate::screens::job_test_support::{job, rows, server};
        use l400::scheduler::JobState;
        let (_root, session, worker) = server(vec![
            rows(&[job(7, JobState::Completed, Some(1234))]),
            rows(&[]),
        ]);
        let mut screen = WorkManagement::with_command(Some("WRKUSRJOB USER(agent)"), session);
        assert!(screen.query_error.is_none());
        assert_eq!(screen.jobs.len(), 1);
        screen.refresh();
        assert!(screen.jobs.is_empty());
        for request in worker.join().unwrap() {
            assert_eq!(request.command, "WRKUSRJOB");
            assert_eq!(request.arguments, ["USER(AGENT)"]);
        }
    }
}
