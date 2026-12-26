use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    widgets::{Block, Borders, Paragraph},
};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::cl_parser::checked_command;
use crate::screens::{Screen, ScreenId, ScreenResult, classic};
use crate::session::SessionContext;
use crate::style::*;
use crate::widgets::help_bar::{CpfMessage, HelpAction, HelpBar};
use crate::widgets::subfile_table::SubfileTable;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdminViewKind {
    ObjectDetail,
    UserProfiles,
    PolicyAudit,
    SpoolOutq,
}

pub struct AdminCommandView {
    kind: AdminViewKind,
    title: String,
    commands: Vec<String>,
    lines: Vec<String>,
    scroll: usize,
    status: String,
    session: SessionContext,
    object_spec: Option<String>,
    line_filter: Option<String>,
    pending_action: Option<PendingAction>,
    spool_files: Vec<SpoolInfo>,
    spool_options: VecDeque<(SpoolInfo, String)>,
    spool_table: SubfileTable,
    spool_status_filter: Option<String>,
    spool_job_filter: Option<String>,
    spool_user_filter: Option<String>,
    spool_date_filter: Option<String>,
    spool_viewer: bool,
    spool_viewer_path: Option<PathBuf>,
    visible_rows: usize,
    horizontal_scroll: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum PendingAction {
    DeleteObject(String),
    DeleteSpool(PathBuf),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SpoolInfo {
    file_name: String,
    path: PathBuf,
    size: u64,
    status: String,
    job: String,
    user: String,
    date: String,
}

impl AdminCommandView {
    pub fn object_detail(data: Option<&str>, session: SessionContext) -> Self {
        let object_spec = data
            .and_then(extract_object_spec)
            .unwrap_or_else(|| "QGPL/*ALL".to_string());
        let mut view = Self::new(
            AdminViewKind::ObjectDetail,
            format!("Display Object Detail  {}", object_spec),
            vec![
                format!("DSPOBJD OBJ({object_spec})"),
                format!("DSPOBJAUT OBJ({object_spec})"),
            ],
            session,
        );
        view.object_spec = Some(object_spec);
        view
    }

    pub fn user_profiles(session: SessionContext) -> Self {
        Self::new(
            AdminViewKind::UserProfiles,
            "Work with User Profiles".to_string(),
            vec!["WRKUSRPRF".to_string()],
            session,
        )
    }

    pub fn policy_audit(data: Option<&str>, session: SessionContext) -> Self {
        let commands = match data.map(|value| value.trim().to_uppercase()) {
            Some(command) if command.starts_with("DSPAUD") => vec![command],
            Some(command) if command.starts_with("DSPPOLICY") => vec![command],
            _ => vec!["DSPPOLICY".to_string(), "DSPAUD".to_string()],
        };
        Self::new(
            AdminViewKind::PolicyAudit,
            "Policy and Audit".to_string(),
            commands,
            session,
        )
    }

    pub fn spool_outq(data: Option<&str>, session: SessionContext) -> Self {
        let commands = match data.map(|value| value.trim().to_uppercase()) {
            Some(command) if command.starts_with("WRKOUTQ") => vec![command],
            Some(command) if command.starts_with("WRKSPLF") => vec![command],
            _ => vec!["WRKSPLF".to_string(), "WRKOUTQ".to_string()],
        };
        Self::new(
            AdminViewKind::SpoolOutq,
            "Work with Spool and Output Queues".to_string(),
            commands,
            session,
        )
    }

    fn new(
        kind: AdminViewKind,
        title: String,
        commands: Vec<String>,
        session: SessionContext,
    ) -> Self {
        let mut view = Self {
            kind,
            title,
            commands,
            lines: Vec::new(),
            scroll: 0,
            status: String::new(),
            session,
            object_spec: None,
            line_filter: None,
            pending_action: None,
            spool_files: Vec::new(),
            spool_options: VecDeque::new(),
            spool_table: SubfileTable::new(
                vec!["Opt", "File", "Job", "User", "Status", "Size", "Date"],
                vec![3, 24, 12, 12, 10, 10, 14],
            )
            .with_title("Spooled files"),
            spool_status_filter: None,
            spool_job_filter: None,
            spool_user_filter: None,
            spool_date_filter: None,
            spool_viewer: false,
            spool_viewer_path: None,
            visible_rows: 10,
            horizontal_scroll: 0,
        };
        view.refresh();
        view
    }

    fn refresh(&mut self) {
        if self.kind == AdminViewKind::SpoolOutq {
            self.refresh_spool();
            return;
        }
        self.lines.clear();
        let state = self.session.snapshot();
        for command in &self.commands {
            self.lines.push(format!("==> {}", command));
            let tokens = match checked_command(command) {
                Ok(tokens) => tokens,
                Err(error) => {
                    self.lines.push(error.to_string());
                    continue;
                }
            };
            if self.session.uses_runtime() {
                match self.session.execute_runtime(&tokens[0], &tokens[1..]) {
                    Ok(response) => self.lines.extend(
                        format!("{} {}", response.code, response.message)
                            .lines()
                            .map(str::to_string),
                    ),
                    Err(error) => self.lines.push(error),
                }
                self.lines.push(String::new());
                continue;
            }
            match Command::new("l400cmd")
                .args(tokens)
                .env("L400_USER", &state.user_profile)
                .env("L400_CURLIB", &state.current_library)
                .env("L400_LIBLIST", state.library_list.join(":"))
                .output()
            {
                Ok(output) => {
                    self.lines.extend(
                        String::from_utf8_lossy(&output.stdout)
                            .lines()
                            .chain(String::from_utf8_lossy(&output.stderr).lines())
                            .map(str::to_string),
                    );
                    self.lines.push(format!(
                        "Command status: {}",
                        output.status.code().unwrap_or_default()
                    ));
                }
                Err(error) => self
                    .lines
                    .push(format!("No se pudo ejecutar '{}': {}", command, error)),
            }
            self.lines.push(String::new());
        }
        if let Some(filter) = &self.line_filter {
            let filter = filter.to_uppercase();
            self.lines.retain(|line| {
                line.trim().is_empty()
                    || line.starts_with("==>")
                    || line.to_uppercase().contains(&filter)
            });
            self.lines
                .insert(0, format!("Filtro activo: contiene '{}'", filter));
        }
        if self.lines.is_empty() {
            self.lines.push("Sin datos para mostrar.".to_string());
        }
        self.scroll = 0;
        self.status = match self.kind {
            AdminViewKind::ObjectDetail => {
                "Options: 2=Change text 3=Copy 4=Delete 8=Authorities F5=Refresh.".to_string()
            }
            AdminViewKind::UserProfiles => {
                "Options: 2=Create QPGMR2 4=Disable QPGMR2 5=Display QPGMR.".to_string()
            }
            AdminViewKind::PolicyAudit => "F4=Prompt query  F5=Refresh  PgUp/PgDn=Roll".to_string(),
            AdminViewKind::SpoolOutq => {
                "Options: 5=Display first spool 0=List F5=Refresh.".to_string()
            }
        };
    }

    fn refresh_spool(&mut self) {
        let selected = self.selected_spool().map(|spool| spool.path.clone());
        self.spool_files = list_spool_files()
            .into_iter()
            .filter(|spool| {
                self.spool_status_filter
                    .as_deref()
                    .map(|status| spool.status.eq_ignore_ascii_case(status))
                    .unwrap_or(true)
                    && self
                        .spool_job_filter
                        .as_deref()
                        .map(|job| spool.job.eq_ignore_ascii_case(job))
                        .unwrap_or(true)
                    && self
                        .spool_user_filter
                        .as_deref()
                        .map(|user| spool.user.eq_ignore_ascii_case(user))
                        .unwrap_or(true)
                    && self
                        .spool_date_filter
                        .as_deref()
                        .map(|date| spool.date.contains(date))
                        .unwrap_or(true)
            })
            .collect();
        self.sync_spool_table();
        if let Some(index) =
            selected.and_then(|path| self.spool_files.iter().position(|spool| spool.path == path))
        {
            self.spool_table.select(index);
        }
        self.lines.clear();
        self.lines.push("==> WRKSPLF".to_string());
        self.lines.push(format!(
            "{} spool file(s), filters STATUS({}) JOB({}) USER({}) DATE({})",
            self.spool_files.len(),
            self.spool_status_filter.as_deref().unwrap_or("*ALL"),
            self.spool_job_filter.as_deref().unwrap_or("*ALL"),
            self.spool_user_filter.as_deref().unwrap_or("*ALL"),
            self.spool_date_filter.as_deref().unwrap_or("*ALL")
        ));
        self.status = format!("{} spooled file(s).", self.spool_files.len());
        self.scroll = 0;
        self.horizontal_scroll = 0;
        self.spool_viewer = false;
        self.spool_viewer_path = None;
    }

    fn sync_spool_table(&mut self) {
        let rows = self
            .spool_files
            .iter()
            .map(|spool| {
                vec![
                    " ".to_string(),
                    spool.file_name.clone(),
                    spool.job.clone(),
                    spool.user.clone(),
                    spool.status.clone(),
                    spool.size.to_string(),
                    spool.date.clone(),
                ]
            })
            .collect::<Vec<_>>();
        self.spool_table.set_rows(rows);
    }

    fn selected_spool(&self) -> Option<&SpoolInfo> {
        self.spool_table
            .selected()
            .and_then(|index| self.spool_files.get(index))
    }

    fn display_spool_file(&mut self, path: &Path) -> bool {
        self.spool_viewer_path = Some(path.to_path_buf());
        self.scroll = 0;
        self.horizontal_scroll = 0;
        match std::fs::read_to_string(path) {
            Ok(content) => {
                self.lines = content.lines().map(str::to_string).collect();
                self.status = format!(
                    "Viewing {}. Arrows/PgUp/PgDn scroll, F10=left F11=right.",
                    path.file_name().unwrap_or_default().to_string_lossy()
                );
                self.spool_viewer = true;
                true
            }
            Err(error) => {
                self.lines = vec![format!("No se pudo leer {}: {}", path.display(), error)];
                self.status = "Error leyendo spool.".to_string();
                self.spool_viewer = true;
                false
            }
        }
    }

    fn cycle_spool_status_filter(&mut self) {
        self.spool_status_filter = match self.spool_status_filter.as_deref() {
            None => Some("READY".to_string()),
            Some("READY") => Some("HELD".to_string()),
            Some("HELD") => Some("SAVED".to_string()),
            _ => None,
        };
        self.refresh_spool();
    }

    fn cycle_spool_job_filter(&mut self) {
        self.spool_job_filter = match self.spool_job_filter.take() {
            None => self
                .selected_spool()
                .map(|spool| spool.job.clone())
                .filter(|job| job != "-"),
            Some(_) => None,
        };
        self.refresh_spool();
    }

    fn cycle_spool_user_filter(&mut self) {
        self.spool_user_filter = match self.spool_user_filter.take() {
            None => self
                .selected_spool()
                .map(|spool| spool.user.clone())
                .filter(|user| user != "-"),
            Some(_) => None,
        };
        self.refresh_spool();
    }

    fn cycle_spool_date_filter(&mut self) {
        self.spool_date_filter = match self.spool_date_filter.take() {
            None => self
                .selected_spool()
                .map(|spool| spool.date.clone())
                .filter(|date| date != "-"),
            Some(_) => None,
        };
        self.refresh_spool();
    }

    fn run_l400_command(&mut self, command: &str) -> bool {
        let state = self.session.snapshot();
        self.lines.clear();
        self.lines.push(format!("==> {}", command));
        let tokens = match checked_command(command) {
            Ok(tokens) => tokens,
            Err(error) => {
                self.status = error.to_string();
                self.lines.push(error.to_string());
                return false;
            }
        };
        let success = match Command::new("l400cmd")
            .args(tokens)
            .env("L400_USER", &state.user_profile)
            .env("L400_CURLIB", &state.current_library)
            .env("L400_LIBLIST", state.library_list.join(":"))
            .output()
        {
            Ok(output) => {
                self.lines.extend(
                    String::from_utf8_lossy(&output.stdout)
                        .lines()
                        .chain(String::from_utf8_lossy(&output.stderr).lines())
                        .map(str::to_string),
                );
                self.status = format!(
                    "{} status={}",
                    command,
                    output.status.code().unwrap_or_default()
                );
                output.status.success()
            }
            Err(error) => {
                self.lines
                    .push(format!("No se pudo ejecutar '{}': {}", command, error));
                self.status = format!("Error: runtime unavailable: {error}");
                false
            }
        };
        self.scroll = 0;
        success
    }

    fn submit_spool_options(&mut self) {
        let options = self.spool_table.take_options();
        if let Some((index, value)) = options
            .iter()
            .find(|(_, value)| !matches!(value.as_str(), "4" | "5" | "6" | "7" | "8" | "9"))
        {
            self.spool_table.select(*index);
            self.status = format!("Error: option {value} is not supported.");
            return;
        }
        self.spool_options
            .extend(options.into_iter().filter_map(|(index, value)| {
                self.spool_files
                    .get(index)
                    .cloned()
                    .map(|file| (file, value))
            }));
        self.process_spool_options();
    }

    fn process_spool_options(&mut self) {
        while let Some((spool, option)) = self.spool_options.pop_front() {
            let path = &spool.path;
            if let Some(index) = self.spool_files.iter().position(|file| file.path == *path) {
                self.spool_table.select(index);
            }
            match option.as_str() {
                "4" => {
                    self.pending_action = Some(PendingAction::DeleteSpool(path.clone()));
                    self.status = format!("Remove {}? Enter=Confirm F12=Cancel", spool.file_name);
                    return;
                }
                "5" => {
                    if !self.display_spool_file(path) {
                        self.spool_options.clear();
                    }
                    return;
                }
                "6" | "7" | "8" => {
                    let status = match option.as_str() {
                        "6" => "HELD",
                        "7" => "READY",
                        _ => "SAVED",
                    };
                    let success = self.run_l400_command(&format!(
                        "CHGSPLFA FILE({}) STATUS(*{status})",
                        l400::cl::quote_value(&path.to_string_lossy())
                    ));
                    let message = self.status.clone();
                    self.refresh_spool();
                    self.status = message;
                    if !success {
                        self.spool_options.clear();
                        return;
                    }
                }
                "9" => {
                    self.status =
                        "Error: no spool writer is configured; printing is unavailable.".into();
                    self.spool_options.clear();
                    return;
                }
                _ => unreachable!("validated spool option"),
            }
        }
    }
}

impl Screen for AdminCommandView {
    fn contextual_help(&self) -> Vec<String> {
        if self.kind == AdminViewKind::PolicyAudit
            && self
                .commands
                .first()
                .is_some_and(|c| c.starts_with("DSPPOLICY"))
        {
            return vec![
                "DSPPOLICY - Configured runtime policy".into(),
                "SCOPE(*RUNTIME) shows configured service and CALL child limits.".into(),
                "Application reservations do not certify aggregate kernel resource enforcement."
                    .into(),
                "Loader status is used only when bound and trusted by this runtime.".into(),
                "F4 prompts the current query; F5 refreshes the same authenticated session.".into(),
            ];
        }

        if self.kind == AdminViewKind::PolicyAudit
            && self
                .commands
                .first()
                .is_some_and(|c| c.starts_with("DSPAUD"))
        {
            return vec![
                "DSPAUD - Completed catalog changes".into(),
                "SCOPE(*CATALOG) displays completed namespace changes for your authenticated UID."
                    .into(),
                "USER(*ALL) requires QSYS *ALL. CMD filters an exact command label.".into(),
                "F4 prompts LIMIT and exclusive BEFORE cursor; F5 repeats the current query."
                    .into(),
            ];
        }
        if self.kind != AdminViewKind::SpoolOutq {
            return vec![
                self.title.clone(),
                "Use the options and function keys shown on this display.".into(),
            ];
        }
        if self.pending_action.is_some() {
            return vec![
                "Confirm spooled file deletion".into(),
                "Enter deletes the displayed file and continues the submitted options.".into(),
                "F12 or Esc cancels this deletion and all remaining options.".into(),
            ];
        }
        if self.spool_viewer {
            return vec![
                "DSPSPLF - Display Spooled File".into(),
                "Arrows scroll; Page Up/Down moves by one displayed page.".into(),
                "F10/F11 scrolls horizontally; F5 reloads the displayed file.".into(),
                "F3 or F12 returns and continues the submitted options.".into(),
            ];
        }
        [
            "WRKSPLF - Work with Spooled Files",
            "Enter options on several rows, then press Enter to submit them.",
            "4=Delete  5=Display  6=Hold  7=Release  8=Save",
            "Each deletion requires confirmation; F12 cancels the remaining batch.",
            "In the viewer, Page Up/Down scrolls; F10/F11 scrolls horizontally.",
            "F12 returns from the viewer and continues the submitted options.",
            "F6/F7/F8/F9 filters by status/job/user/date; F5 refreshes.",
            "Printing requires a writer; this installation does not provide one.",
        ]
        .into_iter()
        .map(str::to_string)
        .collect()
    }

    fn render(&mut self, frame: &mut Frame) {
        if self.kind == AdminViewKind::SpoolOutq {
            let area = crate::screens::screen_area(frame);
            classic::title(
                frame,
                area,
                if self.spool_viewer {
                    "DSPSPLF"
                } else {
                    "WRKSPLF"
                },
                if self.spool_viewer {
                    "Display Spooled File"
                } else {
                    "Work with Spooled Files"
                },
            );
            classic::line(
                frame,
                area,
                3,
                2,
                if let Some(path) = &self.spool_viewer_path {
                    format!(
                        "File: {}",
                        path.file_name().unwrap_or_default().to_string_lossy()
                    )
                } else {
                    format!(
                        "Status: {}   Job: {}   User: {}",
                        self.spool_status_filter.as_deref().unwrap_or("*ALL"),
                        self.spool_job_filter.as_deref().unwrap_or("*ALL"),
                        self.spool_user_filter.as_deref().unwrap_or("*ALL")
                    )
                },
                STYLE_NORMAL,
            );
            classic::line(
                frame,
                area,
                4,
                2,
                if self.spool_viewer {
                    "Use Page Up/Down to view the report."
                } else {
                    "Type options, press Enter."
                },
                STYLE_NORMAL,
            );
            classic::line(
                frame,
                area,
                5,
                2,
                if self.spool_viewer {
                    "F12=Return to the list"
                } else {
                    "4=Delete  5=Display  6=Hold  7=Release  8=Save"
                },
                STYLE_NORMAL,
            );
            let body = Rect::new(
                area.x + 1,
                area.y + 7,
                area.width.saturating_sub(2),
                area.height.saturating_sub(12),
            );
            self.visible_rows = usize::from(body.height).max(1);
            if self.spool_viewer {
                let text = self
                    .lines
                    .iter()
                    .skip(self.scroll)
                    .take(body.height as usize)
                    .map(|line| {
                        line.chars()
                            .skip(self.horizontal_scroll)
                            .take(body.width as usize)
                            .collect::<String>()
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                frame.render_widget(Paragraph::new(text).style(STYLE_NORMAL), body);
            } else {
                self.spool_table.set_widths(if area.width < 132 {
                    vec![3, 16, 9, 10, 6, 6, 14]
                } else {
                    vec![3, 24, 12, 12, 10, 10, 14]
                });
                self.spool_table.render(frame, body);
            }
            self.render_status(
                frame,
                Rect::new(
                    area.x + 2,
                    area.bottom().saturating_sub(4),
                    area.width.saturating_sub(4),
                    2,
                ),
            );
            self.render_help(
                frame,
                Rect::new(
                    area.x + 2,
                    area.bottom().saturating_sub(2),
                    area.width.saturating_sub(4),
                    2,
                ),
            );
            return;
        }
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3),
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
        if let Some(action) = self.pending_action.clone() {
            match key.code {
                KeyCode::Enter => {
                    match action {
                        PendingAction::DeleteObject(spec) => {
                            self.run_l400_command(&format!("DLTOBJ OBJ({spec}) CONFIRM(*YES)"));
                            self.pending_action = None;
                        }
                        PendingAction::DeleteSpool(path) => {
                            let success = self.run_l400_command(&format!(
                                "DLTSPLF FILE({}) CONFIRM(*YES)",
                                l400::cl::quote_value(&path.to_string_lossy())
                            ));
                            self.pending_action = None;
                            let message = self.status.clone();
                            self.refresh_spool();
                            self.status = message;
                            if success {
                                self.process_spool_options();
                            } else {
                                self.spool_options.clear();
                            }
                        }
                    }
                    return ScreenResult::none();
                }
                KeyCode::F(12) | KeyCode::Esc => {
                    self.pending_action = None;
                    self.spool_options.clear();
                    self.status = "Action cancelled.".to_string();
                    return ScreenResult::none();
                }
                _ => return ScreenResult::none(),
            }
        }

        if self.kind == AdminViewKind::SpoolOutq {
            if self.spool_viewer
                && matches!(key.code, KeyCode::F(3) | KeyCode::F(12) | KeyCode::Esc)
            {
                self.refresh_spool();
                self.process_spool_options();
                return ScreenResult::none();
            }
            if self.spool_viewer {
                match key.code {
                    KeyCode::F(5) => {
                        if let Some(path) = self.spool_viewer_path.clone() {
                            self.display_spool_file(&path);
                        }
                    }
                    KeyCode::Up => self.scroll = self.scroll.saturating_sub(1),
                    KeyCode::Down => {
                        self.scroll = self
                            .scroll
                            .saturating_add(1)
                            .min(self.lines.len().saturating_sub(self.visible_rows))
                    }
                    KeyCode::PageUp => self.scroll = self.scroll.saturating_sub(self.visible_rows),
                    KeyCode::PageDown => {
                        self.scroll = self
                            .scroll
                            .saturating_add(self.visible_rows)
                            .min(self.lines.len().saturating_sub(self.visible_rows))
                    }
                    KeyCode::Left | KeyCode::F(10) => {
                        self.horizontal_scroll = self.horizontal_scroll.saturating_sub(8)
                    }
                    KeyCode::Right | KeyCode::F(11) => {
                        let width = self
                            .lines
                            .iter()
                            .map(|line| line.chars().count())
                            .max()
                            .unwrap_or(0);
                        self.horizontal_scroll = self
                            .horizontal_scroll
                            .saturating_add(8)
                            .min(width.saturating_sub(1));
                    }
                    _ => {}
                }
                return ScreenResult::none();
            }
            if !self.spool_viewer {
                if self.spool_table.edit_option(key) {
                    return ScreenResult::none();
                }
                match key.code {
                    KeyCode::Enter => {
                        self.submit_spool_options();
                        return ScreenResult::none();
                    }
                    KeyCode::PageUp => {
                        self.spool_table.page_up();
                        return ScreenResult::none();
                    }
                    KeyCode::PageDown => {
                        self.spool_table.page_down();
                        return ScreenResult::none();
                    }
                    KeyCode::Tab => {
                        self.spool_table.select_next();
                        return ScreenResult::none();
                    }
                    KeyCode::BackTab => {
                        self.spool_table.select_prev();
                        return ScreenResult::none();
                    }
                    _ => {}
                }
            } else if matches!(key.code, KeyCode::Char(_) | KeyCode::Enter) {
                return ScreenResult::none();
            }
        }

        match key.code {
            KeyCode::F(3) | KeyCode::F(12) => ScreenResult::goto(ScreenId::MainMenu),
            KeyCode::F(4) => ScreenResult::with_data(
                ScreenId::CommandPrompt,
                self.commands.first().cloned().unwrap_or_default(),
            ),
            KeyCode::F(5) => {
                self.refresh();
                ScreenResult::none()
            }
            KeyCode::F(6) if self.kind == AdminViewKind::SpoolOutq => {
                self.cycle_spool_status_filter();
                ScreenResult::none()
            }
            KeyCode::F(7) if self.kind == AdminViewKind::SpoolOutq => {
                self.cycle_spool_job_filter();
                ScreenResult::none()
            }
            KeyCode::F(8) if self.kind == AdminViewKind::SpoolOutq => {
                self.cycle_spool_user_filter();
                ScreenResult::none()
            }
            KeyCode::F(9) if self.kind == AdminViewKind::SpoolOutq => {
                self.cycle_spool_date_filter();
                ScreenResult::none()
            }
            KeyCode::F(10) if self.kind == AdminViewKind::SpoolOutq && self.spool_viewer => {
                self.horizontal_scroll = self.horizontal_scroll.saturating_sub(8);
                ScreenResult::none()
            }
            KeyCode::F(11) if self.kind == AdminViewKind::SpoolOutq && self.spool_viewer => {
                self.horizontal_scroll = self.horizontal_scroll.saturating_add(8);
                ScreenResult::none()
            }
            KeyCode::Up => {
                if self.kind == AdminViewKind::SpoolOutq && !self.spool_viewer {
                    self.spool_table.select_prev();
                } else {
                    self.scroll = self.scroll.saturating_sub(1);
                }
                ScreenResult::none()
            }
            KeyCode::Down => {
                if self.kind == AdminViewKind::SpoolOutq && !self.spool_viewer {
                    self.spool_table.select_next();
                } else {
                    self.scroll = self
                        .scroll
                        .saturating_add(1)
                        .min(self.lines.len().saturating_sub(1));
                }
                ScreenResult::none()
            }
            KeyCode::PageUp => {
                self.scroll = self.scroll.saturating_sub(10);
                ScreenResult::none()
            }
            KeyCode::PageDown => {
                self.scroll = self
                    .scroll
                    .saturating_add(10)
                    .min(self.lines.len().saturating_sub(1));
                ScreenResult::none()
            }
            KeyCode::Char('0') => {
                self.line_filter = None;
                if self.kind == AdminViewKind::SpoolOutq {
                    self.spool_status_filter = None;
                    self.spool_job_filter = None;
                    self.spool_user_filter = None;
                    self.spool_date_filter = None;
                    self.spool_viewer = false;
                }
                self.refresh();
                ScreenResult::none()
            }
            KeyCode::Char('1')
                if self.kind == AdminViewKind::PolicyAudit
                    && !self
                        .commands
                        .first()
                        .is_some_and(|c| c.starts_with("DSPAUD")) =>
            {
                self.line_filter = Some("AUTH_DENIED".to_string());
                self.refresh();
                ScreenResult::none()
            }
            KeyCode::Char('2')
                if self.kind == AdminViewKind::PolicyAudit
                    && !self
                        .commands
                        .first()
                        .is_some_and(|c| c.starts_with("DSPAUD")) =>
            {
                self.line_filter = Some("USRPRF_CHANGE".to_string());
                self.refresh();
                ScreenResult::none()
            }
            KeyCode::Char('2') if self.kind == AdminViewKind::ObjectDetail => {
                if let Some(spec) = self.object_spec.clone() {
                    self.run_l400_command(&format!("CHGOBJD OBJ({spec}) TEXT('Changed from TUI')"));
                }
                ScreenResult::none()
            }
            KeyCode::Char('3') if self.kind == AdminViewKind::ObjectDetail => {
                if let Some(spec) = self.object_spec.clone() {
                    let to_spec = format!("{spec}_COPY");
                    self.run_l400_command(&format!("CPYOBJ OBJ({spec}) TOOBJ({to_spec})"));
                }
                ScreenResult::none()
            }
            KeyCode::Char('4') if self.kind == AdminViewKind::ObjectDetail => {
                if let Some(spec) = self.object_spec.clone() {
                    self.pending_action = Some(PendingAction::DeleteObject(spec.clone()));
                    self.status = format!("Confirmar DLTOBJ {spec}: Enter=Confirm F12=Cancel.");
                }
                ScreenResult::none()
            }
            KeyCode::Char('8') if self.kind == AdminViewKind::ObjectDetail => {
                if let Some(spec) = self.object_spec.clone() {
                    self.run_l400_command(&format!("DSPOBJAUT OBJ({spec})"));
                }
                ScreenResult::none()
            }
            KeyCode::Char('2') if self.kind == AdminViewKind::UserProfiles => {
                self.run_l400_command("WRKUSRPRF USRPRF(QPGMR2) ACTION(*CREATE)");
                ScreenResult::none()
            }
            KeyCode::Char('4') if self.kind == AdminViewKind::UserProfiles => {
                self.run_l400_command("WRKUSRPRF USRPRF(QPGMR2) ACTION(*DISABLE)");
                ScreenResult::none()
            }
            KeyCode::Char('5') if self.kind == AdminViewKind::UserProfiles => {
                self.run_l400_command("WRKUSRPRF USRPRF(QPGMR)");
                ScreenResult::none()
            }
            _ => ScreenResult::none(),
        }
    }
}

impl AdminCommandView {
    fn render_header(&self, frame: &mut Frame, area: Rect) {
        let block = Block::default()
            .title(format!(" {} ", self.title))
            .style(STYLE_HEADER)
            .borders(Borders::ALL)
            .border_style(STYLE_BORDER);
        let inner = block.inner(area);
        frame.render_widget(block, area);
        frame.render_widget(
            Paragraph::new(self.commands.join("  |  ")).style(STYLE_NORMAL),
            inner,
        );
    }

    fn render_body(&mut self, frame: &mut Frame, area: Rect) {
        if self.kind == AdminViewKind::SpoolOutq && !self.spool_viewer {
            self.spool_table.render(frame, area);
            return;
        }
        let height = area.height.saturating_sub(2) as usize;
        let text = self
            .lines
            .iter()
            .skip(self.scroll)
            .take(height)
            .map(|line| {
                line.chars()
                    .skip(self.horizontal_scroll)
                    .take(area.width.saturating_sub(2) as usize)
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n");
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(STYLE_BORDER);
        let inner = block.inner(area);
        frame.render_widget(block, area);
        frame.render_widget(Paragraph::new(text).style(STYLE_NORMAL), inner);
    }

    fn render_status(&self, frame: &mut Frame, area: Rect) {
        let cpf = if self.status.to_ascii_lowercase().contains("error") {
            CpfMessage::error("CPF9898", self.status.clone())
        } else {
            CpfMessage::info("CPF0000", self.status.clone())
        };
        cpf.render(frame, area);
    }

    fn render_help(&self, frame: &mut Frame, area: Rect) {
        if self.kind == AdminViewKind::SpoolOutq
            && (self.pending_action.is_some() || self.spool_viewer)
        {
            let actions = if self.pending_action.is_some() {
                vec![
                    HelpAction::new("Enter", "Confirm"),
                    HelpAction::new("F12", "Cancel"),
                ]
            } else {
                vec![
                    HelpAction::new("F3", "Return"),
                    HelpAction::new("F5", "Reload"),
                    HelpAction::new("F10/F11", "Left/Right"),
                    HelpAction::new("PgUp/PgDn", "Roll"),
                    HelpAction::new("F12", "Return"),
                ]
            };
            HelpBar::new().actions(actions).render(frame, area);
            return;
        }
        let command = match self.kind {
            AdminViewKind::ObjectDetail => "DSPOBJD",
            AdminViewKind::UserProfiles => "WRKUSRPRF",
            AdminViewKind::PolicyAudit => self
                .commands
                .first()
                .and_then(|c| c.split_whitespace().next())
                .unwrap_or("DSPAUD"),
            AdminViewKind::SpoolOutq => "WRKSPLF",
        };
        let mut actions = vec![
            HelpAction::new("F3", "Exit"),
            HelpAction::new("F4", "Prompt"),
            HelpAction::new("F5", "Refresh"),
        ];
        if self.kind == AdminViewKind::SpoolOutq {
            actions.push(HelpAction::new("F6-F9", "Filters"));
            actions.push(HelpAction::new("Enter", "Submit options"));
        } else if self.kind != AdminViewKind::PolicyAudit {
            actions.push(HelpAction::new("2/3/4/5/8", "Options"));
        }
        actions.push(HelpAction::new("PgUp/PgDn", "Roll"));
        actions.push(HelpAction::new("F12", "Cancel"));

        HelpBar::new()
            .command(command)
            .actions(actions)
            .render(frame, area);
    }
}

// tokenize_cl_command is now in crate::cl_parser

fn extract_object_spec(data: &str) -> Option<String> {
    let value = data.trim();
    if value.contains('/') && !value.contains('(') {
        return Some(value.to_uppercase());
    }
    let upper = value.to_uppercase();
    let start = upper.find("OBJ(")?;
    let rest = &value[start + 4..];
    let end = rest.find(')')?;
    let spec = rest[..end].trim();
    (!spec.is_empty()).then(|| spec.to_uppercase())
}

fn list_spool_files() -> Vec<SpoolInfo> {
    let root = l400::resolve_l400_root();
    let candidates = [
        std::env::var("L400_SPOOL_DIR").ok().map(PathBuf::from),
        Some(root.join("QUSRSYS").join("QSPL")),
        Some(root.join("spool")),
    ];
    let mut files = candidates
        .into_iter()
        .flatten()
        .find(|dir| dir.is_dir())
        .into_iter()
        .flat_map(|dir| {
            std::fs::read_dir(dir)
                .into_iter()
                .flatten()
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| {
                    std::fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_file())
                })
                .collect::<Vec<_>>()
        })
        .map(|path| spool_info(path.as_path()))
        .collect::<Vec<_>>();
    files.sort_by(|left, right| left.file_name.cmp(&right.file_name));
    files
}

fn spool_info(path: &Path) -> SpoolInfo {
    let content = std::fs::read_to_string(path).unwrap_or_default();
    let metadata = path.metadata().ok();
    let attribute = |key| l400::storage::read_string_attr(path, key).ok().flatten();
    SpoolInfo {
        file_name: path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| path.display().to_string()),
        path: path.to_path_buf(),
        size: metadata
            .as_ref()
            .map(|metadata| metadata.len())
            .unwrap_or_default(),
        status: attribute(l400::L400_SPOOL_STATUS_ATTR)
            .or_else(|| latest_spool_field(&content, "status"))
            .unwrap_or_else(|| "READY".to_string())
            .trim_start_matches('*')
            .to_uppercase(),
        job: attribute(l400::L400_SPOOL_JOB_ATTR)
            .or_else(|| latest_spool_field(&content, "job"))
            .unwrap_or_else(|| "-".to_string()),
        user: attribute(l400::L400_SPOOL_OWNER_ATTR)
            .or_else(|| latest_spool_field(&content, "user"))
            .unwrap_or_else(|| "-".to_string()),
        date: attribute(l400::L400_SPOOL_CREATED_ATTR)
            .or_else(|| latest_spool_field(&content, "created"))
            .or_else(|| latest_spool_field(&content, "submitted_at"))
            .or_else(|| latest_spool_field(&content, "created_at"))
            .unwrap_or_else(|| {
                metadata
                    .and_then(|metadata| metadata.modified().ok())
                    .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|duration| duration.as_secs().to_string())
                    .unwrap_or_else(|| "-".to_string())
            }),
    }
}

fn latest_spool_field(content: &str, key: &str) -> Option<String> {
    let prefix = format!("{key}=");
    content
        .lines()
        .filter_map(|line| {
            line.split_whitespace()
                .find_map(|field| field.strip_prefix(&prefix))
        })
        .next_back()
        .map(|value| value.trim_start_matches('*').to_uppercase())
}

#[cfg(test)]
mod tests {
    use super::{latest_spool_field, list_spool_files};
    use std::io::Write;

