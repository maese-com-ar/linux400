//! Declared cursor names over a caller-owned typed port, without another Session.
//! Both the retained Session and a checked service resource port use this engine.
use crate::*;
use l400_rpg_frontend::sql::{
    InstructionKind as I, RowBinding, SqlInstruction, SqlProgram, TransactionControl as T,
};

pub trait ProgramPort {
    fn statement(&mut self, plan: &SqlPlan, frame: &mut HostFrame) -> Result<Completion, Failure>;
    fn control(&mut self, op: Transaction) -> Result<TransactionCompletion, Failure>;
    fn open(&mut self, plan: &SqlPlan, frame: &HostFrame) -> Result<Cursor, Failure>;
    fn fetch(
        &mut self,
        cursor: &Cursor,
        output: &RowBinding,
        frame: &mut HostFrame,
    ) -> Result<Completion, Failure>;
    fn close(&mut self, cursor: &Cursor) -> Result<Completion, Failure>;
    fn owns(&mut self, cursor: &Cursor) -> Result<bool, Failure>;
}
impl<D: Driver> ProgramPort for Session<D> {
    fn statement(&mut self, p: &SqlPlan, f: &mut HostFrame) -> Result<Completion, Failure> {
        self.run(p, f)
    }
    fn control(&mut self, o: Transaction) -> Result<TransactionCompletion, Failure> {
        self.transaction(o)
    }
    fn open(&mut self, p: &SqlPlan, f: &HostFrame) -> Result<Cursor, Failure> {
        self.open_cursor(p, f)
    }
    fn fetch(
        &mut self,
        c: &Cursor,
        o: &RowBinding,
        f: &mut HostFrame,
    ) -> Result<Completion, Failure> {
        self.fetch_next_into(c, o, f)
    }
    fn close(&mut self, c: &Cursor) -> Result<Completion, Failure> {
        self.close_cursor(c)
    }
    fn owns(&mut self, c: &Cursor) -> Result<bool, Failure> {
        Ok(self.has_cursor(c))
    }
}
fn local(message: &str) -> Failure {
    Failure::new(
        Some(SqlState::CURSOR),
        Origin::Session,
        Effect::NotSent,
        message,
    )
}
/// Lexical names own opaque handles; returning or dropping this map performs no
/// SQL. Keep it with the job/version, or explicitly hand retained aliases back.
pub struct ProgramBinding {
    instructions: Vec<SqlInstruction>,
    declarations: BTreeMap<String, SqlPlan>,
    open: BTreeMap<String, Cursor>,
}
impl ProgramBinding {
    pub fn new(program: &SqlProgram) -> Self {
        let instructions: Vec<_> = program.instructions().into_iter().cloned().collect();
        let declarations = instructions
            .iter()
            .filter_map(|i| match i.kind() {
                I::DeclareCursor { name, query } => Some((name.clone(), query.clone())),
                _ => None,
            })
            .collect();
        Self {
            instructions,
            declarations,
            open: BTreeMap::new(),
        }
    }
    pub fn open_cursors(&self) -> &BTreeMap<String, Cursor> {
        &self.open
    }
    fn prune(&mut self, port: &mut impl ProgramPort) -> Result<(), Failure> {
        let mut ended = vec![];
        for (name, cursor) in &self.open {
            if !port.owns(cursor)? {
                ended.push(name.clone());
            }
        }
        for name in ended {
            self.open.remove(&name);
        }
        Ok(())
    }
    pub fn step(
        &mut self,
        port: &mut impl ProgramPort,
        index: usize,
        frame: &mut HostFrame,
    ) -> Result<StepCompletion, Failure> {
        let instruction = self.instructions.get(index).cloned().ok_or_else(|| {
            Failure::new(
                Some(SqlState::ARGUMENT),
                Origin::HostBinding,
                Effect::NotSent,
                "Instruction index out of range",
            )
        })?;
        self.prune(port)?;
        let mut staged = frame.clone();
        let result = dispatch(
            &self.declarations,
            &mut self.open,
            port,
            &instruction,
            &mut staged,
        );
        let end = self.prune(port);
        match result {
            Err(e) => Err(e),
            Ok(value) => end.map(|_| {
                *frame = staged;
                value
            }),
        }
    }
}

pub(crate) fn dispatch(
    declarations: &BTreeMap<String, SqlPlan>,
    open: &mut BTreeMap<String, Cursor>,
    port: &mut impl ProgramPort,
    instruction: &SqlInstruction,
    frame: &mut HostFrame,
) -> Result<StepCompletion, Failure> {
    match instruction.kind() {
        I::Statement(plan) => port.statement(plan, frame).map(StepCompletion::Statement),
        I::DeclareCursor { name, .. } => Ok(StepCompletion::Declared { name: name.clone() }),
        I::Transaction(op) => port
            .control(match op {
                T::Begin => Transaction::Begin,
                T::Commit => Transaction::Commit,
                T::Rollback => Transaction::Rollback,
            })
            .map(StepCompletion::Transaction),
        I::OpenCursor { name } => {
            if open.contains_key(name) {
                return Err(local(
                    "Cursor is already open; CLOSE or transaction end must be explicit",
                ));
            }
            let plan = declarations
                .get(name)
                .ok_or_else(|| local("Cursor declaration unavailable"))?;
            let cursor = port.open(plan, frame)?;
            open.insert(name.clone(), cursor);
            Ok(StepCompletion::Opened { name: name.clone() })
        }
        I::FetchCursor { name, output } => {
            let cursor = open
                .get(name)
                .ok_or_else(|| local("Cursor is not open in this program binding"))?;
            port.fetch(cursor, output, frame)
                .map(StepCompletion::Fetched)
        }
        I::CloseCursor { name } => {
            let cursor = open
                .get(name)
                .ok_or_else(|| local("Cursor is not open in this program binding"))?;
            let completion = port.close(cursor)?;
            open.remove(name);
            Ok(StepCompletion::Closed(completion))
        }
    }
}
