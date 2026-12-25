//! Cooperative source debugging for explicit interpreter invocations, no installed runtime.
use crate::sql::HostFrame;
use crate::{Diagnostic, Execution, ExecutionLimits, Program, Span, Statement, Type, fail};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Location {
    pub line: usize,
    pub column: usize,
}
impl From<Span> for Location {
    fn from(s: Span) -> Self {
        Self {
            line: s.line,
            column: s.column,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SiteKind {
    Assignment,
    Condition,
    LoopTest,
    Call,
    Return,
    Leave,
    Iterate,
    RecordIo,
    Sql,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Site {
    pub location: Location,
    pub procedure: Option<String>,
    pub kind: SiteKind,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Breakpoint {
    pub line: usize,
    pub column: Option<usize>,
}
#[derive(Debug, Clone)]
pub struct Options {
    pub breakpoints: Vec<Breakpoint>,
    pub stop_at_entry: bool,
    pub limits: ExecutionLimits,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            breakpoints: vec![],
            stop_at_entry: true,
            limits: ExecutionLimits::default(),
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Continue,
    StepInto,
    StepOver,
    StepOut,
    Stop,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    Entry,
    Breakpoint,
    Step,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variable {
    pub kind: String,
    pub text: String,
    pub local: bool,
    pub readonly: bool,
    pub aliases: Vec<String>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// Debug invocation counter, not runtime job/activation identity.
    pub id: u64,
    pub procedure: Option<String>,
    pub call_site: Option<Location>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stop {
    pub site: Site,
    pub reason: Reason,
    pub stack: Vec<Frame>,
    pub variables: BTreeMap<String, Variable>,
    pub globals: BTreeMap<String, Variable>,
    /// Owned flags from explicitly bound in-memory records, before this site.
    pub files: BTreeMap<String, crate::io::FileStatus>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    Completed,
    Stopped,
    Failed(Diagnostic),
}
#[derive(Debug, Clone)]
pub struct Report {
    pub status: Status,
    /// Final/partial globals; inspectable values, never a resumable checkpoint.
    pub globals: Execution,
}
impl Report {
    /// Owned typed final/partial globals, converted exactly like paused snapshots.
    /// This is inspection only, never a continuation or an execution operation.
    pub fn global_variables(&self) -> Result<BTreeMap<String, Variable>, Diagnostic> {
        variables(&self.globals, None)
    }
}
/// SQL errors keep their original type, location and effect information. Ending
/// a debug invocation never confirms, undoes or closes caller-owned resources.
#[derive(Debug)]
pub enum SqlStatus<E> {
    Completed,
    Stopped,
    Failed(crate::sql::BodyError<E>),
}
#[derive(Debug)]
pub struct SqlReport<E> {
    pub status: SqlStatus<E>,
    pub globals: Execution,
}
impl<E> SqlReport<E> {
    pub fn global_variables(&self) -> Result<BTreeMap<String, Variable>, Diagnostic> {
        variables(&self.globals, None)
    }
}
impl<E: std::fmt::Display> SqlReport<E> {
    /// A display-only projection. The typed error remains in this report.
    pub fn visual_status(&self) -> Status {
        match &self.status {
            SqlStatus::Completed => Status::Completed,
            SqlStatus::Stopped => Status::Stopped,
            SqlStatus::Failed(crate::sql::BodyError::Rpg(d)) => Status::Failed(d.clone()),
            SqlStatus::Failed(crate::sql::BodyError::Sql {
                line,
                column,
                error,
            }) => Status::Failed(Diagnostic {
                line: *line,
                column: *column,
                message: error.to_string(),
            }),
        }
    }
}
impl Program {
    pub fn debug_sites(&self) -> Vec<Site> {
        fn block(body: &[Statement], procedure: Option<&str>, out: &mut Vec<Site>) {
            for s in body {
                let kind = match s {
                    Statement::Assign { .. } => SiteKind::Assignment,
                    Statement::If { .. } => SiteKind::Condition,
                    Statement::Loop { .. } => SiteKind::LoopTest,
                    Statement::Call { .. } => SiteKind::Call,
                    Statement::Return { .. } => SiteKind::Return,
                    Statement::Leave(_) => SiteKind::Leave,
                    Statement::Iterate(_) => SiteKind::Iterate,
                    Statement::Input(_) => SiteKind::RecordIo,
                    Statement::Sql(_) => SiteKind::Sql,
                };
                out.push(Site {
                    location: crate::runtime::statement_span(s).into(),
                    procedure: procedure.map(str::to_string),
                    kind,
                });
                match s {
                    Statement::If { yes, no, .. } => {
                        block(yes, procedure, out);
                        block(no, procedure, out);
                    }
                    Statement::Loop { body, .. } => block(body, procedure, out),
                    _ => (),
                }
            }
        }
        let mut sites = vec![];
        block(&self.body, None, &mut sites);
        for p in &self.procedures {
            block(&p.body, Some(&p.name), &mut sites);
        }
        sites.sort_by_key(|s| s.location);
        sites
    }
    /// Handler runs synchronously before a statement/loop test; snapshots own text,
    /// not live references. Stop exits only this interpreter invocation, no signals.
    pub fn debug(
        &self,
        inputs: &BTreeMap<String, String>,
        options: &Options,
        mut handler: impl FnMut(&Stop) -> Command,
    ) -> Result<Report, Diagnostic> {
        let mut controller = Controller::new(self, options, &mut handler)?;
        let (mut frame, budget) = crate::runtime::detached_frame(self, inputs, options.limits)?;
        let result = crate::runtime::run_detached(self, &mut frame, budget, Some(&mut controller));
        let status = if controller.stopped {
            Status::Stopped
        } else {
            match result {
                Ok(()) => Status::Completed,
                Err(e) => Status::Failed(e),
            }
        };
        Ok(Report {
            status,
            globals: frame.inner,
        })
    }
}
pub(crate) fn sql_session<E>(
    program: &Program,
    frame: &mut HostFrame,
    files: Option<&mut crate::io::Inputs>,
    options: &Options,
    mut dispatch: impl FnMut(&crate::sql::SqlInstruction, &mut HostFrame) -> Result<(), E>,
    mut handler: impl FnMut(&Stop) -> Command,
) -> Result<SqlReport<E>, Diagnostic> {
    let mut controller = Controller::new(program, options, &mut handler)?;
    let result = crate::runtime::execute_sql_records_debug(
        program,
        frame,
        options.limits,
        files.map(|files| files as &mut dyn crate::io::RecordFiles),
        &mut dispatch,
        Some(&mut controller),
    );
    let status = if controller.stopped {
        SqlStatus::Stopped
    } else {
        match result {
            Ok(()) => SqlStatus::Completed,
            Err(e) => SqlStatus::Failed(e),
        }
    };
    Ok(SqlReport {
        status,
        globals: frame.inner.clone(),
    })
}
pub(crate) fn input_session(
    program: &Program,
    frame: &mut HostFrame,
    files: &mut crate::io::Inputs,
    options: &Options,
    mut handler: impl FnMut(&Stop) -> Command,
) -> Result<Report, Diagnostic> {
    let mut controller = Controller::new(program, options, &mut handler)?;
    let result = crate::runtime::execute_input_debug(
        program,
        frame,
        options.limits,
        files,
        Some(&mut controller),
    );
    let status = if controller.stopped {
        Status::Stopped
    } else {
        match result {
            Ok(()) => Status::Completed,
            Err(e) => Status::Failed(e),
        }
    };
    Ok(Report {
        status,
        globals: frame.inner.clone(),
    })
}
pub(crate) trait Hooks {
    fn wants_snapshot(&mut self, at: Span) -> bool;
    fn paused(
        &mut self,
        at: Span,
        view: HostFrame,
        globals: Execution,
        files: BTreeMap<String, crate::io::FileStatus>,
    ) -> Result<(), Diagnostic>;
    fn enter(&mut self, name: &str, call_site: Span);
    fn leave(&mut self);
}
enum Mode {
    Run,
    Into,
    Frames(BTreeSet<u64>),
}
struct Controller<'a, F> {
    sites: BTreeMap<Location, Site>,
    breakpoints: BTreeSet<Location>,
    entry: bool,
    mode: Mode,
    reason: Reason,
    frames: Vec<Frame>,
    next: u64,
    handler: &'a mut F,
    stopped: bool,
}
impl<'a, F: FnMut(&Stop) -> Command> Controller<'a, F> {
    fn new(program: &Program, options: &Options, handler: &'a mut F) -> Result<Self, Diagnostic> {
        if options.breakpoints.len() > 128 {
            return Err(fail(Span::START, "At most128 source breakpoints"));
        }
        let sites = program
            .debug_sites()
            .into_iter()
            .map(|s| (s.location, s))
            .collect::<BTreeMap<_, _>>();
        let mut breakpoints = BTreeSet::new();
        for point in &options.breakpoints {
            let matched = sites
                .keys()
                .filter(|s| s.line == point.line && point.column.is_none_or(|c| c == s.column))
                .copied()
                .collect::<Vec<_>>();
            if matched.is_empty() {
                return Err(fail(
                    Span {
                        line: point.line,
                        column: point.column.unwrap_or(1),
                    },
                    "Breakpoint does not name an executable statement/loop test",
                ));
            }
            breakpoints.extend(matched);
        }
        Ok(Self {
            sites,
            breakpoints,
            entry: options.stop_at_entry,
            mode: Mode::Run,
            reason: Reason::Entry,
            frames: vec![Frame {
                id: 0,
                procedure: None,
                call_site: None,
            }],
            next: 1,
            handler,
            stopped: false,
        })
    }
}
impl<F: FnMut(&Stop) -> Command> Hooks for Controller<'_, F> {
    fn wants_snapshot(&mut self, at: Span) -> bool {
        let location = at.into();
        let stepping = match &self.mode {
            Mode::Run => false,
            Mode::Into => true,
            Mode::Frames(ids) => ids.contains(&self.frames.last().unwrap().id),
        };
        if self.entry {
            self.entry = false;
            self.reason = Reason::Entry;
            true
        } else if self.breakpoints.contains(&location) {
            self.reason = Reason::Breakpoint;
            true
        } else if stepping {
            self.reason = Reason::Step;
            true
        } else {
            false
        }
    }
    fn paused(
        &mut self,
        at: Span,
        view: HostFrame,
        globals: Execution,
        files: BTreeMap<String, crate::io::FileStatus>,
    ) -> Result<(), Diagnostic> {
        let site = self
            .sites
            .get(&at.into())
            .ok_or_else(|| fail(at, "Debugger site differs from typed program"))?
            .clone();
        let visible = variables(&view.inner, Some(&view))?;
        let globals = variables(&globals, None)?;
        let snapshot = Stop {
            site,
            reason: self.reason,
            stack: self.frames.clone(),
            variables: visible,
            globals,
            files,
        };
        self.mode = match (self.handler)(&snapshot) {
            Command::Continue => Mode::Run,
            Command::StepInto => Mode::Into,
            Command::StepOver => Mode::Frames(self.frames.iter().map(|f| f.id).collect()),
            Command::StepOut => Mode::Frames(
                self.frames[..self.frames.len() - 1]
                    .iter()
                    .map(|f| f.id)
                    .collect(),
            ),
            Command::Stop => {
                self.stopped = true;
                return Err(fail(at, "Interpreter stopped by debugger command"));
            }
        };
        Ok(())
    }
    fn enter(&mut self, name: &str, call_site: Span) {
        let id = self.next;
        self.next += 1;
        self.frames.push(Frame {
            id,
            procedure: Some(name.into()),
            call_site: Some(call_site.into()),
        });
    }
    fn leave(&mut self) {
        self.frames.pop();
    }
}
fn variables(
    frame: &Execution,
    view: Option<&HostFrame>,
) -> Result<BTreeMap<String, Variable>, Diagnostic> {
    frame
        .symbols
        .iter()
        .map(|(name, symbol)| {
            let kind = match symbol.kind {
                Type::Character(n) => format!("CHAR({n})"),
                Type::Packed(d) => format!("PACKED({}:{})", d.precision(), d.scale()),
                Type::Indicator => "IND".into(),
                Type::Integer16 => "INT(5)".into(),
            };
            let text = crate::runtime::text(symbol.kind, &frame.values[name], symbol.span)?;
            Ok((
                name.clone(),
                Variable {
                    kind,
                    text,
                    local: view.is_some_and(|v| v.locals.contains(name)),
                    readonly: view.is_some_and(|v| v.readonly.contains(name)),
                    aliases: view
                        .and_then(|v| v.aliases.get(name).cloned())
                        .unwrap_or_default(),
                },
            ))
        })
        .collect()
}
