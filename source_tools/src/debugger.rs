//! Visual adapters for synchronous RPG interpreter debugging with explicit effects.
//! Owns only the current stop and final values: no replay, trace or continuation.
pub mod dialog;

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use l400_rpg_frontend::{
    Diagnostic, Program,
    debug::{Breakpoint, Command, Options, Report, Site, Status, Stop, Variable},
};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Style},
    widgets::Widget,
};
use std::collections::BTreeMap;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    Free,
    Column,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Ready,
    Paused,
    Finished,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    Source,
    Visible,
    Globals,
    Stack,
    Files,
}
impl Pane {
    fn index(self) -> usize {
        match self {
            Self::Source => 0,
            Self::Visible => 1,
            Self::Globals => 2,
            Self::Stack => 3,
            Self::Files => 4,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    None,
    Start,
    Command(Command),
    Close,
}
/// A single explicit run. The program and view are split so a synchronous driver
/// can render/inspect at a stop without cloning/reexecuting the program.
pub struct Debugger {
    program: Program,
    view: View,
}
pub struct View {
    source: String,
    line_offsets: Vec<usize>,
    profile: Profile,
    sites: Vec<Site>,
    options: Options,
    phase: Phase,
    pane: Pane,
    selection: [usize; 5],
    record_mode: bool,
    sql_mode: bool,
    final_files: BTreeMap<String, l400_rpg_frontend::io::FileStatus>,
    page_size: usize,
    value_offset: usize,
    stop: Option<Stop>,
    status: Option<Status>,
    setup_error: Option<Diagnostic>,
    final_values: BTreeMap<String, Variable>,
    notice: String,
}
fn error(message: impl Into<String>) -> Diagnostic {
    Diagnostic {
        line: 1,
        column: 1,
        message: message.into(),
    }
}
fn source_buffer(lines: &[String], source_type: &str) -> Result<String, String> {
    if !source_type.eq_ignore_ascii_case("RPGLE") {
        return Err("Source debugging supports explicit RPGLE only".into());
    }
    checked_buffer(lines)
}
fn checked_buffer(lines: &[String]) -> Result<String, String> {
    if lines
        .iter()
        .try_fold(lines.len().saturating_sub(1), |n, s| {
            n.checked_add(s.len()).filter(|n| *n <= 65536)
        })
        .is_none()
    {
        return Err("Debugger source exceeds 65536 bytes".into());
    }
    Ok(lines.join("\n"))
}

/// SQL effects belong exclusively to the explicit caller dispatcher. This view
/// does not create a connection or manage SQL transactions/cursors on exit.
pub struct SqlDebugger {
    program: l400_rpg_frontend::sql::SqlProgram,
    records: Option<l400_rpg_frontend::io::InputSession>,
    view: View,
}
impl SqlDebugger {
    pub fn new(
        lines: &[String],
        source_type: &str,
        options: Options,
        records: Option<Vec<l400_rpg_frontend::io::InputFile>>,
    ) -> Result<Self, String> {
        if !source_type.eq_ignore_ascii_case("SQLRPGLE") {
            return Err("SQL debugging requires explicit SQLRPGLE source type".into());
        }
        let source = checked_buffer(lines)?;
        let program = if records.is_some() {
            l400_rpg_frontend::sql::SqlProgram::precompile_with_records(&source)
        } else {
            l400_rpg_frontend::sql::SqlProgram::precompile(&source)
        }
        .map_err(|e| e.to_string())?;
        let records = records
            .map(|files| program.bind_records(files))
            .transpose()
            .map_err(|e| e.to_string())?;
        let mut view = View::new(source, Profile::Free, program.debug_sites(), options);
        view.sql_mode = true;
        view.record_mode = records.is_some();
        if let Some(records) = &records {
            view.final_files = records.file_statuses();
        }
        Ok(Self {
            program,
            records,
            view,
        })
    }
    /// Read-only syntax for binding the caller's existing dispatcher/session.
    pub fn program(&self) -> &l400_rpg_frontend::sql::SqlProgram {
        &self.program
    }
    pub fn view(&self) -> &View {
        &self.view
    }
    pub fn view_mut(&mut self) -> &mut View {
        &mut self.view
    }
    pub fn records(&self, file: &str) -> Result<Vec<Vec<u8>>, Diagnostic> {
        self.records
            .as_ref()
            .ok_or_else(|| error("No working records bound"))?
            .records(file)
    }
    pub fn run<E: std::fmt::Display>(
        &mut self,
        current_lines: &[String],
        inputs: &BTreeMap<String, String>,
        dispatch: impl FnMut(
            &l400_rpg_frontend::sql::SqlInstruction,
            &mut l400_rpg_frontend::sql::HostFrame,
        ) -> Result<(), E>,
        mut driver: impl FnMut(&mut View) -> Command,
    ) -> Result<l400_rpg_frontend::debug::SqlReport<E>, Diagnostic> {
        self.view.before_run(current_lines)?;
        let mut frame = match self.program.host_frame(inputs) {
            Ok(frame) => frame,
            Err(e) => {
                self.view.setup_failed(e.clone());
                return Err(e);
            }
        };
        let options = self.view.options.clone();
        let view = &mut self.view;
        let handler = |stop: &Stop| {
            view.paused(stop);
            driver(view)
        };
        let result = if let Some(records) = &mut self.records {
            self.program
                .debug_with_records(&mut frame, records, &options, dispatch, handler)
        } else {
            self.program
                .debug_with(&mut frame, &options, dispatch, handler)
        };
        if let Some(records) = &self.records {
            view.final_files = records.file_statuses();
        }
        match result {
            Ok(report) => {
                view.finish(report.visual_status(), report.global_variables()?);
                Ok(report)
            }
            Err(e) => {
                view.setup_failed(e.clone());
                Err(e)
            }
        }
    }
}

/// Owns one explicitly bound in-memory working set. No installed file/runtime.
pub struct IoDebugger {
    session: l400_rpg_frontend::io::InputSession,
    view: View,
}
impl IoDebugger {
    pub fn new(
        lines: &[String],
        source_type: &str,
        options: Options,
        records: Vec<l400_rpg_frontend::io::InputFile>,
    ) -> Result<Self, String> {
        let source = source_buffer(lines, source_type)?;
        let program =
            l400_rpg_frontend::io::IoProgram::compile(&source).map_err(|e| e.to_string())?;
        let sites = program.debug_sites();
        let session = program.bind_inputs(records).map_err(|e| e.to_string())?;
        let mut view = View::new(source, Profile::Free, sites, options);
        view.record_mode = true;
        view.final_files = session.file_statuses();
        Ok(Self { session, view })
    }
    pub fn view(&self) -> &View {
        &self.view
    }
    pub fn view_mut(&mut self) -> &mut View {
        &mut self.view
    }
    pub fn records(&self, file: &str) -> Result<Vec<Vec<u8>>, Diagnostic> {
        self.session.records(file)
    }
    pub fn run(
        &mut self,
        current_lines: &[String],
        inputs: &BTreeMap<String, String>,
        mut driver: impl FnMut(&mut View) -> Command,
    ) -> Result<Report, Diagnostic> {
        self.view.before_run(current_lines)?;
        let mut frame = match self.session.host_frame(inputs) {
            Ok(frame) => frame,
            Err(e) => {
                self.view.setup_failed(e.clone());
                return Err(e);
            }
        };
        let options = self.view.options.clone();
        let view = &mut self.view;
        let result = self.session.debug(&mut frame, &options, |stop| {
            view.paused(stop);
            driver(view)
        });
        view.final_files = self.session.file_statuses();
        match result {
            Ok(report) => {
                view.finish(report.status.clone(), report.global_variables()?);
                Ok(report)
            }
            Err(e) => {
                view.setup_failed(e.clone());
                Err(e)
            }
        }
    }
}

impl Debugger {
    /// Snapshot only; compilation never starts execution. RPGLE plus an explicit
    /// pure profile is required. SQL/file I/O remains rejected by Program.
    pub fn new(
        lines: &[String],
        source_type: &str,
        profile: Profile,
        options: Options,
    ) -> Result<Self, String> {
        let source = source_buffer(lines, source_type)?;
        let program = match profile {
            Profile::Free => Program::compile(&source),
            Profile::Column => Program::compile_fixed(&source),
        }
        .map_err(|e| e.to_string())?;
        let sites = program.debug_sites();
        Ok(Self {
            program,
            view: View::new(source, profile, sites, options),
        })
    }
    pub fn view(&self) -> &View {
        &self.view
    }
    pub fn view_mut(&mut self) -> &mut View {
        &mut self.view
    }
    /// One synchronous interpreter invocation. The editor buffer is borrowed for
    /// the run and must match the snapshot before any instruction. Driver time is
    /// caller-owned, as with Program::debug; no OS input loop/thread is installed.
    pub fn run(
        &mut self,
        current_lines: &[String],
        inputs: &BTreeMap<String, String>,
        mut driver: impl FnMut(&mut View) -> Command,
    ) -> Result<Report, Diagnostic> {
        self.view.before_run(current_lines)?;
        let options = self.view.options.clone();
        let view = &mut self.view;
        match self.program.debug(inputs, &options, |stop| {
            view.paused(stop);
            driver(view)
        }) {
            Ok(report) => {
                view.finish(report.status.clone(), report.global_variables()?);
                Ok(report)
            }
            Err(e) => {
                view.setup_failed(e.clone());
                Err(e)
            }
        }
    }
}
impl View {
    fn new(source: String, profile: Profile, sites: Vec<Site>, options: Options) -> Self {
        let line_offsets = std::iter::once(0)
            .chain(
                source
                    .bytes()
                    .enumerate()
                    .filter_map(|(i, b)| (b == b'\n').then_some(i + 1)),
            )
            .collect();
        Self {
            source,
            line_offsets,
            profile,
            sites,
            options,
            phase: Phase::Ready,
            pane: Pane::Source,
            selection: [0; 5],
            record_mode: false,
            sql_mode: false,
            final_files: BTreeMap::new(),
            page_size: 7,
            value_offset: 0,
            stop: None,
            status: None,
            setup_error: None,
            final_values: BTreeMap::new(),
            notice: String::new(),
        }
    }
    fn before_run(&mut self, current_lines: &[String]) -> Result<(), Diagnostic> {
        if self.phase != Phase::Ready {
            return Err(error(
                "This debugger run already ended; create a new debugger to run again",
            ));
        }
        if !self
            .source
            .split('\n')
            .eq(current_lines.iter().map(String::as_str))
        {
            let e = error("Source buffer changed; rebuild debugger before starting");
            self.setup_failed(e.clone());
            return Err(e);
        }
        Ok(())
    }
    pub fn file_statuses(&self) -> &BTreeMap<String, l400_rpg_frontend::io::FileStatus> {
        self.stop.as_ref().map_or(&self.final_files, |s| &s.files)
    }
    pub fn phase(&self) -> Phase {
        self.phase
    }
    pub fn pane(&self) -> Pane {
        self.pane
    }
    pub fn snapshot(&self) -> Option<&Stop> {
        self.stop.as_ref()
    }
    pub fn status(&self) -> Option<&Status> {
        self.status.as_ref()
    }
    pub fn setup_error(&self) -> Option<&Diagnostic> {
        self.setup_error.as_ref()
    }
    pub fn final_values(&self) -> &BTreeMap<String, Variable> {
        &self.final_values
    }
    pub fn breakpoints(&self) -> &[Breakpoint] {
        &self.options.breakpoints
    }
    pub fn notice(&self) -> &str {
        &self.notice
    }
    pub fn selected_site(&self) -> Option<&Site> {
        self.sites.get(self.selection[0])
    }
    pub fn help(&self) -> Vec<String> {
        let mut lines: Vec<String> = [
        "Pure RPG source debugger, one explicit interpreter run over this snapshot.",
        "Before starting: Source arrows select an executable site; F9 toggles its breakpoint; F5 starts.",
        "Paused: F11=step into, F10=next, F6=out, F5=continue, F12/F3=end this run.",
        "Tab cycles source, visible variables, globals and stack; arrows/Home/End/Page keys select.",
        "Left/Right scroll exact variable text by bytes; spaces are preserved inside brackets.",
        "Visible variables always belong to the current stop. Stack Enter shows the calling statement only.",
        "Breakpoints are fixed when execution starts; inspection never assigns or evaluates expressions.",
        "Completed/stopped/failed runs cannot resume or replay. F12 closes the finished view.",
        "No native attach, SQL/file-I/O or installed runtime debugging.",
    ].into_iter().map(str::to_string).collect();
        if self.record_mode {
            lines[0] = "RPG working-record debugger, one explicit interpreter run.".into();
            lines[3] =
                "Tab cycles source, visible variables, globals, stack and file flags.".into();
            lines[8] = "No native attach, SQL, persistence or installed runtime debugging.".into();
            lines.push(
                "Working records stay in memory; ending the run does not undo completed changes."
                    .into(),
            );
        }
        if self.sql_mode {
            lines[0] = "SQLRPGLE debugger, one invocation over an explicit SQL dispatcher.".into();
            lines[8] =
                "No native attach, connection setup, persistence or installed runtime debugging."
                    .into();
            lines.push("Ending or failing never retries SQL, closes cursors, commits or rolls back. The caller owns effects/resources.".into());
            lines.push("SQLSTATE/NULL indicators are ordinary declared hosts; SQL errors retain their original type and source location.".into());
        }
        lines
    }
    fn paused(&mut self, stop: &Stop) {
        self.phase = Phase::Paused;
        self.notice.clear();
        self.value_offset = 0;
        self.selection[0] = self
            .sites
            .iter()
            .position(|s| s.location == stop.site.location)
            .unwrap_or(0);
        self.selection[1] = self.selection[1].min(stop.variables.len().saturating_sub(1));
        self.selection[2] = self.selection[2].min(stop.globals.len().saturating_sub(1));
        self.selection[3] = stop.stack.len().saturating_sub(1);
        self.selection[4] = self.selection[4].min(stop.files.len().saturating_sub(1));
        self.stop = Some(stop.clone());
    }
    fn finish(&mut self, status: Status, values: BTreeMap<String, Variable>) {
        if let Status::Failed(e) = &status
            && let Some((i, _)) = self
                .sites
                .iter()
                .enumerate()
                .filter(|(_, s)| s.location.line == e.line && s.location.column <= e.column)
                .max_by_key(|(_, s)| s.location.column)
        {
            self.selection[0] = i;
        }
        self.phase = Phase::Finished;
        self.stop = None;
        self.status = Some(status);
        self.final_values = values;
        self.notice.clear();
        self.value_offset = 0;
        self.selection[1] = self.selection[1].min(self.final_values.len().saturating_sub(1));
        self.selection[2] = self.selection[2].min(self.final_values.len().saturating_sub(1));
        self.selection[3] = 0;
        self.selection[4] = self.selection[4].min(self.final_files.len().saturating_sub(1));
    }
    fn setup_failed(&mut self, e: Diagnostic) {
        self.phase = Phase::Finished;
        self.stop = None;
        self.setup_error = Some(e);
        self.final_values.clear();
    }
    fn variables(&self) -> &BTreeMap<String, Variable> {
        self.stop.as_ref().map_or(&self.final_values, |s| {
            if self.pane == Pane::Globals {
                &s.globals
            } else {
                &s.variables
            }
        })
    }
    fn count(&self) -> usize {
        match self.pane {
            Pane::Source => self.sites.len(),
            Pane::Visible | Pane::Globals => self.variables().len(),
            Pane::Stack => self.stop.as_ref().map_or(0, |s| s.stack.len()),
            Pane::Files => self.file_statuses().len(),
        }
    }
    fn selected_variable(&self) -> Option<(&String, &Variable)> {
        self.variables()
            .iter()
            .nth(self.selection[self.pane.index()])
    }
    fn line(&self, n: usize) -> &str {
        let Some(start) = n
            .checked_sub(1)
            .and_then(|i| self.line_offsets.get(i))
            .copied()
        else {
            return "";
        };
        let end = self
            .line_offsets
            .get(n)
            .map_or(self.source.len(), |i| i - 1);
        &self.source[start..end]
    }
    pub fn handle(&mut self, key: KeyEvent) -> Action {
        if key.kind == KeyEventKind::Release
            || key
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            return Action::None;
        }
        if matches!(key.code, KeyCode::F(3) | KeyCode::F(12) | KeyCode::Esc) {
            return if self.phase == Phase::Paused {
                Action::Command(Command::Stop)
            } else {
                Action::Close
            };
        }
        if key.code == KeyCode::F(5) {
            return match self.phase {
                Phase::Ready => Action::Start,
                Phase::Paused => Action::Command(Command::Continue),
                Phase::Finished => Action::None,
            };
        }
        if matches!(key.code, KeyCode::F(6) | KeyCode::F(10) | KeyCode::F(11)) {
            return if self.phase == Phase::Paused {
                Action::Command(match key.code {
                    KeyCode::F(6) => Command::StepOut,
                    KeyCode::F(10) => Command::StepOver,
                    _ => Command::StepInto,
                })
            } else {
                Action::None
            };
        }
        if key.code == KeyCode::F(9) {
            if self.phase != Phase::Ready {
                self.notice = "Breakpoints are configured before this run".into();
                return Action::None;
            }
            if self.pane == Pane::Source
                && let Some(site) = self.selected_site()
            {
                let location = site.location;
                let matches = |b: &Breakpoint| {
                    b.line == location.line && b.column.is_none_or(|c| c == location.column)
                };
                if self.options.breakpoints.iter().any(matches) {
                    self.options.breakpoints.retain(|b| !matches(b));
                    self.notice.clear();
                } else if self.options.breakpoints.len() < 128 {
                    self.options.breakpoints.push(Breakpoint {
                        line: location.line,
                        column: Some(location.column),
                    });
                    self.notice.clear();
                } else {
                    self.notice = "At most 128 source breakpoints".into();
                }
            }
            return Action::None;
        }
        let pane = self.pane.index();
        let last = self.count().saturating_sub(1);
        match key.code {
            KeyCode::Tab => {
                self.pane = match self.pane {
                    Pane::Source => Pane::Visible,
                    Pane::Visible => Pane::Globals,
                    Pane::Globals => Pane::Stack,
                    Pane::Stack if self.record_mode => Pane::Files,
                    Pane::Stack | Pane::Files => Pane::Source,
                };
                self.value_offset = 0;
            }
            KeyCode::Up => {
                self.selection[pane] = self.selection[pane].saturating_sub(1);
                self.value_offset = 0;
            }
            KeyCode::Down => {
                self.selection[pane] = self.selection[pane].saturating_add(1).min(last);
                self.value_offset = 0;
            }
            KeyCode::Home => {
                self.selection[pane] = 0;
                self.value_offset = 0;
            }
            KeyCode::End => {
                self.selection[pane] = last;
                self.value_offset = 0;
            }
            KeyCode::PageUp => {
                self.selection[pane] = self.selection[pane].saturating_sub(self.page_size);
                self.value_offset = 0;
            }
            KeyCode::PageDown => {
                self.selection[pane] = self.selection[pane]
                    .saturating_add(self.page_size)
                    .min(last);
                self.value_offset = 0;
            }
            KeyCode::Left => self.value_offset = self.value_offset.saturating_sub(8),
            KeyCode::Right if matches!(self.pane, Pane::Visible | Pane::Globals) => {
                let last = self
                    .selected_variable()
                    .map_or(0, |(_, v)| v.text.len().saturating_sub(1));
                self.value_offset = self.value_offset.saturating_add(8).min(last);
            }
            KeyCode::Enter if self.pane == Pane::Stack => {
                let location = self
                    .stop
                    .as_ref()
                    .and_then(|s| s.stack.get(self.selection[3]))
                    .and_then(|f| f.call_site);
                if let Some(at) = location
                    && let Some((i, _)) = self
                        .sites
                        .iter()
                        .enumerate()
                        .filter(|(_, s)| {
                            s.location.line == at.line && s.location.column <= at.column
                        })
                        .max_by_key(|(_, s)| s.location.column)
                {
                    self.selection[0] = i;
                    self.pane = Pane::Source;
                }
            }
            _ => (),
        }
        Action::None
    }
    fn paint(&mut self, area: Rect, buffer: &mut Buffer) {
        let area = area.intersection(buffer.area);
        if area.is_empty() {
            return;
        }
        let base = Style::default().fg(Color::Green).bg(Color::Black);
        for y in area.y..area.bottom() {
            for x in area.x..area.right() {
                buffer[(x, y)].reset();
                buffer[(x, y)].set_style(base);
            }
        }
        let put = |b: &mut Buffer, row: u16, text: &str, selected: bool| {
            if row < area.height {
                let clean = text
                    .chars()
                    .map(|c| if c.is_control() { ' ' } else { c })
                    .collect::<String>();
                b.set_stringn(
                    area.x,
                    area.y + row,
                    clean,
                    area.width as usize,
                    if selected {
                        Style::default().fg(Color::Black).bg(Color::Green)
                    } else {
                        base
                    },
                );
            }
        };
        if area.width < 72 || area.height < 14 {
            put(buffer, 0, "RPG debugger requires 72x14; F12 returns", false);
            return;
        }
        self.page_size = usize::from(area.height - 8);
        let state = if self.setup_error.is_some() {
            "Setup failed"
        } else {
            match self.status.as_ref() {
                Some(Status::Completed) => "Completed",
                Some(Status::Stopped) => "Stopped (run ended)",
                Some(Status::Failed(_)) => "Failed",
                None => {
                    if self.phase == Phase::Paused {
                        "Paused"
                    } else {
                        "Ready"
                    }
                }
            }
        };
        put(
            buffer,
            0,
            if self.record_mode {
                "RPG debugger - working records in memory"
            } else {
                "RPG debugger - source snapshot"
            },
            false,
        );
        put(
            buffer,
            1,
            &format!(
                "{} | {state} | {:?}",
                if self.sql_mode {
                    "SQLRPGLE".into()
                } else {
                    format!("{:?}", self.profile)
                },
                self.pane
            ),
            false,
        );
        if let Some(stop) = &self.stop {
            put(
                buffer,
                2,
                &format!(
                    "{:?} {}:{} {} {:?}",
                    stop.reason,
                    stop.site.location.line,
                    stop.site.location.column,
                    stop.site.procedure.as_deref().unwrap_or("MAIN"),
                    stop.site.kind
                ),
                false,
            );
        } else if let Some(e) = self.setup_error.as_ref().or(match &self.status {
            Some(Status::Failed(e)) => Some(e),
            _ => None,
        }) {
            put(buffer, 2, &e.to_string(), false);
        } else {
            put(
                buffer,
                2,
                if self.phase == Phase::Ready {
                    "F9 configures exact-site breakpoints; F5 starts explicitly"
                } else {
                    "Run ended; no live stack or resumable continuation"
                },
                false,
            );
        }
        put(buffer, 3, &self.notice, false);
        let selected = self.selection[self.pane.index()];
        let start = selected / self.page_size * self.page_size;
        match self.pane {
            Pane::Source => {
                put(
                    buffer,
                    4,
                    "  BP Line:Col  Procedure        Source statement",
                    false,
                );
                for (i, site) in self
                    .sites
                    .iter()
                    .enumerate()
                    .skip(start)
                    .take(self.page_size)
                {
                    let bp = self.options.breakpoints.iter().any(|b| {
                        b.line == site.location.line
                            && b.column.is_none_or(|c| c == site.location.column)
                    });
                    let active = self
                        .stop
                        .as_ref()
                        .is_some_and(|s| s.site.location == site.location);
                    put(
                        buffer,
                        5 + (i - start) as u16,
                        &format!(
                            "{} {} {:>4}:{:<3} {:<16.16} {}",
                            if active { '>' } else { ' ' },
                            if bp { 'B' } else { ' ' },
                            site.location.line,
                            site.location.column,
                            site.procedure.as_deref().unwrap_or("MAIN"),
                            self.line(site.location.line)
                        ),
                        i == selected,
                    );
                }
                if self.sites.is_empty() {
                    put(buffer, 5, "No executable sites", false);
                }
            }
            Pane::Visible | Pane::Globals => {
                put(
                    buffer,
                    4,
                    if self.phase == Phase::Finished {
                        "Final/partial globals (this run ended)"
                    } else {
                        "Name               Type             Scope / CONST"
                    },
                    false,
                );
                for (i, (name, var)) in self
                    .variables()
                    .iter()
                    .enumerate()
                    .skip(start)
                    .take(self.page_size)
                {
                    put(
                        buffer,
                        5 + (i - start) as u16,
                        &format!(
                            "{name:<18.18} {:<16.16} {}{}",
                            var.kind,
                            if var.local { "LOCAL" } else { "GLOBAL" },
                            if var.readonly { " CONST" } else { "" }
                        ),
                        i == selected,
                    );
                }
                if let Some((_, var)) = self.selected_variable() {
                    let offset = self.value_offset.min(var.text.len());
                    let available = usize::from(area.width).saturating_sub(32);
                    let end = offset.saturating_add(available).min(var.text.len());
                    put(
                        buffer,
                        area.height - 3,
                        &format!(
                            "Value {offset}..{end}/{} [{}]",
                            var.text.len(),
                            &var.text[offset..end]
                        ),
                        false,
                    );
                    put(
                        buffer,
                        3,
                        &format!(
                            "aliases: {} | Left/Right scroll text",
                            var.aliases.join(",")
                        ),
                        false,
                    );
                } else {
                    put(buffer, 5, "No values in this state", false);
                }
            }
            Pane::Files => {
                put(
                    buffer,
                    4,
                    "File             FOUND EQUAL EOF    (working memory only)",
                    false,
                );
                for (i, (file, flags)) in self
                    .file_statuses()
                    .iter()
                    .enumerate()
                    .skip(start)
                    .take(self.page_size)
                {
                    put(
                        buffer,
                        5 + (i - start) as u16,
                        &format!(
                            "{:<16.16} {:<5} {:<5} {}",
                            file, flags.found, flags.equal, flags.eof
                        ),
                        i == selected,
                    );
                }
                if self.file_statuses().is_empty() {
                    put(buffer, 5, "No bound working records", false);
                }
            }
            Pane::Stack => {
                put(
                    buffer,
                    4,
                    "Frame ID   Procedure        Call site (Enter shows source)",
                    false,
                );
                if let Some(stop) = &self.stop {
                    for (i, frame) in stop
                        .stack
                        .iter()
                        .enumerate()
                        .skip(start)
                        .take(self.page_size)
                    {
                        put(
                            buffer,
                            5 + (i - start) as u16,
                            &format!(
                                "{:<10} {:<16.16} {}",
                                frame.id,
                                frame.procedure.as_deref().unwrap_or("MAIN"),
                                frame
                                    .call_site
                                    .map_or("-".into(), |p| format!("{}:{}", p.line, p.column))
                            ),
                            i == selected,
                        );
                    }
                } else {
                    put(buffer, 5, "No live stack", false);
                }
            }
        }
        if !self.notice.is_empty() {
            put(buffer, 3, &self.notice, false);
        }
        put(
            buffer,
            area.height - 2,
            "Tab=Pane Arrows/Pg=Select Left/Right=Value",
            false,
        );
        put(
            buffer,
            area.height - 1,
            match self.phase {
                Phase::Ready => "F9=Breakpoint F5=Start F12=Close",
                Phase::Paused => "F5=Continue F10=Next F11=Step F6=Out F12=End",
                Phase::Finished => "F12=Close (execution ended)",
            },
            false,
        );
    }
}
impl Widget for &mut View {
    fn render(self, area: Rect, buffer: &mut Buffer) {
        self.paint(area, buffer);
    }
}
