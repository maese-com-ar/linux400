//! Embedded SQL precompilation and host binding only. No database execution.
mod bind;
mod parse;
mod resource;
pub(crate) mod scan;
use crate::{
    Diagnostic, Execution, Program, Span, Statement, Type, fail, normalize, parser, runtime,
};
use l400_format_bindings::RecordBinding;
pub(crate) use resource::{compile, validate};
use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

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
    pub(crate) scope: Option<String>,
    pub(crate) indicator_scope: Option<String>,
    pub(crate) name_span: Span,
    pub(crate) indicator_span: Option<Span>,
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
    pub(crate) resource_span: Option<Span>,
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
    pub(crate) fn output_hosts(&self) -> Vec<&Host> {
        match &self.kind {
            InstructionKind::Statement(p) => p.targets.iter().collect(),
            InstructionKind::FetchCursor { output, .. } => output.targets.iter().collect(),
            _ => vec![],
        }
    }
    pub(crate) fn bind_scope(&mut self, name: &str, locals: &BTreeSet<String>) {
        let bind = |h: &mut Host| {
            if locals.contains(&h.name) {
                h.scope = Some(name.into());
            }
            if h.indicator.as_ref().is_some_and(|n| locals.contains(n)) {
                h.indicator_scope = Some(name.into());
            }
        };
        match &mut self.kind {
            InstructionKind::Statement(p) | InstructionKind::DeclareCursor { query: p, .. } => {
                for h in p.parameters.iter_mut().chain(&mut p.targets) {
                    bind(h);
                }
            }
            InstructionKind::FetchCursor { output, .. } => {
                for h in &mut output.targets {
                    bind(h);
                }
            }
            _ => (),
        }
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
    pub(crate) scope: Option<String>,
    pub(crate) locals: BTreeSet<String>,
    pub(crate) readonly: BTreeSet<String>,
    pub(crate) aliases: BTreeMap<String, Vec<String>>,
    pub(crate) lease: Option<Rc<Cell<bool>>>,
}
impl HostFrame {
    pub(crate) fn new(inner: Execution) -> Self {
        Self {
            inner,
            scope: None,
            locals: BTreeSet::new(),
            readonly: BTreeSet::new(),
            aliases: BTreeMap::new(),
            lease: None,
        }
    }
    pub fn aliases(&self, a: &str, b: &str) -> bool {
        a.eq_ignore_ascii_case(b)
            || self
                .aliases
                .get(&a.to_ascii_uppercase())
                .is_some_and(|names| names.iter().any(|n| n.eq_ignore_ascii_case(b)))
    }
    pub(crate) fn alias_root<'a>(&'a self, name: &'a str) -> &'a str {
        self.aliases
            .get(name)
            .and_then(|v| v.first())
            .map_or(name, String::as_str)
    }
    pub(crate) fn put_value(&mut self, name: &str, value: crate::Value) {
        if let Some(group) = self.aliases.get(name) {
            for alias in group {
                self.inner.values.insert(alias.clone(), value.clone());
            }
        } else {
            self.inner.values.insert(name.into(), value);
        }
    }
    pub(crate) fn check_host_scope(
        &self,
        name: &str,
        scope: Option<&str>,
    ) -> Result<(), Diagnostic> {
        let actual = self
            .locals
            .contains(name)
            .then_some(self.scope.as_deref())
            .flatten();
        if actual != scope || (scope.is_some() && !self.lease.as_ref().is_some_and(|l| l.get())) {
            return Err(fail(
                Span::START,
                "SQL host requires its active lexical procedure scope",
            ));
        }
        Ok(())
    }

