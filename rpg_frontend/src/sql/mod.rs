//! Embedded SQL precompilation and host binding only. No database execution.
mod bind;
mod parse;
mod resource;
pub(crate) mod scan;
use crate::{
    Diagnostic, Execution, Program, Span, Statement, Type, fail, normalize, parser, runtime,
};
use l400_format_bindings::RecordBinding;
pub(crate) use resource::compile;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostType {
    Character(usize),
    Decimal { precision: u32, scale: u32 },
    SmallInt,
    Boolean,
}
impl HostType {
    pub(crate) fn of(t: Type) -> Self {
        match t {
            Type::Character(n) => Self::Character(n),
            Type::Packed(d) => Self::Decimal {
                precision: d.precision(),
                scale: d.scale(),
            },
            Type::Integer16 => Self::SmallInt,
            Type::Indicator => Self::Boolean,
        }
    }
    pub(crate) fn cast(self, number: usize) -> String {
        let text = format!("(${number}::text)");
        match self {
            Self::Character(_) => text,
            Self::Decimal { .. } => format!("{text}::numeric"),
            Self::SmallInt => format!("{text}::smallint"),
            Self::Boolean => format!("{text}::boolean"),
        }
    }
}
#[derive(Debug, Clone)]
pub struct Host {
    pub name: String,
    pub kind: HostType,
    pub indicator: Option<String>,
    at: Span,
    native: Type,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    SelectInto,
    /// SELECT in a DECLARE CURSOR, without output hosts until FETCH.
    CursorSelect,
    Insert,
    Update,
    Delete,
}
/// Compile-time output host schema for one FETCH; no database access.
#[derive(Debug, Clone)]
pub struct RowBinding {
    targets: Vec<Host>,
    at: Span,
}
impl RowBinding {
    pub fn targets(&self) -> &[Host] {
        &self.targets
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransactionControl {
    Begin,
    Commit,
    Rollback,
}
#[derive(Debug, Clone)]
pub enum InstructionKind {
    Statement(SqlPlan),
    DeclareCursor { name: String, query: SqlPlan },
    OpenCursor { name: String },
    FetchCursor { name: String, output: RowBinding },
    CloseCursor { name: String },
    Transaction(TransactionControl),
}
#[derive(Debug, Clone)]
pub struct SqlInstruction {
    kind: InstructionKind,
    at: Span,
}
impl SqlInstruction {
    pub fn kind(&self) -> &InstructionKind {
        &self.kind
    }
    pub fn line(&self) -> usize {
        self.at.line
    }
    pub fn column(&self) -> usize {
        self.at.column
    }
    pub(crate) fn span(&self) -> Span {
        self.at
    }
}
#[derive(Debug, Clone)]
pub struct SqlPlan {
    query: String,
    parts: Vec<QueryPart>,
    mode: Mode,
    parameters: Vec<Host>,
    targets: Vec<Host>,
    at: Span,
}
impl SqlPlan {
    pub fn query(&self) -> &str {
        &self.query
    }
    pub fn mode(&self) -> Mode {
        self.mode
    }
    pub fn parameters(&self) -> &[Host] {
        &self.parameters
    }
    pub fn targets(&self) -> &[Host] {
        &self.targets
    }
    pub fn line(&self) -> usize {
        self.at.line
    }
    pub fn column(&self) -> usize {
        self.at.column
    }
    /// Retarget this real SELECT query to a FETCH host schema. This does not
    /// execute the query, rebind its parameters or construct synthetic SQL.
    pub fn for_fetch(&self, output: &RowBinding) -> Result<Self, Diagnostic> {
        if !matches!(self.mode, Mode::SelectInto | Mode::CursorSelect) {
            return Err(fail(output.at, "FETCH requires a SELECT cursor query"));
        }
        let mut plan = self.clone();
        plan.mode = Mode::SelectInto;
        plan.targets = output.targets.clone();
        plan.at = output.at;
        Ok(plan)
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parameter {
    pub host: String,
    pub kind: HostType,
    pub text: Option<String>,
}
#[derive(Debug, Clone)]
pub struct BoundStatement {
    /// PostgreSQL preview retained for compatibility; sessions render `parts`.
    pub query: String,
    pub parameters: Vec<Parameter>,
    parts: Vec<QueryPart>,
}
/// SQL source fragments and host slots; contains no backend placeholder syntax.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueryPart {
    Text(String),
    Parameter(usize),
}
impl BoundStatement {
    pub fn parts(&self) -> &[QueryPart] {
        &self.parts
    }
}
/// A typed initialized host snapshot. It does not run any RPG/SQL statements.
#[derive(Debug, Clone)]
pub struct HostFrame {
    pub(crate) inner: Execution,
}
impl HostFrame {
    pub fn text(&self, name: &str) -> Result<String, Diagnostic> {
        self.inner.text(name)
    }
    pub fn set(&mut self, name: &str, text: &str) -> Result<(), Diagnostic> {
        let name = normalize(name).ok_or_else(|| fail(Span::START, "Invalid host name"))?;
        let s = self
            .inner
            .symbols
            .get(&name)
            .ok_or_else(|| fail(Span::START, "Unknown host variable"))?;
        let value = runtime::input(s.kind, text, s.span)?;
        self.inner.values.insert(name, value);
        Ok(())
    }
    /// Validate an explicit diagnostic output binding; never creates a variable.
    pub fn validate_sqlstate_host(&self, name: &str) -> Result<(), Diagnostic> {
        let name =
            normalize(name).ok_or_else(|| fail(Span::START, "Invalid SQLSTATE host name"))?;
        if !self
            .inner
            .symbols
            .get(&name)
            .is_some_and(|s| s.kind == Type::Character(5))
        {
            return Err(fail(
                Span::START,
                "Explicit SQLSTATE host requires a declared CHAR(5)",
            ));
        }
        Ok(())
    }
    pub fn encode_record(&self, adapter: &crate::RecordAdapter) -> Result<Vec<u8>, Diagnostic> {
        self.inner.encode_record(adapter)
    }
}
/// Body execution stops at the first local or dispatched SQL error. The caller
/// retains its frame; no transaction, retry or rollback is added by this layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BodyError<E> {
    Rpg(Diagnostic),
    Sql {
        line: usize,
        column: usize,
        error: E,
    },
}
impl<E: std::fmt::Display> std::fmt::Display for BodyError<E> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Rpg(e) => e.fmt(f),
            Self::Sql {
                line,
                column,
                error,
            } => write!(f, "RPG SQL line {line}, column {column}: {error}"),
        }
    }
}
impl<E: std::error::Error + 'static> std::error::Error for BodyError<E> {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Rpg(e) => Some(e),
            Self::Sql { error, .. } => Some(error),
        }
    }
}
/// Parsed SQL and host declarations. Body execution requires an explicit SQL
/// dispatcher; native SQL emission and ordinary execution remain unavailable.
#[derive(Debug, Clone)]
pub struct SqlProgram {
    program: Program,
}
impl SqlProgram {
    pub fn precompile(source: &str) -> Result<Self, Diagnostic> {
        let program = parser::parse_profile(source, true)?;
        if instructions(&program).is_empty() {
            return Err(fail(Span::START, "No EXEC SQL statements found"));
        }
        resource::validate(&program)?;
        Ok(Self { program })
    }
    /// Direct SELECT INTO/DML plans only; declarations and resource commands
    /// are exposed by instructions(), never mistaken for standalone data SQL.
    pub fn statements(&self) -> Vec<&SqlPlan> {
        self.instructions()
            .into_iter()
            .filter_map(|s| match s.kind() {
                InstructionKind::Statement(p) => Some(p),
                _ => None,
            })
            .collect()
    }
    /// Lexical order, including branches: not an executable RPG control flow.
    pub fn instructions(&self) -> Vec<&SqlInstruction> {
        instructions(&self.program)
    }

