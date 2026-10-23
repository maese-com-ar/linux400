//! One explicit precompiled instruction per call. Never an RPG program executor.
use crate::{
    Completion, Cursor, Driver, Effect, Failure, Origin, Session, SqlState, Transaction,
    TransactionCompletion,
};
use l400_rpg_frontend::sql::{
    HostFrame, InstructionKind as I, SqlInstruction, SqlPlan, SqlProgram, TransactionControl as T,
};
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
/// Holds the name-to-handle mapping while borrowing the same physical session.
/// SQL instructions are in lexical order, not evaluated RPG control flow.
pub struct Embedded<'a, D> {
    session: &'a mut Session<D>,
    instructions: Vec<SqlInstruction>,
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
            declarations,
            open: BTreeMap::new(),
        }
    }
}
impl<D: Driver> Embedded<'_, D> {
    /// Caller chooses the instruction and handles SQLSTATE/error/02000. Does not
    /// advance a program counter, execute RPG assignments, branches, or retry.
    pub fn step(&mut self, index: usize, frame: &mut HostFrame) -> Result<StepCompletion, Failure> {
        self.prune();
        let result = self.step_inner(index, frame);
        self.prune();
        result.map_err(|mut e| {
            e.backend = Some(self.session.backend().into());
            e
        })
    }
    fn prune(&mut self) {
        self.open.retain(|_, c| self.session.has_cursor(c));
    }
    fn step_inner(
        &mut self,
        index: usize,
        frame: &mut HostFrame,
    ) -> Result<StepCompletion, Failure> {
        let instruction = self
            .instructions
            .get(index)
            .ok_or_else(|| local(SqlState::ARGUMENT, "Instruction index out of range"))?
            .clone();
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
    /// Explicit handoff of handles, e.g. before releasing this program binding.
    /// No CLOSE, COMMIT, ROLLBACK or database operation is added on extraction/Drop.
    pub fn into_cursors(self) -> BTreeMap<String, Cursor> {
        self.open
    }
}
fn local(state: SqlState, message: &str) -> Failure {
    Failure::new(Some(state), Origin::Session, Effect::NotSent, message)
}