    struct EnvGuard {
        key: &'static str,
        original: Option<std::ffi::OsString>,
    }

    impl EnvGuard {
        fn set(key: &'static str, value: &str) -> Self {
            let original = std::env::var_os(key);
            unsafe {
                std::env::set_var(key, value);
            }
            Self { key, original }
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            match &self.original {
                Some(value) => unsafe {
                    std::env::set_var(self.key, value);
                },
                None => unsafe {
                    std::env::remove_var(self.key);
                },
            }
        }
    }

    #[test]
    fn audit_prompt_keeps_filters_and_scope_help() {
        use crate::screens::{Screen, ScreenId};
        let mut view = super::AdminCommandView::policy_audit(
            Some("DSPAUD CMD(CHGOBJD) LIMIT(1) BEFORE(42:ABCDEF00000000000000000000000000)"),
            crate::session::SessionContext::new(1),
        );
        let prompt = view.handle_key(crossterm::event::KeyEvent::from(
            crossterm::event::KeyCode::F(4),
        ));
        assert_eq!(prompt.next, Some(ScreenId::CommandPrompt));
        assert!(prompt.data.unwrap().contains("BEFORE(42:ABCDEF"));
        assert!(
            view.contextual_help()
                .join(" ")
                .contains("authenticated UID")
        );
    }

