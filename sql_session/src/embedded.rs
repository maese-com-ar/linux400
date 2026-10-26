//! Explicit instruction dispatch and supported RPG body execution on one Session.
use crate::{
    Completion, Cursor, Driver, Effect, Failure, Origin, Session, SqlState, Transaction,
    TransactionCompletion,
};
use l400_rpg_frontend::sql::{
    BodyError, HostFrame, InstructionKind as I, SqlInstruction, SqlPlan, SqlProgram,
    TransactionControl as T,
};
use l400_rpg_frontend::{io::InputSession, native::NativeSqlProgram};
use std::collections::BTreeMap;
#[derive(Debug, Clone)]
pub enum StepCompletion {
    /// Compile-time declaration; no SQL was dispatched.
    Declared {
        name: String,
    },
    Statement(Completion),
    Opened {
        name: String,
    },
    Fetched(Completion),
    Closed(Completion),
    Transaction(TransactionCompletion),
}
impl StepCompletion {
    /// DECLARE is metadata, not a dispatched SQL operation or new SQLSTATE.
    pub fn sqlstate(&self) -> Option<SqlState> {
        match self {
            Self::Declared { .. } => None,
            Self::Statement(c) | Self::Fetched(c) | Self::Closed(c) => Some(c.state),
            Self::Transaction(c) => Some(c.state),
            Self::Opened { .. } => Some(SqlState::SUCCESS),
        }
    }
}
#[derive(Debug, Clone)]
pub struct ExecutedInstruction {
    pub index: usize,
    pub line: usize,
    pub column: usize,
    pub completion: StepCompletion,
}
#[derive(Debug, Clone)]
pub struct BodyReport {
    pub completed: Vec<ExecutedInstruction>,
}
#[derive(Debug)]
pub struct DebugBodyReport {
    pub execution: l400_rpg_frontend::debug::SqlReport<Failure>,
    pub completed: Vec<ExecutedInstruction>,
}
#[derive(Debug, Clone)]
pub struct BodyFailure {
    pub cause: BodyError<Failure>,
    /// Successful reached instructions only; the failing instruction is in cause.
    pub completed: Vec<ExecutedInstruction>,
}
impl std::fmt::Display for BodyFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.cause.fmt(f)
    }
}
impl std::error::Error for BodyFailure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.cause)
    }
}
/// Holds the name-to-handle mapping while borrowing the same physical session.
/// step uses lexical indices; execute_body follows the typed RPG control flow.
pub struct Embedded<'a, D> {
    pub(super) session: &'a mut Session<D>,
    instructions: Vec<SqlInstruction>,
    program: SqlProgram,
    declarations: BTreeMap<String, SqlPlan>,
    open: BTreeMap<String, Cursor>,
}
impl<D: Driver> Session<D> {
    /// Bind precompiled syntax to this session without executing anything.
    pub fn bind_program(&mut self, program: &SqlProgram) -> Embedded<'_, D> {
        let instructions: Vec<_> = program.instructions().into_iter().cloned().collect();
        let declarations = instructions
            .iter()
            .filter_map(|s| match s.kind() {
                I::DeclareCursor { name, query } => Some((name.clone(), query.clone())),
                _ => None,
            })
            .collect();
        Embedded {
            session: self,
            instructions,
            program: program.clone(),
            declarations,
            open: BTreeMap::new(),
        }
    }
}
impl<D: Driver> Embedded<'_, D> {
    /// Dispatch through the same retained session, pruning only metadata of
    /// already-owned cursors. No mutable session escape, replacement or cleanup.
    pub fn execute_command<C>(&mut self, command: C) -> Result<D::Output, Failure>
    where
        D: crate::CommandDriver<C>,
    {
        self.prune();
        let result = self.session.execute_command(command);
        self.prune();
        result
    }
    /// Caller chooses the instruction and handles SQLSTATE/error/02000. Does not
    /// advance a program counter, execute RPG assignments, branches, or retry.
    pub fn step(&mut self, index: usize, frame: &mut HostFrame) -> Result<StepCompletion, Failure> {
        let instruction = self.instructions.get(index).cloned().ok_or_else(|| {
            let mut e = local(SqlState::ARGUMENT, "Instruction index out of range");
            e.backend = Some(self.session.backend().into());
            e
        })?;
        self.dispatch(&instruction, frame)
    }
    fn dispatch(
        &mut self,
        instruction: &SqlInstruction,
        frame: &mut HostFrame,
    ) -> Result<StepCompletion, Failure> {
        self.prune();
        let result = self.dispatch_inner(instruction, frame);
        self.prune();
        result.map_err(|mut e| {
            e.backend = Some(self.session.backend().into());
            e
        })
    }
    fn prune(&mut self) {
        self.open.retain(|_, c| self.session.has_cursor(c));
    }
    fn dispatch_inner(
        &mut self,
        instruction: &SqlInstruction,
        frame: &mut HostFrame,
    ) -> Result<StepCompletion, Failure> {
        match instruction.kind() {
            I::Statement(plan) => self.session.run(plan, frame).map(StepCompletion::Statement),
            I::DeclareCursor { name, .. } => Ok(StepCompletion::Declared { name: name.clone() }),
            I::Transaction(op) => self
                .session
                .transaction(match op {
                    T::Begin => Transaction::Begin,
                    T::Commit => Transaction::Commit,
                    T::Rollback => Transaction::Rollback,
                })
                .map(StepCompletion::Transaction),
            I::OpenCursor { name } => {
                if self.open.contains_key(name) {
                    return Err(local(
                        SqlState::CURSOR,
                        "Cursor is already open; CLOSE or transaction end must be explicit",
                    ));
                }
                let plan = self
                    .declarations
                    .get(name)
                    .ok_or_else(|| local(SqlState::CURSOR, "Cursor declaration unavailable"))?;
                let cursor = self.session.open_cursor(plan, frame)?;
                self.open.insert(name.clone(), cursor);
                Ok(StepCompletion::Opened { name: name.clone() })
            }
            I::FetchCursor { name, output } => {
                let cursor = self.open.get(name).ok_or_else(|| {
                    local(
                        SqlState::CURSOR,
                        "Cursor is not open in this program binding",
                    )
                })?;
                self.session
                    .fetch_next_into(cursor, output, frame)
                    .map(StepCompletion::Fetched)
            }
            I::CloseCursor { name } => {
                let cursor = self.open.get(name).ok_or_else(|| {
                    local(
                        SqlState::CURSOR,
                        "Cursor is not open in this program binding",
                    )
                })?;
                let completion = self.session.close_cursor(cursor)?;
                self.open.remove(name);
                Ok(StepCompletion::Closed(completion))
            }
        }
    }
    /// Execute the supported RPG body, dispatching only SQL reached by its
    /// assignments/IF control flow. Stops at first error, retaining frame/resources.
    pub fn execute_body(&mut self, frame: &mut HostFrame) -> Result<BodyReport, BodyFailure> {
        self.execute_body_inner(
            frame,
            None,
            l400_rpg_frontend::ExecutionLimits::default(),
            None,
            None,
        )
    }
    /// Opt in to a declared CHAR(5) diagnostic output. No variable is synthesized.
    /// Unknown server SQLSTATE stays absent in Failure and leaves this host intact.
    pub fn execute_body_with_status(
        &mut self,
        frame: &mut HostFrame,
        sqlstate_host: &str,
    ) -> Result<BodyReport, BodyFailure> {
        self.execute_body_inner(
            frame,
            Some(sqlstate_host),
            l400_rpg_frontend::ExecutionLimits::default(),
            None,
            None,
        )
    }
    pub fn execute_body_with_limits(
        &mut self,
        frame: &mut HostFrame,
        limits: l400_rpg_frontend::ExecutionLimits,
    ) -> Result<BodyReport, BodyFailure> {
        self.execute_body_inner(frame, None, limits, None, None)
    }
    pub fn execute_body_with_status_and_limits(
        &mut self,
        frame: &mut HostFrame,
        host: &str,
        limits: l400_rpg_frontend::ExecutionLimits,
    ) -> Result<BodyReport, BodyFailure> {
        self.execute_body_inner(frame, Some(host), limits, None, None)
    }
    /// Execute the compiled RPG body against this same session and resource map.
    pub fn execute_native_body(
        &mut self,
        native: &NativeSqlProgram,
        frame: &mut HostFrame,
    ) -> Result<BodyReport, BodyFailure> {
        self.execute_body_inner(
            frame,
            None,
            l400_rpg_frontend::ExecutionLimits::default(),
            Some(native),
            None,
        )
    }
    pub fn execute_native_body_with_status(
        &mut self,
        native: &NativeSqlProgram,
        frame: &mut HostFrame,
        host: &str,
    ) -> Result<BodyReport, BodyFailure> {
        self.execute_native_body_with_status_and_limits(
            native,
            frame,
            host,
            l400_rpg_frontend::ExecutionLimits::default(),
        )
    }
    pub fn execute_native_body_with_limits(
        &mut self,
        native: &NativeSqlProgram,
        frame: &mut HostFrame,
        limits: l400_rpg_frontend::ExecutionLimits,
    ) -> Result<BodyReport, BodyFailure> {
        self.execute_body_inner(frame, None, limits, Some(native), None)
    }
    pub fn execute_native_body_with_status_and_limits(
        &mut self,
        native: &NativeSqlProgram,
        frame: &mut HostFrame,
        host: &str,
        limits: l400_rpg_frontend::ExecutionLimits,
    ) -> Result<BodyReport, BodyFailure> {
        self.execute_body_inner(frame, Some(host), limits, Some(native), None)
    }
    /// One RPG body over explicit SQL resources and independent working records.
    /// SQL transaction commands do not commit/undo the in-memory records.
    pub fn execute_body_with_records(
        &mut self,
        frame: &mut HostFrame,
        records: &mut InputSession,
        status_host: Option<&str>,
        limits: l400_rpg_frontend::ExecutionLimits,
    ) -> Result<BodyReport, BodyFailure> {
        self.execute_body_inner(frame, status_host, limits, None, Some(records))
    }
    /// The same explicit session/SQLSTATE dispatch with source-level pauses.
    /// Pausing/ending adds no transaction, cursor or retry operation. Resources
    /// remain owned here and can be handed off explicitly with into_cursors.
    pub fn debug_body(
        &mut self,
        frame: &mut HostFrame,
        records: Option<&mut InputSession>,
        status_host: Option<&str>,
        options: &l400_rpg_frontend::debug::Options,
        handler: impl FnMut(&l400_rpg_frontend::debug::Stop) -> l400_rpg_frontend::debug::Command,
    ) -> Result<DebugBodyReport, l400_rpg_frontend::Diagnostic> {
        self.validate_body_status(frame, status_host)
            .map_err(|e| match e.cause {
                BodyError::Rpg(d) => d,
                BodyError::Sql { .. } => unreachable!("status validation never executes SQL"),
            })?;
        let program = self.program.clone();
        let mut completed = vec![];
        let dispatch = |instruction: &SqlInstruction, frame: &mut HostFrame| {
            completed.push(self.dispatch_body(instruction, frame, status_host)?);
            Ok(())
        };
        let execution = match records {
            Some(records) => program.debug_with_records(frame, records, options, dispatch, handler),
            None => program.debug_with(frame, options, dispatch, handler),
        }?;
        Ok(DebugBodyReport {
            execution,
            completed,
        })
    }
    pub fn execute_native_body_with_records(
        &mut self,
        native: &NativeSqlProgram,
        frame: &mut HostFrame,
        records: &mut InputSession,
        status_host: Option<&str>,
        limits: l400_rpg_frontend::ExecutionLimits,
    ) -> Result<BodyReport, BodyFailure> {
        self.execute_body_inner(frame, status_host, limits, Some(native), Some(records))
    }
    fn execute_body_inner(
        &mut self,
        frame: &mut HostFrame,
        status_host: Option<&str>,
        limits: l400_rpg_frontend::ExecutionLimits,
        native: Option<&NativeSqlProgram>,
        records: Option<&mut InputSession>,
    ) -> Result<BodyReport, BodyFailure> {
        if let Some(native) = native {
            native
                .validate_program(&self.program)
                .map_err(|d| BodyFailure {
                    cause: BodyError::Rpg(d),
                    completed: vec![],
                })?;
        }
        self.validate_body_status(frame, status_host)?;
        let program = self.program.clone();
        let mut completed = vec![];
        let mut dispatch = |instruction: &SqlInstruction, frame: &mut HostFrame| {
            completed.push(self.dispatch_body(instruction, frame, status_host)?);
            Ok(())
        };
        let result = match (native, records) {
            (Some(native), Some(records)) => {
                native.execute_with_records(frame, records, limits, &mut dispatch)
            }
            (None, Some(records)) => {
                program.execute_with_records(frame, records, limits, &mut dispatch)
            }
            (Some(native), None) => native.execute_with_limits(frame, limits, &mut dispatch),
            (None, None) => program.execute_with_limits(frame, limits, &mut dispatch),
        };
        match result {
            Ok(()) => Ok(BodyReport { completed }),
            Err(cause) => Err(BodyFailure { cause, completed }),
        }
    }
    fn validate_body_status(
        &self,
        frame: &HostFrame,
        status_host: Option<&str>,
    ) -> Result<(), BodyFailure> {
        if let Some(host) = status_host {
            self.program
                .validate_global_status_host(host)
                .map_err(|d| BodyFailure {
                    cause: BodyError::Rpg(d),
                    completed: vec![],
                })?;
            frame
                .validate_sqlstate_host(host)
                .map_err(|d| BodyFailure {
                    cause: BodyError::Rpg(d),
                    completed: vec![],
                })?;
            for instruction in &self.instructions {
                let targets = match instruction.kind() {
                    I::Statement(plan) => plan.targets(),
                    I::FetchCursor { output, .. } => output.targets(),
                    _ => &[],
                };
                if targets
                    .iter()
                    .any(|target| target.name.eq_ignore_ascii_case(host))
                {
                    return Err(BodyFailure {
                        cause: BodyError::Rpg(l400_rpg_frontend::Diagnostic {
                            line: instruction.line(),
                            column: instruction.column(),
                            message: "Explicit SQLSTATE host cannot also be an INTO data target"
                                .into(),
                        }),
                        completed: vec![],
                    });
                }
            }
        }
        Ok(())
    }
    fn dispatch_body(
        &mut self,
        instruction: &SqlInstruction,
        frame: &mut HostFrame,
        status_host: Option<&str>,
    ) -> Result<ExecutedInstruction, Failure> {
        let index = self
            .instructions
            .iter()
            .position(|s| s.line() == instruction.line() && s.column() == instruction.column())
            .ok_or_else(|| {
                local(
                    SqlState::ARGUMENT,
                    "Instruction is not part of this program binding",
                )
            })?;
        if let Some(host) = status_host {
            let targets = match instruction.kind() {
                I::Statement(p) => p.targets(),
                I::FetchCursor { output, .. } => output.targets(),
                _ => &[],
            };
            if targets.iter().any(|target| {
                frame.aliases(&target.name, host)
                    || target
                        .indicator
                        .as_ref()
                        .is_some_and(|n| frame.aliases(n, host))
            }) {
                return Err(Failure::new(
                    Some(SqlState::ARGUMENT),
                    Origin::HostBinding,
                    Effect::NotSent,
                    "SQL output aliases the explicit global SQLSTATE host",
                ));
            }
        }
        let result = self.dispatch(instruction, frame);
        let state = match &result {
            Ok(c) => c.sqlstate(),
            Err(e) => e.state,
        };
        if let (Some(host), Some(state)) = (status_host, state) {
            frame.set(host, state.as_str()).map_err(|d| {
                Failure::new(
                    Some(SqlState::DATA),
                    Origin::HostBinding,
                    Effect::Completed,
                    d.to_string(),
                )
            })?;
        }
        Ok(ExecutedInstruction {
            index,
            line: instruction.line(),
            column: instruction.column(),
            completion: result?,
        })
    }
    /// Explicit handoff of handles, e.g. before releasing this program binding.
    /// No CLOSE, COMMIT, ROLLBACK or database operation is added on extraction/Drop.
    pub fn into_cursors(self) -> BTreeMap<String, Cursor> {
        self.open
    }
}
fn local(state: SqlState, message: &str) -> Failure {
    Failure::new(Some(state), Origin::Session, Effect::NotSent, message)
}
