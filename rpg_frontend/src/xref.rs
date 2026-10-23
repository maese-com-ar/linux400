//! Direct symbolic references of the typed pure RPG AST, without execution.
use crate::{Diagnostic, Expr, ExprKind, Passing, Procedure, Program, Span, Statement, Type, fail};
use std::collections::BTreeMap;
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SymbolId {
    /// None denotes the global lexical scope, not an installed object.
    pub procedure: Option<String>,
    pub name: String,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Position {
    pub line: usize,
    pub column: usize,
}
impl From<Span> for Position {
    fn from(s: Span) -> Self {
        Self {
            line: s.line,
            column: s.column,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Declaration {
    Global,
    Field,
    Structure,
    Local,
    Parameter,
    Procedure,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParameterMode {
    Value,
    Reference,
    Const,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Definition {
    pub symbol: SymbolId,
    pub position: Position,
    pub declaration: Declaration,
    pub data_type: Option<String>,
    pub parameter_mode: Option<ParameterMode>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Usage {
    Read,
    Write,
    ReadWrite,
    Call,
    ReferenceArgument,
    ConstArgument,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    pub symbol: SymbolId,
    pub position: Position,
    pub caller: Option<String>,
    pub usage: Usage,
    /// Direct variable occurrence in this parameter's argument, not transitive dataflow.
    pub parameter: Option<SymbolId>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Index {
    pub definitions: BTreeMap<SymbolId, Definition>,
    pub references: Vec<Reference>,
}
impl Index {
    pub fn references_to<'a>(
        &'a self,
        symbol: &'a SymbolId,
    ) -> impl Iterator<Item = &'a Reference> {
        self.references.iter().filter(move |r| &r.symbol == symbol)
    }
    /// Deterministic tab-separated rows. No source literals, values or paths.
    pub fn listing(&self, filter: Option<&SymbolId>) -> Result<String, Diagnostic> {
        if filter.is_some_and(|s| !self.definitions.contains_key(s)) {
            return Err(fail(Span::START, "Unknown exact lexical symbol"));
        }
        use std::fmt::Write;
        let mut out = String::from(
            "RPG-XREF1 STATIC_DIRECT_NOT_RUNTIME_EFFECTS\nROW\tSCOPE\tNAME\tLINE\tCOLUMN\tKIND\tTYPE_OR_TARGET\tMODE_OR_PARAMETER\n",
        );
        let label = |id: &SymbolId| {
            format!(
                "{}/{}",
                id.procedure.as_deref().unwrap_or("*GLOBAL"),
                id.name
            )
        };
        for (id, d) in &self.definitions {
            if filter.is_none_or(|f| f == id) {
                writeln!(
                    out,
                    "DEF\t{}\t{}\t{}\t{}\t{:?}\t{}\t{}",
                    id.procedure.as_deref().unwrap_or("*GLOBAL"),
                    id.name,
                    d.position.line,
                    d.position.column,
                    d.declaration,
                    d.data_type.as_deref().unwrap_or("-"),
                    d.parameter_mode.map_or("-".into(), |m| format!("{m:?}"))
                )
                .unwrap();
            }
        }
        for r in &self.references {
            if filter.is_none_or(|f| f == &r.symbol) {
                writeln!(
                    out,
                    "REF\t{}\t{}\t{}\t{}\t{:?}\t{}\t{}",
                    r.caller.as_deref().unwrap_or("*GLOBAL"),
                    r.symbol.name,
                    r.position.line,
                    r.position.column,
                    r.usage,
                    label(&r.symbol),
                    r.parameter.as_ref().map_or("-".into(), label)
                )
                .unwrap();
            }
        }
        Ok(out)
    }
}
impl Program {
    /// Symbols/declarations/direct occurrences, including unreachable source.
    /// No calls, side effects, alias propagation or unused-symbol claims are evaluated.
    pub fn cross_reference(&self) -> Result<Index, Diagnostic> {
        if !self.files.is_empty() || !crate::sql::instructions(self).is_empty() {
            return Err(fail(
                Span::START,
                "Symbol references currently support pure RPG only; SQL/file-I/O references are not inferred",
            ));
        }
        let mut index = Index {
            definitions: BTreeMap::new(),
            references: vec![],
        };
        let mut define =
            |name: &str, scope: Option<&str>, at: Span, declaration, data_type, parameter_mode| {
                let symbol = id(scope, name);
                index.definitions.insert(
                    symbol.clone(),
                    Definition {
                        symbol,
                        position: at.into(),
                        declaration,
                        data_type,
                        parameter_mode,
                    },
                );
            };
        for (n, s) in &self.symbols {
            define(
                n,
                None,
                s.span,
                if n.contains('.') {
                    Declaration::Field
                } else {
                    Declaration::Global
                },
                Some(type_name(s.kind)),
                None,
            );
        }
        for (n, span) in &self.structures {
            define(n, None, *span, Declaration::Structure, None, None);
        }
        for p in &self.procedures {
            define(
                &p.name,
                None,
                p.span,
                Declaration::Procedure,
                Some(p.result.map_or("VOID".into(), type_name)),
                None,
            );
            for (n, s) in &p.locals {
                define(
                    n,
                    Some(&p.name),
                    s.span,
                    if p.modes.contains_key(n) {
                        Declaration::Parameter
                    } else {
                        Declaration::Local
                    },
                    Some(type_name(s.kind)),
                    p.modes.get(n).map(|m| match m {
                        Passing::Value => ParameterMode::Value,
                        Passing::Reference => ParameterMode::Reference,
                        Passing::Const => ParameterMode::Const,
                    }),
                );
            }
        }
        let mut walker = Walker {
            program: self,
            index,
        };
        walker.block(&self.body, None)?;
        for p in &self.procedures {
            walker.block(&p.body, Some(p))?;
        }
        walker.index.references.sort_by(|a, b| {
            (a.position, &a.caller, a.usage, &a.symbol, &a.parameter).cmp(&(
                b.position,
                &b.caller,
                b.usage,
                &b.symbol,
                &b.parameter,
            ))
        });
        Ok(walker.index)
    }
}
fn id(scope: Option<&str>, name: &str) -> SymbolId {
    SymbolId {
        procedure: scope.map(str::to_string),
        name: name.into(),
    }
}
fn type_name(t: Type) -> String {
    match t {
        Type::Character(n) => format!("CHAR({n})"),
        Type::Packed(d) => format!("PACKED({}:{})", d.precision(), d.scale()),
        Type::Integer16 => "INT(5)".into(),
        Type::Indicator => "IND".into(),
    }
}
struct Walker<'a> {
    program: &'a Program,
    index: Index,
}
impl Walker<'_> {
    fn variable(&self, n: &str, scope: Option<&Procedure>) -> SymbolId {
        if let Some(p) = scope
            && p.locals.contains_key(n)
        {
            id(Some(&p.name), n)
        } else {
            id(None, n)
        }
    }
    fn record(
        &mut self,
        symbol: SymbolId,
        at: Span,
        scope: Option<&Procedure>,
        usage: Usage,
        parameter: Option<SymbolId>,
    ) -> Result<(), Diagnostic> {
        if !self.index.definitions.contains_key(&symbol) {
            return Err(fail(
                at,
                "Reference differs from typed lexical declarations",
            ));
        }
        self.index.references.push(Reference {
            symbol,
            position: at.into(),
            caller: scope.map(|p| p.name.clone()),
            usage,
            parameter,
        });
        Ok(())
    }
    fn call(
        &mut self,
        name: &str,
        args: &[Expr],
        at: Span,
        scope: Option<&Procedure>,
    ) -> Result<(), Diagnostic> {
        self.record(id(None, name), at, scope, Usage::Call, None)?;
        let proc = self
            .program
            .procedures
            .iter()
            .find(|p| p.name == name)
            .ok_or_else(|| fail(at, "Unknown typed procedure"))?;
        for (arg, param) in args.iter().zip(&proc.parameters) {
            let parameter = Some(id(Some(name), param));
            let mode = proc.modes[param];
            if let ExprKind::Variable(n) = &arg.kind {
                let symbol = self.variable(n, scope);
                let actual = scope
                    .and_then(|p| p.locals.get(n))
                    .unwrap_or_else(|| &self.program.symbols[n])
                    .kind;
                if mode != Passing::Value && actual == proc.locals[param].kind {
                    self.record(
                        symbol,
                        arg.span,
                        scope,
                        if mode == Passing::Reference {
                            Usage::ReferenceArgument
                        } else {
                            Usage::ConstArgument
                        },
                        parameter,
                    )?;
                    continue;
                }
            }
            self.expression(arg, scope, parameter)?;
        }
        Ok(())
    }
    fn expression(
        &mut self,
        e: &Expr,
        scope: Option<&Procedure>,
        parameter: Option<SymbolId>,
    ) -> Result<(), Diagnostic> {
        match &e.kind {
            ExprKind::Variable(n) => self.record(
                self.variable(n, scope),
                e.span,
                scope,
                Usage::Read,
                parameter,
            )?,
            ExprKind::Call { name, args } => self.call(name, args, e.span, scope)?,
            ExprKind::Unary(_, a) => self.expression(a, scope, parameter)?,
            ExprKind::Binary(_, a, b) => {
                self.expression(a, scope, parameter.clone())?;
                self.expression(b, scope, parameter)?;
            }
            ExprKind::Literal(_) => (),
            ExprKind::FileStatus { .. } => {
                return Err(fail(
                    e.span,
                    "File references are outside this cross-reference profile",
                ));
            }
        }
        Ok(())
    }
    fn block(&mut self, body: &[Statement], scope: Option<&Procedure>) -> Result<(), Diagnostic> {
        for s in body {
            match s {
                Statement::Assign {
                    name,
                    op,
                    value,
                    span,
                } => {
                    self.record(
                        self.variable(name, scope),
                        *span,
                        scope,
                        if *op == "=" {
                            Usage::Write
                        } else {
                            Usage::ReadWrite
                        },
                        None,
                    )?;
                    self.expression(value, scope, None)?;
                }
                Statement::If { condition, yes, no } => {
                    self.expression(condition, scope, None)?;
                    self.block(yes, scope)?;
                    self.block(no, scope)?;
                }
                Statement::Loop {
                    condition, body, ..
                } => {
                    self.expression(condition, scope, None)?;
                    self.block(body, scope)?;
                }
                Statement::Call {
                    name,
                    args,
                    target,
                    span,
                } => {
                    if target.is_some() {
                        return Err(fail(
                            *span,
                            "Call-result assignment position is unavailable in this profile",
                        ));
                    }
                    self.call(name, args, *span, scope)?;
                }
                Statement::Return { value: Some(e), .. } => self.expression(e, scope, None)?,
                Statement::Return { value: None, .. }
                | Statement::Leave(_)
                | Statement::Iterate(_) => (),
                Statement::Input(_) | Statement::Sql(_) => {
                    return Err(fail(
                        Span::START,
                        "SQL/file I/O is outside this cross-reference profile",
                    ));
                }
            }
        }
        Ok(())
    }
}
