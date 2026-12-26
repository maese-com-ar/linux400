//! Runtime support for generated native Rust modules. No source/AST evaluation.
//! The Rust module interface is versioned and provides no stable C ABI.
pub mod c;
pub mod entry;
pub mod inspection;
mod io;
pub mod service;
mod sql;
use crate::{
    Diagnostic, Execution, Number, Program, RecordAdapter, Span, Symbol, Type, Value, fail,
    normalize, runtime,
};
pub use io::{IoContext, IoEntry, IoKey, IoScope, NativeIoProgram};
use l400_format_bindings::RecordBinding;
use l400_prtf::DecimalType;
pub use sql::{NativeSqlProgram, SqlBinding, SqlContext, SqlEntry, SqlScope};
use std::{cmp::Ordering, collections::BTreeMap};

#[derive(Debug, Clone, Copy)]
pub struct Site {
    pub line: usize,
    pub column: usize,
}
impl Site {
    pub const fn new(line: usize, column: usize) -> Self {
        Self { line, column }
    }
    fn span(self) -> Span {
        Span {
            line: self.line,
            column: self.column,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Character(usize),
    Packed(u32, u32),
    Indicator,
    Integer16,
}
impl Kind {
    fn checked(self, at: Span) -> Result<Type, Diagnostic> {
        match self {
            Self::Character(n) if (1..=4096).contains(&n) => Ok(Type::Character(n)),
            Self::Character(_) => Err(fail(at, "CHAR requires length 1-4096")),
            Self::Packed(p, s) => DecimalType::new(p, s)
                .map(Type::Packed)
                .map_err(|e| fail(at, e.to_string())),
            Self::Indicator => Ok(Type::Indicator),
            Self::Integer16 => Ok(Type::Integer16),
        }
    }
}
#[derive(Debug, Clone, Copy)]
pub struct Field<'a> {
    pub name: &'a str,
    pub kind: Kind,
    pub initial: &'a str,
    pub site: Site,
}
#[derive(Debug, Clone, Copy)]
pub struct Structure<'a> {
    pub name: &'a str,
    pub site: Site,
}

