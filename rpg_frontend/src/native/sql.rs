//! Compiled RPG entry and lexical cell bridge to an explicit SQL dispatcher.
//! Uses precompiled metadata; never parses source or evaluates an AST body.
use super::{Decimal, IoKey, Var};
use crate::{
    Diagnostic, ExecutionLimits, Span, Value, fail,
    io::{InputOperation, InputSession, RecordFiles, Status},
    runtime,
    sql::{BodyError, HostFrame, SqlInstruction, SqlProgram},
};
use std::{collections::BTreeMap, rc::Rc};

#[derive(Clone)]
enum Cell {
    Character(Var<String>),
    Decimal(Var<Decimal>),
    Indicator(Var<bool>),
}
#[derive(Clone)]
pub struct SqlBinding {
    name: String,
    cell: Cell,
}
impl SqlBinding {
    pub fn character(name: &str, value: &Var<String>) -> Self {
        Self {
            name: name.into(),
            cell: Cell::Character(value.clone()),
        }
    }
    pub fn decimal(name: &str, value: &Var<Decimal>) -> Self {
        Self {
            name: name.into(),
            cell: Cell::Decimal(value.clone()),
        }
    }
    pub fn indicator(name: &str, value: &Var<bool>) -> Self {
        Self {
            name: name.into(),
            cell: Cell::Indicator(value.clone()),
        }
    }
    pub(crate) fn name(&self) -> &str {
        &self.name
    }
    pub(crate) fn value(&self) -> Value {
        match &self.cell {
            Cell::Character(v) => Value::Text(v.get()),
            Cell::Decimal(v) => Value::Number(v.get().0),
            Cell::Indicator(v) => Value::Boolean(v.get()),
        }
    }
    pub(crate) fn put(&self, value: Value) {
        match (&self.cell, value) {
            (Cell::Character(v), Value::Text(x)) => v.put(x),
            (Cell::Decimal(v), Value::Number(x)) => v.put(Decimal(x)),
            (Cell::Indicator(v), Value::Boolean(x)) => v.put(x),
            _ => unreachable!("SQL binding validates native cell classes before dispatch"),
        }
    }
    pub(crate) fn id(&self) -> (u8, usize) {
        match &self.cell {
            Cell::Character(v) => (0, Rc::as_ptr(&v.0) as usize),
            Cell::Decimal(v) => (1, Rc::as_ptr(&v.0) as usize),
            Cell::Indicator(v) => (2, Rc::as_ptr(&v.0) as usize),
        }
    }
}