    pub fn text(&self, name: &str) -> Result<String, Diagnostic> {
        self.inner.text(name)
    }
    pub fn set(&mut self, name: &str, text: &str) -> Result<(), Diagnostic> {
        let name = normalize(name).ok_or_else(|| fail(Span::START, "Invalid host name"))?;
        if self.readonly.contains(&name) {
            return Err(fail(Span::START, "Cannot modify a CONST SQL host"));
        }
        let s = self
            .inner
            .symbols
            .get(&name)
            .ok_or_else(|| fail(Span::START, "Unknown host variable"))?;
        let value = runtime::input(s.kind, text, s.span)?;
        self.put_value(&name, value);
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
impl<E> From<Diagnostic> for BodyError<E> {
    fn from(error: Diagnostic) -> Self {
        Self::Rpg(error)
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
/// dispatcher. Native emission is explicit; ordinary execution remains unavailable.
#[derive(Debug, Clone)]
pub struct SqlProgram {
    pub(crate) program: Program,
}
impl SqlProgram {
    pub fn debug_sites(&self) -> Vec<crate::debug::Site> {
        self.program.debug_sites()
    }
    /// One cooperative body invocation over an explicit SQL dispatcher. No
    /// driver is opened, no instruction replayed, and no cleanup SQL is added.
    pub fn debug_with<E>(
        &self,
        frame: &mut HostFrame,
        options: &crate::debug::Options,
        dispatch: impl FnMut(&SqlInstruction, &mut HostFrame) -> Result<(), E>,
        handler: impl FnMut(&crate::debug::Stop) -> crate::debug::Command,
    ) -> Result<crate::debug::SqlReport<E>, Diagnostic> {
        crate::debug::sql_session(&self.program, frame, None, options, dispatch, handler)
    }
    /// Records remain independent working data, outside SQL transaction control.
    pub fn debug_with_records<E>(
        &self,
        frame: &mut HostFrame,
        records: &mut crate::io::InputSession,
        options: &crate::debug::Options,
        dispatch: impl FnMut(&SqlInstruction, &mut HostFrame) -> Result<(), E>,
        handler: impl FnMut(&crate::debug::Stop) -> crate::debug::Command,
    ) -> Result<crate::debug::SqlReport<E>, Diagnostic> {
        let input = records.inputs_for(&self.program)?;
        crate::debug::sql_session(
            &self.program,
            frame,
            Some(input),
            options,
            dispatch,
            handler,
        )
    }
    /// Direct typed source occurrences only; no SQL/record dispatch or execution.
    pub fn cross_reference(&self) -> Result<crate::xref::Index, Diagnostic> {
        self.program.cross_reference()
    }
    /// Internal native-module compatibility descriptor, not a stable external ABI.
    pub fn native_contract(&self) -> String {
        format!("RPG-FREE1-NATIVE-SQL-1\n{:?}", self.program)
    }
    /// Emit compiled RPG control flow with explicit SQL dispatch; never executes SQL.
    pub fn emit_rust_module(&self) -> Result<String, Diagnostic> {
        crate::rust_backend::emit_sql(&self.program)
    }
    pub fn precompile(source: &str) -> Result<Self, Diagnostic> {
        let program = parser::parse_profile(source, true)?;
        if instructions(&program).is_empty() {
            return Err(fail(Span::START, "No EXEC SQL statements found"));
        }
        resource::validate(&program)?;
        Ok(Self { program })
    }
    /// Opt in to SQL and the existing in-memory record operations in one body.
    /// Records are caller-owned working data, outside the SQL transaction.
    pub fn precompile_with_records(source: &str) -> Result<Self, Diagnostic> {
        let program = parser::parse_sql_input(source)?;
        if program.files.is_empty() || instructions(&program).is_empty() {
            return Err(fail(
                Span::START,
                "Combined profile requires DCL-F and EXEC SQL",
            ));
        }
        resource::validate(&program)?;
        Ok(Self { program })
    }
    /// Validate every file/layout/site before running either RPG or SQL effects.
    pub fn bind_records(
        &self,
        files: Vec<crate::io::InputFile>,
    ) -> Result<crate::io::InputSession, Diagnostic> {
        if self.program.files.is_empty() {
            return Err(fail(
                Span::START,
                "SQL program has no declared record files",
            ));
        }
        crate::io::IoProgram {
            program: self.program.clone(),
        }
        .bind_inputs(files)
    }
    pub fn bind_file(
        &self,
        file: &str,
        structure: &str,
        binding: &RecordBinding,
        keys: &[&str],
    ) -> Result<crate::io::FileBinding, Diagnostic> {
        crate::io::IoProgram {
            program: self.program.clone(),
        }
        .bind_file(file, structure, binding, keys)
    }
    /// Explicit local/global record schema prototype; no SQL transaction coupling.
    pub fn bind_file_scoped(
        &self,
        file: &str,
        procedure: Option<&str>,
        structure: &str,
        binding: &RecordBinding,
        keys: &[&str],
    ) -> Result<crate::io::FileBinding, Diagnostic> {
        crate::io::IoProgram {
            program: self.program.clone(),
        }
        .bind_file_scoped(file, procedure, structure, binding, keys)
    }
    /// Explicit SQL dispatch and record data, with one shared execution budget.
    /// No transaction couples these records to a database driver.
    pub fn execute_with_records<E>(
        &self,
        frame: &mut HostFrame,
        records: &mut crate::io::InputSession,
        limits: crate::ExecutionLimits,
        mut dispatch: impl FnMut(&SqlInstruction, &mut HostFrame) -> Result<(), E>,
    ) -> Result<(), BodyError<E>> {
        let input = records.inputs_for(&self.program)?;
        runtime::execute_sql_records(&self.program, frame, limits, Some(input), &mut dispatch)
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
        Ok(HostFrame::new(Execution {
            symbols: self.program.symbols.clone(),
            values,
        }))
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
    /// Explicit diagnostic bindings stay global and may not be shadowed in a callee.
    pub fn validate_global_status_host(&self, name: &str) -> Result<(), Diagnostic> {
        let name = normalize(name).ok_or_else(|| fail(Span::START, "Invalid SQLSTATE binding"))?;
        if self
            .program
            .procedures
            .iter()
            .any(|p| p.locals.contains_key(&name))
        {
            return Err(fail(
                Span::START,
                "Global SQLSTATE binding must not be shadowed by a procedure local/parameter",
            ));
        }
        Ok(())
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
