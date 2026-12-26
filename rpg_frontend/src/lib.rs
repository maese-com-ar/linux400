//! Typed RPG free subset: in-memory evaluation and native Rust module emission.
//! No installed *PGM or service. File input uses an explicit in-process adapter.
mod c_backend;
pub mod cobol_records;
pub mod cobol_sql;
pub mod debug;
mod fixed;
pub mod io;
mod lexer;
pub mod native;
pub mod native_cobol;
#[path = "../../libl400/src/compiler/elf.rs"]
pub mod native_elf;
mod parser;
pub mod record_build;
mod record_c;
mod records;
pub mod report;
pub mod response;
pub mod response_build;
mod response_c;
mod runtime;
mod rust_backend;
pub mod service_client;
pub mod service_producer;
pub mod sql;
pub mod validation;
pub mod xref;

use l400_prtf::DecimalType;
pub use records::RecordAdapter;
use std::{collections::BTreeMap, fmt};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Span {
    pub line: usize,
    pub column: usize,
}
impl Span {
    pub const START: Self = Self { line: 1, column: 1 };
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub line: usize,
    pub column: usize,
    pub message: String,
}
impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "RPG line {}, column {}: {}",
            self.line, self.column, self.message
        )
    }
}
impl std::error::Error for Diagnostic {}
impl Diagnostic {
    /// A known-alias compiler observation understood by the existing PDM/SEU parser.
    /// The alias is caller-supplied data, never a path to resolve or object authority.
    pub fn compiler_output(&self, source_alias: &str) -> Option<String> {
        if source_alias.is_empty()
            || source_alias.len() > 4096
            || source_alias.chars().any(char::is_control)
            || !(1..=65537).contains(&self.line)
            || !(1..=65537).contains(&self.column)
        {
            return None;
        }
        let mut message = String::new();
        for c in self.message.chars() {
            let c = if c.is_control() { ' ' } else { c };
            if message.len() + c.len_utf8() > 2048 {
                break;
            }
            message.push(c);
        }
        Some(format!(
            "{source_alias}:{}:{}: error: {message}",
            self.line, self.column
        ))
    }
}
pub(crate) fn fail(span: Span, message: impl Into<String>) -> Diagnostic {
    Diagnostic {
        line: span.line,
        column: span.column,
        message: message.into(),
    }
}
pub(crate) fn normalize(name: &str) -> Option<String> {
    let mut parts = name.split('.');
    let first = parts.next()?;
    let valid = |s: &str| {
        !s.is_empty()
            && s.len() <= 32
            && s.as_bytes()[0].is_ascii_alphabetic()
            && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    };
    if !valid(first) || !parts.clone().all(valid) || parts.clone().count() > 1 {
        return None;
    }
    Some(name.to_ascii_uppercase())
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Type {
    Character(usize),
    Packed(DecimalType),
    Integer16,
    Indicator,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Class {
    Text,
    Number,
    Boolean,
}
impl Type {
    fn class(self) -> Class {
        match self {
            Self::Character(_) => Class::Text,
            Self::Packed(_) | Self::Integer16 => Class::Number,
            Self::Indicator => Class::Boolean,
        }
    }
}
#[derive(Debug, Clone)]
pub(crate) struct Symbol {
    kind: Type,
    span: Span,
    initial: Value,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Value {
    Text(String),
    Number(Number),
    Boolean(bool),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Number {
    coefficient: i128,
    scale: u32,
}
#[derive(Debug, Clone)]
pub(crate) struct Expr {
    kind: ExprKind,
    class: Class,
    span: Span,
    depth: usize,
}
#[derive(Debug, Clone)]
pub(crate) enum ExprKind {
    FileStatus {
        file: String,
        status: io::Status,
        file_span: Span,
    },
    Call {
        name: String,
        args: Vec<Expr>,
    },
    Literal(Value),
    Variable(String),
    Unary(&'static str, Box<Expr>),
    Binary(&'static str, Box<Expr>, Box<Expr>),
}
#[derive(Debug, Clone)]
pub(crate) enum Statement {
    Loop {
        condition: Expr,
        until: bool,
        body: Vec<Statement>,
        span: Span,
    },
    Call {
        name: String,
        args: Vec<Expr>,
        target: Option<String>,
        span: Span,
    },
    Leave(Span),
    Iterate(Span),
    Return {
        value: Option<Expr>,
        span: Span,
    },
    Sql(sql::SqlInstruction),
    Input(io::InputOperation),
    Assign {
        name: String,
        op: &'static str,
        value: Expr,
        span: Span,
    },
    If {
        condition: Expr,
        yes: Vec<Statement>,
        no: Vec<Statement>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Passing {
    Value,
    Reference,
    Const,
}
#[derive(Clone)]
pub(crate) struct Procedure {
    external: bool,
    name: String,
    body: Vec<Statement>,
    span: Span,
    parameters: Vec<String>,
    modes: BTreeMap<String, Passing>,
    locals: BTreeMap<String, Symbol>,
    structures: BTreeMap<String, Span>,
    result: Option<Type>,
}
// SQL/I/O native contracts already contain Program's debug representation.
// Preserve the exact pre-import representation for internal procedures.
impl std::fmt::Debug for Procedure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut d = f.debug_struct("Procedure");
        if self.external {
            d.field("external", &true);
        }
        d.field("name", &self.name)
            .field("body", &self.body)
            .field("span", &self.span)
            .field("parameters", &self.parameters)
            .field("modes", &self.modes)
            .field("locals", &self.locals)
            .field("structures", &self.structures)
            .field("result", &self.result)
            .finish()
    }
}
/// Local interpreter budget, shared by the main body, loops and all calls.
#[derive(Debug, Clone, Copy)]
pub struct ExecutionLimits {
    pub steps: u64,
    pub call_depth: usize,
}
impl Default for ExecutionLimits {
    fn default() -> Self {
        Self {
            steps: 100_000,
            call_depth: 32,
        }
    }
}
#[derive(Debug, Clone)]
pub struct Program {
    files: BTreeMap<String, io::FileDeclaration>,
    symbols: BTreeMap<String, Symbol>,
    structures: BTreeMap<String, Span>,
    body: Vec<Statement>,
    procedures: Vec<Procedure>,
}
impl Program {
    pub fn compile(source: &str) -> Result<Self, Diagnostic> {
        parser::parse(source)
    }
    pub fn variables(&self) -> Vec<String> {
        self.symbols.keys().cloned().collect()
    }
    /// Compile the RPG-COLUMN1 standalone D, fixed C and column-limited free subset.
    /// Diagnostics and emitted native sites retain physical source coordinates.
    pub fn compile_fixed(source: &str) -> Result<Self, Diagnostic> {
        parser::parse_fixed(source)
    }
    /// Each execution starts with fresh initialized values and preserves inputs.
    pub fn execute(&self, inputs: &BTreeMap<String, String>) -> Result<Execution, Diagnostic> {
        runtime::execute(self, inputs, ExecutionLimits::default())
    }
    pub fn execute_with_limits(
        &self,
        inputs: &BTreeMap<String, String>,
        limits: ExecutionLimits,
    ) -> Result<Execution, Diagnostic> {
        runtime::execute(self, inputs, limits)
    }
    /// Emit a Rust module with native control flow, typed locals and record bindings.
    /// Compile the module with this exact crate version; this does not install a *PGM.
    pub fn emit_rust_module(&self) -> Result<String, Diagnostic> {
        rust_backend::emit(self)
    }
    /// Explicit borrowed-imports-v1 producer, without external prototypes.
    /// For DCL-PR use service_producer::BorrowedProgram's separate parser profile.
    pub fn emit_borrowed_service_module(&self, exports: &[&str]) -> Result<String, Diagnostic> {
        rust_backend::emit_borrowed_service(self, exports)
    }
    /// Emit explicit native procedure exports with private resident globals.
    /// Each reference parameter uses an independent value-result snapshot.
    pub fn emit_service_module(&self, exports: &[&str]) -> Result<String, Diagnostic> {
        rust_backend::emit_service(self, exports)
    }
    /// The exact typed exports of the explicit procedure-only service profile.
    pub fn service_signatures(
        &self,
        exports: &[&str],
    ) -> Result<Vec<native::service::Signature>, Diagnostic> {
        self.emit_service_module(exports)?;
        Ok(exports
            .iter()
            .map(|n| {
                let name = normalize(n).expect("validated export");
                crate::service_client::signature(
                    self.procedures
                        .iter()
                        .find(|p| p.name == name)
                        .expect("validated procedure"),
                )
            })
            .collect())
    }
    /// Generate a C11 argument contract for this exact variable layout.
    pub fn c_header(&self, prefix: &str) -> Result<String, Diagnostic> {
        c_backend::header(self, prefix)
    }
    /// Emit the native Rust module and its exported C entry point.
    pub fn emit_c_module(&self, prefix: &str) -> Result<String, Diagnostic> {
        c_backend::module(self, prefix)
    }
    /// Emit an unlinked native program entry using explicit text bindings and
    /// existing Linux/400 FFI declarations. Does not register or execute a program.
    pub fn emit_entry_module(
        &self,
        prefix: &str,
        parameters: &[&str],
        results: &[&str],
    ) -> Result<String, Diagnostic> {
        native::entry::emit(self, prefix, parameters, results)
    }
    /// Link the same entry to the actual l400 crate, whose metadata/signatures
    /// Rustc must verify. This does not execute or install the generated program.
    pub fn emit_linked_entry_module(
        &self,
        prefix: &str,
        parameters: &[&str],
        results: &[&str],
    ) -> Result<String, Diagnostic> {
        native::entry::emit_linked(self, prefix, parameters, results)
    }
}
#[derive(Debug, Clone)]
pub struct Execution {
    symbols: BTreeMap<String, Symbol>,
    values: BTreeMap<String, Value>,
}
impl Execution {
    pub fn text(&self, name: &str) -> Result<String, Diagnostic> {
        let name = normalize(name).ok_or_else(|| fail(Span::START, "Invalid variable name"))?;
        let symbol = self
            .symbols
            .get(&name)
            .ok_or_else(|| fail(Span::START, format!("Unknown variable {name}")))?;
        runtime::text(symbol.kind, &self.values[&name], symbol.span)
    }
    pub fn indicator(&self, name: &str) -> Result<bool, Diagnostic> {
        let name = normalize(name).ok_or_else(|| fail(Span::START, "Invalid indicator name"))?;
        match self.values.get(&name) {
            Some(Value::Boolean(value)) => Ok(*value),
            _ => Err(fail(Span::START, "Expected a declared indicator")),
        }
    }
}

/// Explicit generic native DCL-F application production and bindings.
pub mod record_program;