pub type SqlEntry = fn(&mut SqlContext<'_>, ExecutionLimits) -> Result<(), BodyError<()>>;
type Dispatch<'a> = dyn FnMut(&SqlInstruction, &mut HostFrame) -> Result<(), ()> + 'a;

#[derive(Clone)]
pub struct NativeSqlProgram {
    metadata: SqlProgram,
    contract: String,
    entry: SqlEntry,
}
impl NativeSqlProgram {
    /// Link an entry to the exact typed program used when generating its module.
    pub fn new(metadata: &SqlProgram, expected: &str, entry: SqlEntry) -> Result<Self, Diagnostic> {
        let contract = metadata.native_contract();
        if contract != expected {
            return Err(fail(
                Span::START,
                "Native SQL module differs from its precompiled program; rebuild required",
            ));
        }
        Ok(Self {
            metadata: metadata.clone(),
            contract,
            entry,
        })
    }
    pub fn validate_program(&self, program: &SqlProgram) -> Result<(), Diagnostic> {
        if self.contract != program.native_contract() {
            return Err(fail(
                Span::START,
                "Native SQL entry and session program differ",
            ));
        }
        Ok(())
    }
    pub fn host_frame(&self, inputs: &BTreeMap<String, String>) -> Result<HostFrame, Diagnostic> {
        self.metadata.host_frame(inputs)
    }
    pub fn execute_with<E>(
        &self,
        frame: &mut HostFrame,
        dispatch: impl FnMut(&SqlInstruction, &mut HostFrame) -> Result<(), E>,
    ) -> Result<(), BodyError<E>> {
        self.execute_with_limits(frame, ExecutionLimits::default(), dispatch)
    }
    pub fn execute_with_limits<E>(
        &self,
        frame: &mut HostFrame,
        limits: ExecutionLimits,
        dispatch: impl FnMut(&SqlInstruction, &mut HostFrame) -> Result<(), E>,
    ) -> Result<(), BodyError<E>> {
        self.execute_inner(frame, limits, None, dispatch)
    }
    /// Run against explicit in-memory records and SQL dispatch; no shared commit.
    pub fn execute_with_records<E>(
        &self,
        frame: &mut HostFrame,
        records: &mut InputSession,
        limits: ExecutionLimits,
        dispatch: impl FnMut(&SqlInstruction, &mut HostFrame) -> Result<(), E>,
    ) -> Result<(), BodyError<E>> {
        let files = records.inputs_for(&self.metadata.program)?;
        self.execute_inner(frame, limits, Some(files), dispatch)
    }
    pub(crate) fn execute_borrowed<E>(
        &self,
        frame: &mut HostFrame,
        files: &mut dyn RecordFiles,
        limits: ExecutionLimits,
        dispatch: impl FnMut(&SqlInstruction, &mut HostFrame) -> Result<(), E>,
    ) -> Result<(), BodyError<E>> {
        self.execute_inner(frame, limits, Some(files), dispatch)
    }
    fn execute_inner<E>(
        &self,
        frame: &mut HostFrame,
        limits: ExecutionLimits,
        mut files: Option<&mut dyn RecordFiles>,
        mut dispatch: impl FnMut(&SqlInstruction, &mut HostFrame) -> Result<(), E>,
    ) -> Result<(), BodyError<E>> {
        if !self.metadata.program.files.is_empty() && files.is_none() {
            return Err(fail(
                Span::START,
                "SQL record body requires explicitly bound records",
            )
            .into());
        }
        runtime::validate_frame(&self.metadata.program, frame)?;
        runtime::Budget::new(limits)?;
        // The generated function has one object-safe callback signature. Retain
        // the caller's original error separately, without boxing/replacing it.
        let mut error = None;
        let result = {
            let mut adapter = |i: &SqlInstruction, f: &mut HostFrame| {
                dispatch(i, f).map_err(|e| {
                    error = Some(e);
                })
            };
            let mut context = SqlContext {
                program: &self.metadata,
                instructions: self.metadata.instructions().into_iter().cloned().collect(),
                frame,
                records: crate::io::instructions(&self.metadata.program)
                    .into_iter()
                    .cloned()
                    .collect(),
                files: files.as_mut().map(|f| &mut **f as &mut dyn RecordFiles),
                dispatch: &mut adapter,
            };
            (self.entry)(&mut context, limits)
        };
        match result {
            Ok(()) => Ok(()),
            Err(BodyError::Rpg(e)) => Err(BodyError::Rpg(e)),
            Err(BodyError::Sql { line, column, .. }) => match error {
                Some(error) => Err(BodyError::Sql {
                    line,
                    column,
                    error,
                }),
                None => Err(BodyError::Rpg(fail(
                    Span { line, column },
                    "Native SQL entry reported an error without a failed dispatch",
                ))),
            },
        }
    }
}

pub struct SqlContext<'a> {
    program: &'a SqlProgram,
    instructions: Vec<SqlInstruction>,
    records: Vec<InputOperation>,
    files: Option<&'a mut dyn RecordFiles>,
    frame: &'a mut HostFrame,
    dispatch: &'a mut Dispatch<'a>,
}
impl SqlContext<'_> {
    pub fn character(&self, name: &str) -> Result<String, Diagnostic> {
        match self.frame.inner.values.get(name) {
            Some(Value::Text(v)) => Ok(v.clone()),
            _ => Err(fail(Span::START, "Native SQL global CHAR not found")),
        }
    }
    pub fn decimal(&self, name: &str) -> Result<Decimal, Diagnostic> {
        match self.frame.inner.values.get(name) {
            Some(Value::Number(v)) => Ok(Decimal(*v)),
            _ => Err(fail(Span::START, "Native SQL global number not found")),
        }
    }
    pub fn indicator(&self, name: &str) -> Result<bool, Diagnostic> {
        match self.frame.inner.values.get(name) {
            Some(Value::Boolean(v)) => Ok(*v),
            _ => Err(fail(Span::START, "Native SQL global IND not found")),
        }
    }
    pub fn status(&self, file: &str, status: Status) -> Result<bool, Diagnostic> {
        if !self.program.program.files.contains_key(file) {
            return Err(fail(
                Span::START,
                "Native SQL record status file is not declared",
            ));
        }
        let files = self
            .files
            .as_ref()
            .ok_or_else(|| fail(Span::START, "SQL records are not bound"))?;
        Ok(files.status(file, status))
    }
    pub fn scope(
        &self,
        name: Option<&str>,
        bindings: &[SqlBinding],
    ) -> Result<SqlScope, Diagnostic> {
        runtime::Scope::native(&self.program.program, name, bindings).map(SqlScope)
    }
    /// Flush globals even after a body error; no rollback or resource operation.
    pub fn write_globals(&mut self, bindings: &[SqlBinding]) -> Result<(), Diagnostic> {
        let scope = runtime::Scope::native(&self.program.program, None, bindings)?;
        self.frame.inner.values = scope.global_values(&self.program.program, self.frame);
        Ok(())
    }
}
pub struct SqlScope(runtime::Scope);
impl SqlScope {
    pub fn operate(
        &mut self,
        context: &mut SqlContext<'_>,
        index: usize,
        keys: &[IoKey],
    ) -> Result<(), BodyError<()>> {
        let instruction = context.records.get(index).ok_or_else(|| {
            fail(
                Span::START,
                "Native SQL record instruction index out of range",
            )
        })?;
        let files = context
            .files
            .as_mut()
            .ok_or_else(|| fail(instruction.span, "SQL records are not bound"))?;
        super::io::operate(
            &mut self.0,
            &context.program.program,
            context.frame,
            &mut **files,
            instruction,
            keys,
        )?;
        Ok(())
    }
    pub fn dispatch(
        &mut self,
        context: &mut SqlContext<'_>,
        index: usize,
    ) -> Result<(), BodyError<()>> {
        let instruction = context
            .instructions
            .get(index)
            .ok_or_else(|| fail(Span::START, "Native SQL instruction index out of range"))?;
        runtime::dispatch_sql(
            &context.program.program,
            context.frame,
            &mut self.0,
            instruction,
            &mut |i, f| (context.dispatch)(i, f),
        )
    }
}