    #[test]
    fn latest_spool_field_reads_last_status() {
        let content = "job=JOB1 user=QPGMR status=RUN\nstatus=*HELD changed_at=1\n";
        assert_eq!(
            latest_spool_field(content, "status").as_deref(),
            Some("HELD")
        );
        assert_eq!(latest_spool_field(content, "job").as_deref(), Some("JOB1"));
    }

    #[test]
    fn list_spool_files_uses_configured_spool_dir() {
        crate::test_support::isolated_environment_test(
            concat!(
                module_path!(),
                "::list_spool_files_uses_configured_spool_dir"
            ),
            || {
                let root = tempfile::tempdir().expect("tempdir");
                let _spool = EnvGuard::set("L400_SPOOL_DIR", root.path().to_str().expect("utf8"));
                let mut file =
                    std::fs::File::create(root.path().join("demo.splf")).expect("create splf");
                writeln!(file, "spool_version=1 job=JOB1 user=QPGMR status=READY")
                    .expect("write splf");

                let files = list_spool_files();
                assert_eq!(files.len(), 1);
                assert_eq!(files[0].file_name, "demo.splf");
                assert_eq!(files[0].job, "JOB1");
                assert_eq!(files[0].user, "QPGMR");
                assert_eq!(files[0].status, "READY");
            },
        );
    }