    pub fn host_frame(&self, inputs: &BTreeMap<String, String>) -> Result<HostFrame, Diagnostic> {
        let values = runtime::initialize(&self.program, inputs)?;
        Ok(HostFrame {
            inner: Execution {
                symbols: self.program.symbols.clone(),
                values,
            },
        })
    }
    /// Execute the entire supported RPG body with an explicit dispatcher for
    /// every SQL instruction reached by its control flow. Does not open a driver
    /// or handle SQL errors automatically. Frame schema is checked before effects.
    pub fn execute_with<E>(
        &self,
        frame: &mut HostFrame,
        mut dispatch: impl FnMut(&SqlInstruction, &mut HostFrame) -> Result<(), E>,
    ) -> Result<(), BodyError<E>> {
        crate::runtime::execute_sql(
            &self.program,
            frame,
            crate::ExecutionLimits::default(),
            &mut dispatch,
        )
    }
    pub fn execute_with_limits<E>(
        &self,
        frame: &mut HostFrame,
        limits: crate::ExecutionLimits,
        mut dispatch: impl FnMut(&SqlInstruction, &mut HostFrame) -> Result<(), E>,
    ) -> Result<(), BodyError<E>> {
        crate::runtime::execute_sql(&self.program, frame, limits, &mut dispatch)
    }
    pub fn bind_record(
        &self,
        structure: &str,
        binding: &RecordBinding,
    ) -> Result<crate::RecordAdapter, Diagnostic> {
        self.program.bind_record(structure, binding)
    }
}
pub(crate) fn instructions(program: &Program) -> Vec<&SqlInstruction> {
    fn walk<'a>(body: &'a [Statement], out: &mut Vec<&'a SqlInstruction>) {
        for s in body {
            match s {
                Statement::Sql(p) => out.push(p),
                Statement::Loop { body, .. } => walk(body, out),
                Statement::If { yes, no, .. } => {
                    walk(yes, out);
                    walk(no, out);
                }
                _ => {}
            }
        }
    }
    let mut out = vec![];
    walk(&program.body, &mut out);
    for procedure in &program.procedures {
        walk(&procedure.body, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resource_only_and_nested_sql_are_rejected_before_any_rpg_body_execution() {
        for body in [
            "exec sql commit;",
            "exec sql begin;",
            "exec sql declare c cursor for select 1;",
            "if N=0; exec sql rollback; endif;",
            "dow *off; exec sql begin; enddo;",
            "dcl-proc Unused; exec sql rollback; end-proc;",
        ] {
            let p = SqlProgram::precompile(&format!("**free\ndcl-s N int(5);\nN=99999;\n{body}"))
                .unwrap();
            assert!(
                p.program
                    .execute(&BTreeMap::new())
                    .unwrap_err()
                    .message
                    .contains("SQL execution is not connected")
            );
            assert!(p.program.emit_rust_module().is_err());
            assert!(p.program.emit_c_module("example").is_err());
        }
    }
    #[test]
    fn executable_backends_reject_embedded_plans_before_running_any_body() {
        let p = SqlProgram::precompile(
            "**free\ndcl-s N packed(2:0);\nN=999;\nexec sql select 1 into :N;",
        )
        .unwrap();
        let error = p.program.execute(&BTreeMap::new()).unwrap_err();
        assert!(error.message.contains("SQL execution is not connected"));
        assert!(p.program.emit_rust_module().is_err());
        assert!(p.program.emit_c_module("example").is_err());
    }
}
