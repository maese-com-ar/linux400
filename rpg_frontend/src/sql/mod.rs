//! Embedded SQL precompilation and host binding only. No database execution.
mod bind;
mod parse;
pub(crate) mod scan;
use crate::{
    Diagnostic, Execution, Program, Span, Statement, Type, fail, normalize, parser, runtime,
};
use l400_format_bindings::RecordBinding;
pub(crate) use parse::compile;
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
    Insert,
    Update,
    Delete,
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
    pub(crate) fn span(&self) -> Span {
        self.at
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
    inner: Execution,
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
    pub fn encode_record(&self, adapter: &crate::RecordAdapter) -> Result<Vec<u8>, Diagnostic> {
        self.inner.encode_record(adapter)
    }
}
/// Parsed SQL plans and host declarations; intentionally no execute/native API.
#[derive(Debug, Clone)]
pub struct SqlProgram {
    program: Program,
}
impl SqlProgram {
    pub fn precompile(source: &str) -> Result<Self, Diagnostic> {
        let program = parser::parse_profile(source, true)?;
        if plans(&program).is_empty() {
            return Err(fail(Span::START, "No EXEC SQL statements found"));
        }
        Ok(Self { program })
    }
    pub fn statements(&self) -> Vec<&SqlPlan> {
        plans(&self.program)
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
    pub fn bind_record(
        &self,
        structure: &str,
        binding: &RecordBinding,
    ) -> Result<crate::RecordAdapter, Diagnostic> {
        self.program.bind_record(structure, binding)
    }
}
pub(crate) fn plans(program: &Program) -> Vec<&SqlPlan> {
    fn walk<'a>(body: &'a [Statement], out: &mut Vec<&'a SqlPlan>) {
        for s in body {
            match s {
                Statement::Sql(p) => out.push(p),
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
    out
}

#[cfg(test)]
mod tests {
    use super::*;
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