    #[test]
    fn spool_status_filter_cycles_like_work_screen_subset() {
        let mut view =
            super::AdminCommandView::spool_outq(None, crate::session::SessionContext::new(1));

        assert_eq!(view.spool_status_filter, None);
        view.cycle_spool_status_filter();
        assert_eq!(view.spool_status_filter.as_deref(), Some("READY"));
        view.cycle_spool_status_filter();
        assert_eq!(view.spool_status_filter.as_deref(), Some("HELD"));
        view.cycle_spool_status_filter();
        assert_eq!(view.spool_status_filter.as_deref(), Some("SAVED"));
        view.cycle_spool_status_filter();
        assert_eq!(view.spool_status_filter, None);
    }

    #[test]
    fn spool_job_user_date_filters_use_selected_spool() {
        let mut view =
            super::AdminCommandView::spool_outq(None, crate::session::SessionContext::new(2));
        view.spool_files = vec![super::SpoolInfo {
            file_name: "demo.splf".to_string(),
            path: std::path::PathBuf::from("demo.splf"),
            size: 1,
            status: "READY".to_string(),
            job: "JOB1".to_string(),
            user: "QPGMR".to_string(),
            date: "2026-05-01".to_string(),
        }];
        view.sync_spool_table();
        view.cycle_spool_job_filter();
        assert_eq!(view.spool_job_filter.as_deref(), Some("JOB1"));
        view.spool_files = vec![super::SpoolInfo {
            file_name: "demo.splf".to_string(),
            path: std::path::PathBuf::from("demo.splf"),
            size: 1,
            status: "READY".to_string(),
            job: "JOB1".to_string(),
            user: "QPGMR".to_string(),
            date: "2026-05-01".to_string(),
        }];
        view.sync_spool_table();
        view.cycle_spool_user_filter();
        assert_eq!(view.spool_user_filter.as_deref(), Some("QPGMR"));
        view.spool_files = vec![super::SpoolInfo {
            file_name: "demo.splf".to_string(),
            path: std::path::PathBuf::from("demo.splf"),
            size: 1,
            status: "READY".to_string(),
            job: "JOB1".to_string(),
            user: "QPGMR".to_string(),
            date: "2026-05-01".to_string(),
        }];
        view.sync_spool_table();
        view.cycle_spool_date_filter();
        assert_eq!(view.spool_date_filter.as_deref(), Some("2026-05-01"));
    }

