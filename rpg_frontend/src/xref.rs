//! Direct symbolic/resource references of the typed RPG AST, without execution.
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
    /// SQL host occurrence, not a guarantee that dispatch will read/write it.
    SqlInput,
    SqlOutput,
    SqlNullInput,
    SqlNullOutput,
    /// Cursor binding is declared here, read later by OPEN; not a read at DECLARE.
    CursorInput,
    CursorNullInput,
    /// A complete DS operand, not fabricated occurrences of its implicit fields.
    RecordInput,
    RecordOutput,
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
/// Files/cursors occupy separate namespaces from variables/procedures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ResourceKind {
    File,
    Cursor,
}
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ResourceId {
    pub kind: ResourceKind,
    pub name: String,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceDefinition {
    pub resource: ResourceId,
    pub position: Position,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ResourceUsage {
    Chain,
    Setll,
    Read,
    Reade,
    Write,
    Update,
    Delete,
    FoundStatus,
    EqualStatus,
    EofStatus,
    Open,
    Fetch,
    Close,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceReference {
    pub resource: ResourceId,
    pub position: Position,
    pub caller: Option<String>,
    pub usage: ResourceUsage,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Index {
    pub definitions: BTreeMap<SymbolId, Definition>,
    pub references: Vec<Reference>,
    pub resources: BTreeMap<ResourceId, ResourceDefinition>,
    pub resource_references: Vec<ResourceReference>,
}
impl Index {
    pub fn references_to_resource<'a>(
        &'a self,
        resource: &'a ResourceId,
    ) -> impl Iterator<Item = &'a ResourceReference> {
        self.resource_references
            .iter()
            .filter(move |r| &r.resource == resource)
    }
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
        if filter.is_none() {
            for (id, d) in &self.resources {
                writeln!(
                    out,
                    "RESDEF\t*GLOBAL\t{}\t{}\t{}\t{:?}\t{:?}/{}\t-",
                    id.name, d.position.line, d.position.column, id.kind, id.kind, id.name
                )
                .unwrap();
            }
            for r in &self.resource_references {
                writeln!(
                    out,
                    "RESREF\t{}\t{}\t{}\t{}\t{:?}\t{:?}/{}\t-",
                    r.caller.as_deref().unwrap_or("*GLOBAL"),
                    r.resource.name,
                    r.position.line,
                    r.position.column,
                    r.usage,
                    r.resource.kind,
                    r.resource.name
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
        let mut index = Index {
            definitions: BTreeMap::new(),
            references: vec![],
            resources: BTreeMap::new(),
            resource_references: vec![],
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
            for (n, span) in &p.structures {
                define(n, Some(&p.name), *span, Declaration::Structure, None, None);
            }
            for (n, s) in &p.locals {
                define(
                    n,
                    Some(&p.name),
                    s.span,
                    if p.modes.contains_key(n) {
                        Declaration::Parameter
                    } else if n.contains('.') {
                        Declaration::Field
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
        for (name, file) in &self.files {
            let resource = resource_id(ResourceKind::File, name);
            index.resources.insert(
                resource.clone(),
                ResourceDefinition {
                    resource,
                    position: file.span.into(),
                },
            );
        }
        for instruction in crate::sql::instructions(self) {
            if let crate::sql::InstructionKind::DeclareCursor { name, .. } = instruction.kind() {
                let resource = resource_id(ResourceKind::Cursor, name);
                let at = instruction
                    .resource_span
                    .ok_or_else(|| fail(instruction.span(), "Cursor source position missing"))?;
                if index
                    .resources
                    .insert(
                        resource.clone(),
                        ResourceDefinition {
                            resource,
                            position: at.into(),
                        },
                    )
                    .is_some()
                {
                    return Err(fail(at, "Duplicate cursor resource"));
                }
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
        walker.index.resource_references.sort_by(|a, b| {
            (a.position, &a.caller, a.usage, &a.resource).cmp(&(
                b.position,
                &b.caller,
                b.usage,
                &b.resource,
            ))
        });
        Ok(walker.index)
    }
}
fn resource_id(kind: ResourceKind, name: &str) -> ResourceId {
    ResourceId {
        kind,
        name: name.into(),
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
            ExprKind::FileStatus {
                file,
                status,
                file_span,
            } => {
                let usage = match status {
                    crate::io::Status::Found => ResourceUsage::FoundStatus,
                    crate::io::Status::Equal => ResourceUsage::EqualStatus,
                    crate::io::Status::Eof => ResourceUsage::EofStatus,
                };
                self.resource(ResourceKind::File, file, *file_span, scope, usage)?;
            }
        }
        Ok(())
    }
    fn resource(
        &mut self,
        kind: ResourceKind,
        name: &str,
        at: Span,
        scope: Option<&Procedure>,
        usage: ResourceUsage,
    ) -> Result<(), Diagnostic> {
        let resource = resource_id(kind, name);
        if !self.index.resources.contains_key(&resource) {
            return Err(fail(at, "Resource differs from typed declarations"));
        }
        self.index.resource_references.push(ResourceReference {
            resource,
            position: at.into(),
            caller: scope.map(|p| p.name.clone()),
            usage,
        });
        Ok(())
    }
    fn host(
        &mut self,
        host: &crate::sql::Host,
        scope: Option<&Procedure>,
        usage: Usage,
        indicator_usage: Usage,
    ) -> Result<(), Diagnostic> {
        self.record(
            id(host.scope.as_deref(), &host.name),
            host.name_span,
            scope,
            usage,
            None,
        )?;
        if let Some(name) = &host.indicator {
            let at = host
                .indicator_span
                .ok_or_else(|| fail(host.name_span, "NULL indicator position missing"))?;
            self.record(
                id(host.indicator_scope.as_deref(), name),
                at,
                scope,
                indicator_usage,
                None,
            )?;
        }
        Ok(())
    }
    fn sql(
        &mut self,
        instruction: &crate::sql::SqlInstruction,
        scope: Option<&Procedure>,
    ) -> Result<(), Diagnostic> {
        use crate::sql::InstructionKind as I;
        let query = match instruction.kind() {
            I::Statement(p) => Some((p, false)),
            I::DeclareCursor { query, .. } => Some((query, true)),
            _ => None,
        };
        if let Some((query, deferred)) = query {
            for host in query.parameters() {
                self.host(
                    host,
                    scope,
                    if deferred {
                        Usage::CursorInput
                    } else {
                        Usage::SqlInput
                    },
                    if deferred {
                        Usage::CursorNullInput
                    } else {
                        Usage::SqlNullInput
                    },
                )?;
            }
            for host in query.targets() {
                self.host(host, scope, Usage::SqlOutput, Usage::SqlNullOutput)?;
            }
        }
        let reference = match instruction.kind() {
            I::OpenCursor { name } => Some((name, ResourceUsage::Open)),
            I::FetchCursor { name, output } => {
                for host in output.targets() {
                    self.host(host, scope, Usage::SqlOutput, Usage::SqlNullOutput)?;
                }
                Some((name, ResourceUsage::Fetch))
            }
            I::CloseCursor { name } => Some((name, ResourceUsage::Close)),
            _ => None,
        };
        if let Some((name, usage)) = reference {
            let at = instruction
                .resource_span
                .ok_or_else(|| fail(instruction.span(), "Cursor source position missing"))?;
            self.resource(ResourceKind::Cursor, name, at, scope, usage)?;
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
                Statement::Input(input) => {
                    use crate::io::Operation as O;
                    let usage = match input.op {
                        O::Chain => ResourceUsage::Chain,
                        O::Setll => ResourceUsage::Setll,
                        O::Read => ResourceUsage::Read,
                        O::Reade => ResourceUsage::Reade,
                        O::Write => ResourceUsage::Write,
                        O::Update => ResourceUsage::Update,
                        O::Delete => ResourceUsage::Delete,
                    };
                    self.resource(
                        ResourceKind::File,
                        &input.file,
                        input.file_span,
                        scope,
                        usage,
                    )?;
                    for key in &input.key {
                        self.expression(key, scope, None)?;
                    }
                    if let Some(target) = &input.target {
                        let at = input
                            .target_span
                            .ok_or_else(|| fail(input.span, "Record operand position missing"))?;
                        self.record(
                            id(input.target_scope.as_deref(), target),
                            at,
                            scope,
                            if input.op.writes_record() {
                                Usage::RecordInput
                            } else {
                                Usage::RecordOutput
                            },
                            None,
                        )?;
                    }
                }
                Statement::Sql(sql) => self.sql(sql, scope)?,
            }
        }
        Ok(())
    }
}