type Entry = fn(Frame) -> Result<Execution, Diagnostic>;
#[derive(Debug, Clone)]
pub struct NativeProgram {
    pub(crate) layout: Program,
    entry: Entry,
}
impl NativeProgram {
    /// Full structural signature for the optional version 1 C argument bridge.
    pub fn c_contract(&self) -> String {
        crate::c_backend::contract(&self.layout)
    }
    /// Build validated static declarations, without parsing source or an AST body.
    pub fn new(
        fields: &[Field<'_>],
        structures: &[Structure<'_>],
        entry: Entry,
    ) -> Result<Self, Diagnostic> {
        if fields.len() > 256 || structures.len() > 32 {
            return Err(fail(
                Span::START,
                "Native layout exceeds field/structure limits",
            ));
        }
        let mut layout = Program {
            files: BTreeMap::new(),
            symbols: BTreeMap::new(),
            structures: BTreeMap::new(),
            body: vec![],
            procedures: vec![],
        };
        for s in structures {
            let at = s.site.span();
            let name = normalize(s.name)
                .filter(|n| !n.contains('.'))
                .ok_or_else(|| fail(at, "Invalid native DS name"))?;
            if layout.structures.insert(name, at).is_some() {
                return Err(fail(at, "Duplicate native DS"));
            }
        }
        let mut characters = 0;
        for f in fields {
            let at = f.site.span();
            let name = normalize(f.name).ok_or_else(|| fail(at, "Invalid native field name"))?;
            if layout.structures.contains_key(&name) {
                return Err(fail(at, "Native field conflicts with a DS"));
            }
            if let Some((ds, _)) = name.split_once('.')
                && !layout.structures.contains_key(ds)
            {
                return Err(fail(at, "Unknown native DS"));
            }
            let kind = f.kind.checked(at)?;
            if let Type::Character(n) = kind {
                characters += n;
            }
            if characters > 65536 {
                return Err(fail(at, "Native CHAR storage exceeds 65536 bytes"));
            }
            let initial = runtime::input(kind, f.initial, at)?;
            if layout
                .symbols
                .insert(
                    name,
                    Symbol {
                        kind,
                        span: at,
                        initial,
                    },
                )
                .is_some()
            {
                return Err(fail(at, "Duplicate native field"));
            }
        }
        for (ds, at) in &layout.structures {
            let count = layout
                .symbols
                .keys()
                .filter(|n| n.starts_with(&format!("{ds}.")))
                .count();
            if !(1..=128).contains(&count) {
                return Err(fail(*at, "Native DS requires 1-128 fields"));
            }
        }
        Ok(Self { layout, entry })
    }
    pub fn variables(&self) -> Vec<String> {
        self.layout.variables()
    }
    pub fn bind_record(
        &self,
        structure: &str,
        binding: &RecordBinding,
    ) -> Result<RecordAdapter, Diagnostic> {
        self.layout.bind_record(structure, binding)
    }
    pub fn bind_response(
        &self,
        binding: &l400_format_bindings::ResponseBinding,
        control: &str,
        main: &str,
        row: Option<&str>,
    ) -> Result<crate::response::ResponseAdapter, Diagnostic> {
        self.layout.bind_response(binding, control, main, row)
    }
    pub fn bind_validation(
        &self,
        response: &crate::response::ResponseAdapter,
        output: &str,
    ) -> Result<crate::validation::ValidationAdapter, Diagnostic> {
        self.layout.bind_validation(response, output)
    }
    pub fn validate_function(
        &self,
        adapter: &crate::validation::ValidationAdapter,
        session: &mut l400_format_bindings::response::validation::Session<'_>,
        number: u8,
    ) -> Result<
        l400_format_bindings::response::validation::Outcome,
        l400_format_bindings::response::validation::DisplayError,
    > {
        adapter
            .check(&self.layout)
            .map_err(|e| l400_format_bindings::response::validation::DisplayError(e.to_string()))?;
        adapter.function_with(session, number, |inputs| self.execute(inputs))
    }
    pub fn execute_response(
        &self,
        adapter: &crate::response::ResponseAdapter,
        wire: &[u8],
        selection: crate::response::RowSelection,
    ) -> Result<Execution, Diagnostic> {
        adapter.check(&self.layout)?;
        self.execute(&adapter.inputs(wire, selection)?)
    }
    pub fn execute(&self, inputs: &BTreeMap<String, String>) -> Result<Execution, Diagnostic> {
        self.execute_with_limits(inputs, crate::ExecutionLimits::default())
    }
    pub fn execute_with_limits(
        &self,
        inputs: &BTreeMap<String, String>,
        limits: crate::ExecutionLimits,
    ) -> Result<Execution, Diagnostic> {
        runtime::Budget::new(limits)?;
        let values = runtime::initialize(&self.layout, inputs)?;
        (self.entry)(Frame {
            layout: self.layout.clone(),
            values,
            limits,
        })
    }
    pub fn execute_records(
        &self,
        records: &[(&RecordAdapter, &[u8])],
    ) -> Result<Execution, Diagnostic> {
        self.execute(&self.layout.record_inputs(records)?)
    }
}

/// Frame used only at the input/output boundary of the generated function.
pub struct Frame {
    layout: Program,
    values: BTreeMap<String, Value>,
    limits: crate::ExecutionLimits,
}
impl Frame {
    pub fn execution_limits(&self) -> crate::ExecutionLimits {
        self.limits
    }
    pub fn character(&self, name: &str) -> Result<String, Diagnostic> {
        match self.values.get(name) {
            Some(Value::Text(s)) => Ok(s.clone()),
            _ => Err(fail(Span::START, "Native CHAR variable not found")),
        }
    }
    pub fn decimal(&self, name: &str) -> Result<Decimal, Diagnostic> {
        match self.values.get(name) {
            Some(Value::Number(n)) => Ok(Decimal(*n)),
            _ => Err(fail(Span::START, "Native PACKED variable not found")),
        }
    }
    pub fn indicator(&self, name: &str) -> Result<bool, Diagnostic> {
        match self.values.get(name) {
            Some(Value::Boolean(b)) => Ok(*b),
            _ => Err(fail(Span::START, "Native IND variable not found")),
        }
    }
    fn put(&mut self, name: &str, value: Value) -> Result<(), Diagnostic> {
        let s = self
            .layout
            .symbols
            .get(name)
            .ok_or_else(|| fail(Span::START, "Unknown native output variable"))?;
        self.values
            .insert(name.to_string(), runtime::coerce(s.kind, value, s.span)?);
        Ok(())
    }
    pub fn put_character(&mut self, name: &str, value: String) -> Result<(), Diagnostic> {
        self.put(name, Value::Text(value))
    }
    pub fn put_decimal(&mut self, name: &str, value: Decimal) -> Result<(), Diagnostic> {
        self.put(name, Value::Number(value.0))
    }
    pub fn put_indicator(&mut self, name: &str, value: bool) -> Result<(), Diagnostic> {
        self.put(name, Value::Boolean(value))
    }
    pub fn finish(self) -> Execution {
        Execution {
            symbols: self.layout.symbols,
            values: self.values,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Decimal(Number);
pub fn number(coefficient: i128, scale: u32, site: Site) -> Result<Decimal, Diagnostic> {
    if scale > 31 {
        return Err(fail(site.span(), "Native decimal scale exceeds 31"));
    }
    Ok(Decimal(Number { coefficient, scale }))
}
pub fn packed(
    value: Decimal,
    precision: u32,
    scale: u32,
    site: Site,
) -> Result<Decimal, Diagnostic> {
    let at = site.span();
    let kind = Kind::Packed(precision, scale).checked(at)?;
    match runtime::coerce(kind, Value::Number(value.0), at)? {
        Value::Number(n) => Ok(Decimal(n)),
        _ => unreachable!("PACKED coercion returns a number"),
    }
}
pub fn integer16(value: Decimal, site: Site) -> Result<Decimal, Diagnostic> {
    match runtime::coerce(Type::Integer16, Value::Number(value.0), site.span())? {
        Value::Number(n) => Ok(Decimal(n)),
        _ => unreachable!("INT coercion returns a number"),
    }
}
pub fn character(value: String, length: usize, site: Site) -> Result<String, Diagnostic> {
    let at = site.span();
    match runtime::coerce(Kind::Character(length).checked(at)?, Value::Text(value), at)? {
        Value::Text(s) => Ok(s),
        _ => unreachable!("CHAR coercion returns text"),
    }
}
pub fn add(a: Decimal, b: Decimal, site: Site) -> Result<Decimal, Diagnostic> {
    runtime::arithmetic("+", a.0, b.0, site.span()).map(Decimal)
}
pub fn subtract(a: Decimal, b: Decimal, site: Site) -> Result<Decimal, Diagnostic> {
    runtime::arithmetic("-", a.0, b.0, site.span()).map(Decimal)
}
pub fn multiply(a: Decimal, b: Decimal, site: Site) -> Result<Decimal, Diagnostic> {
    runtime::arithmetic("*", a.0, b.0, site.span()).map(Decimal)
}
pub fn negate(value: Decimal, site: Site) -> Result<Decimal, Diagnostic> {
    let coefficient = value
        .0
        .coefficient
        .checked_neg()
        .ok_or_else(|| fail(site.span(), "Decimal intermediate overflow"))?;
    Ok(Decimal(Number {
        coefficient,
        scale: value.0.scale,
    }))
}
pub fn compare(a: Decimal, b: Decimal) -> Ordering {
    runtime::compare(a.0, b.0)
}

/// Shared bounded control flow for generated native functions. No AST execution.
pub struct ControlBudget(runtime::Budget);
impl ControlBudget {
    pub fn new(limits: crate::ExecutionLimits) -> Result<Self, Diagnostic> {
        runtime::Budget::new(limits).map(Self)
    }
    pub fn step(&mut self, site: Site) -> Result<(), Diagnostic> {
        self.0.tick(site.span())
    }
    pub fn enter(&mut self, site: Site) -> Result<(), Diagnostic> {
        self.0.enter(site.span())
    }
    pub fn leave(&mut self) {
        self.0.leave();
    }
}

/// Typed scalar storage for generated live reference aliases; no AST evaluation.
#[derive(Clone)]
pub struct Var<T: Clone>(std::rc::Rc<std::cell::RefCell<T>>);
impl<T: Clone> Var<T> {
    pub fn new(value: T) -> Self {
        Self(std::rc::Rc::new(std::cell::RefCell::new(value)))
    }
    pub fn get(&self) -> T {
        self.0.borrow().clone()
    }
    pub fn put(&self, value: T) {
        *self.0.borrow_mut() = value;
    }
    /// Identity only; no raw caller pointer crosses the local service boundary.
    pub fn aliases<U: Clone>(&self, other: &Var<U>) -> bool {
        std::rc::Rc::as_ptr(&self.0).cast::<()>() == std::rc::Rc::as_ptr(&other.0).cast::<()>()
    }
}