    #[test]
    fn spool_attributes_override_content_and_configured_directory_is_not_duplicated() {
        crate::test_support::isolated_environment_test(
            concat!(
                module_path!(),
                "::spool_attributes_override_content_and_configured_directory_is_not_duplicated"
            ),
            || {
                let root = tempfile::tempdir().unwrap();
                let spool = root.path().join("QUSRSYS/QSPL");
                std::fs::create_dir_all(&spool).unwrap();
                let _root = EnvGuard::set("L400_ROOT", root.path().to_str().unwrap());
                let _spool = EnvGuard::set("L400_SPOOL_DIR", spool.to_str().unwrap());
                let path = spool.join("QPRINT_1");
                std::fs::write(&path, "status=READY job=OLD user=OLD\n").unwrap();
                for (key, value) in [
                    (l400::L400_SPOOL_STATUS_ATTR, "*HELD"),
                    (l400::L400_SPOOL_JOB_ATTR, "BATCH"),
                    (l400::L400_SPOOL_OWNER_ATTR, "QPGMR"),
                    (l400::L400_SPOOL_CREATED_ATTR, "12345"),
                ] {
                    l400::storage::write_string_attr(&path, key, value).unwrap();
                }
                let files = list_spool_files();
                assert_eq!(files.len(), 1);
                assert_eq!(
                    (
                        &*files[0].status,
                        &*files[0].job,
                        &*files[0].user,
                        &*files[0].date
                    ),
                    ("HELD", "BATCH", "QPGMR", "12345")
                );
            },
        );
    }

    #[test]
    fn spool_multiple_displays_continue_in_order_and_cancel_stops_deletion() {
        crate::test_support::isolated_environment_test(
            concat!(
                module_path!(),
                "::spool_multiple_displays_continue_in_order_and_cancel_stops_deletion"
            ),
            || {
                use crate::screens::Screen;
                use crossterm::event::{KeyCode, KeyEvent};
                let root = tempfile::tempdir().unwrap();
                let _spool = EnvGuard::set("L400_SPOOL_DIR", root.path().to_str().unwrap());
                std::fs::write(root.path().join("FIRST"), "First report\n").unwrap();
                std::fs::write(root.path().join("SECOND"), "Second report\n").unwrap();
                let mut view = super::AdminCommandView::spool_outq(
                    None,
                    crate::session::SessionContext::new(3),
                );
                for code in [
                    KeyCode::Char('5'),
                    KeyCode::Down,
                    KeyCode::Char('5'),
                    KeyCode::Enter,
                ] {
                    view.handle_key(KeyEvent::from(code));
                }
                assert!(view.lines.iter().any(|line| line == "First report"));
                view.handle_key(KeyEvent::from(KeyCode::F(6)));
                assert!(view.spool_viewer);
                assert!(view.spool_status_filter.is_none());
                view.handle_key(KeyEvent::from(KeyCode::F(12)));
                assert!(view.lines.iter().any(|line| line == "Second report"));
                view.handle_key(KeyEvent::from(KeyCode::F(12)));
                assert!(!view.spool_viewer);
                for code in [
                    KeyCode::Up,
                    KeyCode::Char('4'),
                    KeyCode::Down,
                    KeyCode::Char('5'),
                    KeyCode::Enter,
                ] {
                    view.handle_key(KeyEvent::from(code));
                }
                assert!(view.pending_action.is_some());
                view.handle_key(KeyEvent::from(KeyCode::F(12)));
                assert!(view.pending_action.is_none());
                assert!(view.spool_options.is_empty());
                assert!(root.path().join("FIRST").is_file());
                assert!(!view.spool_viewer);
            },
        );
    }

    #[test]
    fn spool_refresh_preserves_selection_by_path_and_viewer_reload_stays_in_viewer() {
        crate::test_support::isolated_environment_test(
            concat!(
                module_path!(),
                "::spool_refresh_preserves_selection_by_path_and_viewer_reload_stays_in_viewer"
            ),
            || {
                use crate::screens::Screen;
                use crossterm::event::{KeyCode, KeyEvent};
                let root = tempfile::tempdir().unwrap();
                let _spool = EnvGuard::set("L400_SPOOL_DIR", root.path().to_str().unwrap());
                std::fs::write(root.path().join("B"), "Before\n").unwrap();
                std::fs::write(root.path().join("C"), "Selected\n").unwrap();
                let mut view = super::AdminCommandView::spool_outq(
                    None,
                    crate::session::SessionContext::new(4),
                );
                view.handle_key(KeyEvent::from(KeyCode::Down));
                std::fs::write(root.path().join("A"), "Added\n").unwrap();
                view.handle_key(KeyEvent::from(KeyCode::F(5)));
                assert_eq!(view.selected_spool().unwrap().file_name, "C");
                view.handle_key(KeyEvent::from(KeyCode::Char('5')));
                view.handle_key(KeyEvent::from(KeyCode::Enter));
                std::fs::write(root.path().join("C"), "Changed\n").unwrap();
                view.handle_key(KeyEvent::from(KeyCode::F(5)));
                assert!(view.spool_viewer);
                assert!(view.lines.iter().any(|line| line == "Changed"));
            },
        );
    }
}
