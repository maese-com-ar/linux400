use crate::sql::{BodyError, HostFrame, SqlInstruction};
use crate::{
    Diagnostic, Execution, Expr, ExprKind, Number, Program, Span, Statement, Type, Value, fail,
    normalize,
};
use l400_prtf::DecimalType;
use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet},
};

pub(crate) fn literal(raw: &str, at: Span) -> Result<Number, Diagnostic> {
    let (whole, fraction) = raw.split_once('.').unwrap_or((raw, ""));
    if fraction.len() > 31 {
        return Err(fail(at, "Numeric literal scale exceeds 31"));
    }
    let whole = whole.trim_start_matches('0');
    let whole = if whole.is_empty() { "0" } else { whole };
    let canonical = if fraction.is_empty() {
        whole.into()
    } else {
        format!("{whole}.{fraction}")
    };
    let scale = fraction.len() as u32;
    let coefficient = DecimalType::new(31, scale)
        .expect("bounded scale")
        .decode(&canonical)
        .map_err(|e| fail(at, e.to_string()))?;
    Ok(Number { coefficient, scale })
}
pub(crate) fn default_value(kind: Type) -> Value {
    match kind {
        Type::Character(n) => Value::Text(" ".repeat(n)),
        Type::Packed(d) => Value::Number(Number {
            coefficient: 0,
            scale: d.scale(),
        }),
        Type::Indicator => Value::Boolean(false),
        Type::Integer16 => Value::Number(Number {
            coefficient: 0,
            scale: 0,
        }),
    }
}
fn scaled(value: Number, scale: u32, at: Span) -> Result<Number, Diagnostic> {
    if value.coefficient == 0 {
        return Ok(Number {
            coefficient: 0,
            scale,
        });
    }
    let coefficient = if scale >= value.scale {
        value
            .coefficient
            .checked_mul(10_i128.pow(scale - value.scale))
            .ok_or_else(|| fail(at, "Decimal intermediate overflow"))?
    } else {
        let factor = 10_i128.pow(value.scale - scale);
        if value.coefficient % factor != 0 {
            return Err(fail(
                at,
                "Assignment would lose decimal digits; rounding is unsupported",
            ));
        }
        value.coefficient / factor
    };
    Ok(Number { coefficient, scale })
}
pub(crate) fn coerce(kind: Type, value: Value, at: Span) -> Result<Value, Diagnostic> {
    match (kind, value) {
        (Type::Character(n), Value::Text(mut text)) => {
            if text.len() > n || !text.bytes().all(|b| (32..=126).contains(&b)) {
                return Err(fail(
                    at,
                    format!("CHAR({n}) requires complete printable ASCII; no truncation"),
                ));
            }
            text.extend(std::iter::repeat_n(' ', n - text.len()));
            Ok(Value::Text(text))
        }
        (Type::Packed(d), Value::Number(number)) => {
            let number = scaled(number, d.scale(), at)?;
            d.encode(number.coefficient)
                .map_err(|e| fail(at, e.to_string()))?;
            Ok(Value::Number(number))
        }
        (Type::Indicator, Value::Boolean(b)) => Ok(Value::Boolean(b)),
        (Type::Integer16, Value::Number(number)) => {
            let number = scaled(number, 0, at)?;
            if i16::try_from(number.coefficient).is_err() {
                return Err(fail(at, "INT(5) requires -32768..32767, without rounding"));
            }
            Ok(Value::Number(number))
        }
        _ => Err(fail(at, "Value type does not match declaration")),
    }
}
pub(crate) fn input(kind: Type, text: &str, at: Span) -> Result<Value, Diagnostic> {
    let value = match kind {
        Type::Character(_) => Value::Text(text.into()),
        Type::Packed(d) => Value::Number(Number {
            coefficient: d.decode(text).map_err(|e| fail(at, e.to_string()))?,
            scale: d.scale(),
        }),
        Type::Indicator => Value::Boolean(match text {
            "*ON" => true,
            "*OFF" => false,
            _ => return Err(fail(at, "Indicator input requires *ON or *OFF")),
        }),
        Type::Integer16 => Value::Number(Number {
            coefficient: DecimalType::new(5, 0)
                .expect("INT width")
                .decode(text)
                .map_err(|e| fail(at, e.to_string()))?,
            scale: 0,
        }),
    };
    coerce(kind, value, at)
}
pub(crate) fn text(kind: Type, value: &Value, at: Span) -> Result<String, Diagnostic> {
    match (kind, value) {
        (Type::Character(_), Value::Text(text)) => Ok(text.clone()),
        (Type::Packed(d), Value::Number(n)) => {
            d.encode(n.coefficient).map_err(|e| fail(at, e.to_string()))
        }
        (Type::Indicator, Value::Boolean(b)) => Ok(if *b { "*ON" } else { "*OFF" }.into()),
        (Type::Integer16, Value::Number(n)) => Ok(n.coefficient.to_string()),
        _ => Err(fail(at, "Execution value does not match declaration")),
    }
}
pub(crate) fn arithmetic(op: &str, a: Number, b: Number, at: Span) -> Result<Number, Diagnostic> {
    let reduce = |mut n: Number| {
        if n.coefficient == 0 {
            n.scale = 0;
        }
        while n.scale > 0 && n.coefficient % 10 == 0 {
            n.coefficient /= 10;
            n.scale -= 1;
        }
        n
    };
    let a = reduce(a);
    let b = reduce(b);
    if op == "*" {
        if a.coefficient == 0 || b.coefficient == 0 {
            return Ok(Number {
                coefficient: 0,
                scale: 0,
            });
        }
        let scale = a.scale + b.scale;
        if scale > 31 {
            return Err(fail(at, "Intermediate decimal scale exceeds 31"));
        }
        return Ok(Number {
            coefficient: a
                .coefficient
                .checked_mul(b.coefficient)
                .ok_or_else(|| fail(at, "Decimal intermediate overflow"))?,
            scale,
        });
    }
    if b.coefficient == 0 {
        return Ok(a);
    }
    if a.coefficient == 0 {
        return Ok(Number {
            coefficient: if op == "-" {
                b.coefficient
                    .checked_neg()
                    .ok_or_else(|| fail(at, "Decimal intermediate overflow"))?
            } else {
                b.coefficient
            },
            scale: b.scale,
        });
    }
    let scale = a.scale.max(b.scale);
    let a = scaled(a, scale, at)?;
    let b = scaled(b, scale, at)?;
    let coefficient = if op == "+" {
        a.coefficient.checked_add(b.coefficient)
    } else {
        a.coefficient.checked_sub(b.coefficient)
    }
    .ok_or_else(|| fail(at, "Decimal intermediate overflow"))?;
    Ok(Number { coefficient, scale })
}
pub(crate) fn compare(a: Number, b: Number) -> Ordering {
    if a.coefficient == 0 || b.coefficient == 0 || a.coefficient.signum() != b.coefficient.signum()
    {
        return a.coefficient.signum().cmp(&b.coefficient.signum());
    }
    let mut x = a.coefficient.unsigned_abs().to_string();
    let mut y = b.coefficient.unsigned_abs().to_string();
    let exponent = (x.len() as i32 - a.scale as i32).cmp(&(y.len() as i32 - b.scale as i32));
    let ordering = if exponent != Ordering::Equal {
        exponent
    } else {
        let width = x.len().max(y.len());
        x.extend(std::iter::repeat_n('0', width - x.len()));
        y.extend(std::iter::repeat_n('0', width - y.len()));
        x.cmp(&y)
    };
    if a.coefficient < 0 {
        ordering.reverse()
    } else {
        ordering
    }
}
pub(crate) struct Budget {
    remaining: u64,
    depth: usize,
    max_depth: usize,
}
impl Budget {
    pub(crate) fn new(limits: crate::ExecutionLimits) -> Result<Self, Diagnostic> {
        if !(1..=100_000).contains(&limits.steps) || !(1..=32).contains(&limits.call_depth) {
            return Err(fail(
                Span::START,
                "Execution limits require 1..100000 steps and 1..32 call depth",
            ));
        }
        Ok(Self {
            remaining: limits.steps,
            depth: 0,
            max_depth: limits.call_depth,
        })
    }
    pub(crate) fn enter(&mut self, span: Span) -> Result<(), Diagnostic> {
        if self.depth >= self.max_depth {
            return Err(fail(span, "Procedure call depth limit exceeded"));
        }
        self.depth += 1;
        Ok(())
    }
    pub(crate) fn leave(&mut self) {
        self.depth -= 1;
    }
    pub(crate) fn tick(&mut self, span: Span) -> Result<(), Diagnostic> {
        if self.remaining == 0 {
            return Err(fail(span, "Execution step budget exhausted"));
        }
        self.remaining -= 1;
        Ok(())
    }
}

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
#[derive(PartialEq, Eq)]
enum Flow {
    Next,
    Leave,
    Iterate,
    Return(Option<Value>),
}
#[derive(Clone)]
enum Place {
    Native(crate::native::SqlBinding),
    Global(String),
    Local(Rc<RefCell<Value>>),
}
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum PlaceId {
    Native(u8, usize),
    Global(String),
    Local(usize),
}
impl Place {
    fn get(&self, frame: &HostFrame) -> Value {
        match self {
            Self::Native(c) => c.value(),
            Self::Global(n) => frame.inner.values[n].clone(),
            Self::Local(c) => c.borrow().clone(),
        }
    }
    fn put(&self, frame: &mut HostFrame, value: Value) {
        match self {
            Self::Native(c) => c.put(value),
            Self::Global(n) => {
                frame.inner.values.insert(n.clone(), value);
            }
            Self::Local(c) => {
                *c.borrow_mut() = value;
            }
        }
    }
    fn id(&self) -> PlaceId {
        match self {
            Self::Native(c) => {
                let (kind, id) = c.id();
                PlaceId::Native(kind, id)
            }
            Self::Global(n) => PlaceId::Global(n.clone()),
            Self::Local(c) => PlaceId::Local(Rc::as_ptr(c) as usize),
        }
    }
}
#[derive(Default)]
pub(crate) struct Scope {
    symbols: BTreeMap<String, crate::Symbol>,
    values: BTreeMap<String, Place>,
    result: Option<Type>,
    name: Option<String>,
    lease: Option<Rc<Cell<bool>>>,
    readonly: BTreeSet<String>,
}
impl Drop for Scope {
    fn drop(&mut self) {
        if let Some(lease) = &self.lease {
            lease.set(false);
        }
    }
}
impl Scope {
    pub(crate) fn native(
        program: &Program,
        name: Option<&str>,
        bindings: &[crate::native::SqlBinding],
    ) -> Result<Self, Diagnostic> {
        let mut scope = Self::default();
        if let Some(name) = name {
            let proc = program
                .procedures
                .iter()
                .find(|p| p.name == name)
                .ok_or_else(|| fail(Span::START, "Unknown native SQL procedure scope"))?;
            scope.symbols = proc.locals.clone();
            scope.name = Some(name.into());
            scope.lease = Some(Rc::new(Cell::new(true)));
            scope.readonly = proc
                .modes
                .iter()
                .filter(|(_, m)| **m == crate::Passing::Const)
                .map(|(n, _)| n.clone())
                .collect();
        }
        let mut symbols = program.symbols.clone();
        symbols.extend(scope.symbols.clone());
        if symbols.len() != bindings.len() {
            return Err(fail(
                Span::START,
                "Native SQL cells differ from lexical declarations",
            ));
        }
        for binding in bindings {
            let symbol = symbols
                .get(binding.name())
                .ok_or_else(|| fail(Span::START, "Unknown native SQL cell"))?;
            let value = binding.value();
            if coerce(symbol.kind, value.clone(), symbol.span)? != value {
                return Err(fail(
                    symbol.span,
                    "Native SQL cell is not canonical for its declaration",
                ));
            }
            if scope
                .values
                .insert(binding.name().into(), Place::Native(binding.clone()))
                .is_some()
            {
                return Err(fail(Span::START, "Duplicate native SQL cell"));
            }
        }
        Ok(scope)
    }
    pub(crate) fn global_values(
        &self,
        program: &Program,
        frame: &HostFrame,
    ) -> BTreeMap<String, Value> {
        program
            .symbols
            .keys()
            .map(|n| (n.clone(), self.get(frame, n)))
            .collect()
    }
    fn kind(&self, p: &Program, n: &str) -> Type {
        self.symbols.get(n).unwrap_or_else(|| &p.symbols[n]).kind
    }
    fn place(&self, n: &str) -> Place {
        self.values
            .get(n)
            .cloned()
            .unwrap_or_else(|| Place::Global(n.into()))
    }
    fn get(&self, f: &HostFrame, n: &str) -> Value {
        self.place(n).get(f)
    }
    fn put(&self, f: &mut HostFrame, n: &str, v: Value) {
        self.place(n).put(f, v);
    }
    fn view(&self, p: &Program, f: &HostFrame) -> HostFrame {
        let mut symbols = p.symbols.clone();
        symbols.extend(self.symbols.clone());
        let values = symbols
            .keys()
            .map(|n| (n.clone(), self.get(f, n)))
            .collect();
        let mut groups: BTreeMap<PlaceId, Vec<String>> = BTreeMap::new();
        for n in symbols.keys() {
            groups
                .entry(self.place(n).id())
                .or_default()
                .push(n.clone());
        }
        let mut aliases = BTreeMap::new();
        for names in groups.values().filter(|n| n.len() > 1) {
            for n in names {
                aliases.insert(n.clone(), names.clone());
            }
        }
        HostFrame {
            inner: Execution { symbols, values },
            scope: self.name.clone(),
            locals: self.symbols.keys().cloned().collect(),
            readonly: self.readonly.clone(),
            lease: self.lease.clone(),
            aliases,
        }
    }
}
pub(crate) fn statement_span(s: &Statement) -> Span {
    match s {
        Statement::Sql(s) => s.span(),
        Statement::Input(i) => i.span,
        Statement::Assign { span, .. }
        | Statement::Loop { span, .. }
        | Statement::Call { span, .. }
        | Statement::Return { span, .. } => *span,
        Statement::If { condition, .. } => condition.span,
        Statement::Leave(at) | Statement::Iterate(at) => *at,
    }
}
fn same_view(a: &HostFrame, b: &HostFrame) -> bool {
    a.inner.symbols.len() == b.inner.symbols.len()
        && a.inner.symbols.iter().all(|(n, s)| {
            b.inner
                .symbols
                .get(n)
                .is_some_and(|other| other.kind == s.kind)
        })
        && a.scope == b.scope
        && a.locals == b.locals
        && a.readonly == b.readonly
        && a.aliases == b.aliases
        && match (&a.lease, &b.lease) {
            (None, None) => true,
            (Some(a), Some(b)) => Rc::ptr_eq(a, b) && a.get(),
            _ => false,
        }
}
/// Shared record transfer; callers already evaluated the typed key expressions.
/// The native caller supplies compiled scalar cells, without AST evaluation.
pub(crate) fn dispatch_record(
    program: &Program,
    frame: &mut HostFrame,
    scope: &mut Scope,
    input: &mut dyn crate::io::RecordFiles,
    i: &crate::io::InputOperation,
    keys: Vec<Value>,
) -> Result<(), Diagnostic> {
    if i.target_scope
        .as_ref()
        .is_some_and(|expected| scope.name.as_ref() != Some(expected))
    {
        return Err(fail(
            i.span,
            "Record target is not in the active procedure scope",
        ));
    }
    let record = if i.op.writes_record() {
        let prefix = format!(
            "{}.",
            i.target.as_ref().expect("Write/update record operand")
        );
        Some(
            program
                .record_symbols(i.target_scope.as_deref())?
                .keys()
                .filter_map(|name| {
                    name.strip_prefix(&prefix)
                        .map(|field| (field.into(), scope.get(frame, name)))
                })
                .collect(),
        )
    } else {
        None
    };
    let mut key_nulls = BTreeSet::new();
    let (owner, indicators) = input.key_indicators(i)?;
    if !indicators.is_empty() && owner != scope.name {
        return Err(fail(
            i.span,
            "Nullable key operands are not in the active lexical scope",
        ));
    }
    for (index, indicator) in indicators {
        match scope.get(frame, &indicator) {
            Value::Number(n) if n.scale == 0 && n.coefficient == 0 => (),
            Value::Number(n) if n.scale == 0 && n.coefficient == -1 => {
                key_nulls.insert(index);
            }
            _ => {
                return Err(fail(
                    i.span,
                    "Search NULL indicator requires exact -1 or0; no I/O sent",
                ));
            }
        }
    }
    if let Some(row) = input.operate_nullable_keys(i, keys, record, &key_nulls)? {
        let target = i.target.as_ref().expect("Read has a target");
        // Bind validated the complete layout before either execution backend.
        for (name, value) in row {
            scope.put(frame, &format!("{target}.{name}"), value);
        }
    }
    Ok(())
}
pub(crate) fn dispatch_sql<E>(
    program: &Program,
    frame: &mut HostFrame,
    scope: &mut Scope,
    instruction: &SqlInstruction,
    dispatch: &mut impl FnMut(&SqlInstruction, &mut HostFrame) -> Result<(), E>,
) -> Result<(), BodyError<E>> {
    let expected = scope.view(program, frame);
    let mut view = expected.clone();
    let result = dispatch(instruction, &mut view);
    if !same_view(&view, &expected) {
        if let Err(error) = result {
            return Err(BodyError::Sql {
                line: instruction.line(),
                column: instruction.column(),
                error,
            });
        }
        return Err(BodyError::Rpg(fail(
            instruction.span(),
            "SQL dispatcher changed the lexical host frame schema/context",
        )));
    }
    // Public setters and row binding synchronize aliases. Verify before any
    // real host is changed, including when the SQL callback returned an error.
    let mut changed: BTreeMap<PlaceId, (Place, Value)> = BTreeMap::new();
    for (n, value) in &view.inner.values {
        if expected.inner.values[n] != *value {
            let place = scope.place(n);
            let key = place.id();
            if changed.get(&key).is_some_and(|(_, v)| v != value) {
                return Err(BodyError::Rpg(fail(
                    instruction.span(),
                    "Conflicting writes through SQL host aliases",
                )));
            }
            changed.insert(key, (place, value.clone()));
        }
    }
    for (_, (place, value)) in changed {
        place.put(frame, value);
    }
    result.map_err(|error| BodyError::Sql {
        line: instruction.line(),
        column: instruction.column(),
        error,
    })
}
struct Engine<'a, 'd, 'i, F> {
    program: &'a Program,
    frame: &'a mut HostFrame,
    dispatch: &'a mut F,
    input: Option<&'i mut dyn crate::io::RecordFiles>,
    budget: Budget,
    debug: Option<&'d mut dyn crate::debug::Hooks>,
}
impl<F, E> Engine<'_, '_, '_, F>
where
    F: FnMut(&SqlInstruction, &mut HostFrame) -> Result<(), E>,
{
    fn observe(&mut self, at: Span, scope: &Scope) -> Result<(), BodyError<E>> {
        if let Some(debug) = self.debug.as_deref_mut()
            && debug.wants_snapshot(at)
        {
            let view = scope.view(self.program, self.frame);
            debug
                .paused(
                    at,
                    view,
                    self.frame.inner.clone(),
                    self.input
                        .as_deref()
                        .map(|files| files.statuses())
                        .unwrap_or_default(),
                )
                .map_err(BodyError::Rpg)?;
        }
        Ok(())
    }
    fn local<T>(&self, error: Diagnostic) -> Result<T, BodyError<E>> {
        Err(BodyError::Rpg(error))
    }
    fn eval(&mut self, expr: &Expr, scope: &mut Scope) -> Result<Value, BodyError<E>> {
        match &expr.kind {
            ExprKind::Literal(v) => Ok(v.clone()),
            ExprKind::FileStatus { file, status, .. } => self
                .input
                .as_ref()
                .map(|i| Value::Boolean(i.status(file, *status)))
                .ok_or_else(|| BodyError::Rpg(fail(expr.span, "File input is not connected"))),
            ExprKind::Variable(n) => Ok(scope.get(self.frame, n)),
            ExprKind::Call { name, args } => {
                self.budget.tick(expr.span).map_err(BodyError::Rpg)?;
                self.call(name, args, expr.span, scope)?
                    .ok_or_else(|| BodyError::Rpg(fail(expr.span, "Void procedure in expression")))
            }
            ExprKind::Unary(op, value) => match (op, self.eval(value, scope)?) {
                (&"NOT", Value::Boolean(b)) => Ok(Value::Boolean(!b)),
                (&"+", v) => Ok(v),
                (&"-", Value::Number(n)) => Ok(Value::Number(Number {
                    coefficient: n.coefficient.checked_neg().ok_or_else(|| {
                        BodyError::Rpg(fail(expr.span, "Decimal intermediate overflow"))
                    })?,
                    scale: n.scale,
                })),
                _ => self.local(fail(expr.span, "Invalid unary operation")),
            },
            ExprKind::Binary(op, a, b) => {
                let a = self.eval(a, scope)?;
                if (*op == "AND" && a == Value::Boolean(false))
                    || (*op == "OR" && a == Value::Boolean(true))
                {
                    return Ok(a);
                }
                let b = self.eval(b, scope)?;
                if matches!(*op, "+" | "-" | "*") {
                    let (Value::Number(a), Value::Number(b)) = (a, b) else {
                        return self.local(fail(expr.span, "Expected numbers"));
                    };
                    return arithmetic(op, a, b, expr.span)
                        .map(Value::Number)
                        .map_err(BodyError::Rpg);
                }
                if matches!(*op, "AND" | "OR") {
                    return Ok(b);
                }
                let order = match (a, b) {
                    (Value::Number(a), Value::Number(b)) => compare(a, b),
                    (Value::Text(a), Value::Text(b)) => {
                        a.trim_end_matches(' ').cmp(b.trim_end_matches(' '))
                    }
                    (Value::Boolean(a), Value::Boolean(b)) => a.cmp(&b),
                    _ => return self.local(fail(expr.span, "Comparison type mismatch")),
                };
                Ok(Value::Boolean(match *op {
                    "=" => order == Ordering::Equal,
                    "<>" => order != Ordering::Equal,
                    "<" => order == Ordering::Less,
                    "<=" => order != Ordering::Greater,
                    ">" => order == Ordering::Greater,
                    ">=" => order != Ordering::Less,
                    _ => return self.local(fail(expr.span, "Unknown comparison")),
                }))
            }
        }
    }
    fn test(&mut self, e: &Expr, s: &mut Scope) -> Result<bool, BodyError<E>> {
        match self.eval(e, s)? {
            Value::Boolean(b) => Ok(b),
            _ => self.local(fail(e.span, "Control flow requires an indicator")),
        }
    }
    fn call(
        &mut self,
        name: &str,
        args: &[Expr],
        at: Span,
        caller: &mut Scope,
    ) -> Result<Option<Value>, BodyError<E>> {
        let proc = self
            .program
            .procedures
            .iter()
            .find(|p| p.name == name)
            .ok_or_else(|| BodyError::Rpg(fail(at, "Unknown internal procedure")))?;
        let mut local = Scope {
            symbols: proc.locals.clone(),
            result: proc.result,
            name: Some(proc.name.clone()),
            lease: Some(Rc::new(Cell::new(true))),
            readonly: proc
                .modes
                .iter()
                .filter(|(_, m)| **m == crate::Passing::Const)
                .map(|(n, _)| n.clone())
                .collect(),
            values: BTreeMap::new(),
        };
        for (n, s) in &proc.locals {
            local.values.insert(
                n.clone(),
                Place::Local(Rc::new(RefCell::new(s.initial.clone()))),
            );
        }
        for (arg, param) in args.iter().zip(&proc.parameters) {
            let mode = proc.modes[param];
            let kind = proc.locals[param].kind;
            let alias = match &arg.kind {
                ExprKind::Variable(n)
                    if mode != crate::Passing::Value && caller.kind(self.program, n) == kind =>
                {
                    Some(caller.place(n))
                }
                _ => None,
            };
            let place = if let Some(alias) = alias {
                alias
            } else {
                let value = self.eval(arg, caller)?;
                let value = coerce(kind, value, arg.span).map_err(BodyError::Rpg)?;
                Place::Local(Rc::new(RefCell::new(value)))
            };
            local.values.insert(param.clone(), place);
        }
        self.budget.enter(at).map_err(BodyError::Rpg)?;
        if let Some(debug) = self.debug.as_deref_mut() {
            debug.enter(name, at);
        }
        let result = self.run(&proc.body, &mut local);
        if let Some(debug) = self.debug.as_deref_mut() {
            debug.leave();
        }
        self.budget.leave();
        match result? {
            Flow::Next => Ok(None),
            Flow::Return(v) => Ok(v),
            _ => self.local(fail(at, "Loop control cannot escape a procedure")),
        }
    }
    fn sql(&mut self, instruction: &SqlInstruction, scope: &mut Scope) -> Result<(), BodyError<E>> {
        dispatch_sql(self.program, self.frame, scope, instruction, self.dispatch)
    }
    fn run(&mut self, body: &[Statement], scope: &mut Scope) -> Result<Flow, BodyError<E>> {
        for s in body {
            self.budget
                .tick(statement_span(s))
                .map_err(BodyError::Rpg)?;
            if !matches!(s, Statement::Loop { .. }) {
                self.observe(statement_span(s), scope)?;
            }
            match s {
                Statement::Sql(i) => self.sql(i, scope)?,
                Statement::Input(i) => {
                    let mut keys = vec![];
                    for key in &i.key {
                        keys.push(self.eval(key, scope)?);
                    }
                    let input = self.input.as_mut().ok_or_else(|| {
                        BodyError::Rpg(fail(i.span, "File input is not connected"))
                    })?;
                    dispatch_record(self.program, self.frame, scope, &mut **input, i, keys)
                        .map_err(BodyError::Rpg)?;
                }
                Statement::Assign {
                    name,
                    op,
                    value,
                    span,
                } => {
                    let mut value = self.eval(value, scope)?;
                    if *op != "=" {
                        let (Value::Number(a), Value::Number(b)) =
                            (scope.get(self.frame, name), value)
                        else {
                            return self.local(fail(*span, "Compound assignment requires numbers"));
                        };
                        value = Value::Number(
                            arithmetic(&op[..1], a, b, *span).map_err(BodyError::Rpg)?,
                        );
                    }
                    let value = coerce(scope.kind(self.program, name), value, *span)
                        .map_err(BodyError::Rpg)?;
                    scope.put(self.frame, name, value);
                }
                Statement::If { condition, yes, no } => {
                    let branch = if self.test(condition, scope)? {
                        yes
                    } else {
                        no
                    };
                    let flow = self.run(branch, scope)?;
                    if flow != Flow::Next {
                        return Ok(flow);
                    }
                }
                Statement::Loop {
                    condition,
                    until,
                    body,
                    span,
                } => loop {
                    if !until {
                        self.budget.tick(*span).map_err(BodyError::Rpg)?;
                        self.observe(*span, scope)?;
                        if !self.test(condition, scope)? {
                            break;
                        }
                    }
                    match self.run(body, scope)? {
                        f @ Flow::Return(_) => return Ok(f),
                        Flow::Leave => break,
                        Flow::Next | Flow::Iterate => (),
                    }
                    if *until {
                        self.budget.tick(*span).map_err(BodyError::Rpg)?;
                        self.observe(*span, scope)?;
                        if self.test(condition, scope)? {
                            break;
                        }
                    }
                },
                Statement::Call {
                    name,
                    args,
                    target,
                    span,
                } => {
                    let result = self.call(name, args, *span, scope)?;
                    match (target, result) {
                        (Some(n), Some(v)) => {
                            let v = coerce(scope.kind(self.program, n), v, *span)
                                .map_err(BodyError::Rpg)?;
                            scope.put(self.frame, n, v);
                        }
                        (None, None) => (),
                        _ => return self.local(fail(*span, "Incompatible procedure result")),
                    }
                }
                Statement::Return { value, span } => {
                    let value = if let Some(v) = value {
                        Some(self.eval(v, scope)?)
                    } else {
                        None
                    };
                    let result = match (scope.result, value) {
                        (Some(k), Some(v)) => Some(coerce(k, v, *span).map_err(BodyError::Rpg)?),
                        (None, None) => None,
                        _ => return self.local(fail(*span, "Incompatible RETURN value")),
                    };
                    return Ok(Flow::Return(result));
                }
                Statement::Leave(_) => return Ok(Flow::Leave),
                Statement::Iterate(_) => return Ok(Flow::Iterate),
            }
        }
        Ok(Flow::Next)
    }
}
pub(crate) fn validate_frame(p: &Program, f: &HostFrame) -> Result<(), Diagnostic> {
    if f.scope.is_some()
        || p.symbols.len() != f.inner.symbols.len()
        || !p.symbols.iter().all(|(n, s)| {
            f.inner
                .symbols
                .get(n)
                .is_some_and(|other| s.kind == other.kind)
        })
    {
        return Err(fail(
            Span::START,
            "Host frame does not match the complete global program declarations",
        ));
    }
    Ok(())
}
pub(crate) fn execute_sql<E>(
    program: &Program,
    frame: &mut HostFrame,
    limits: crate::ExecutionLimits,
    dispatch: &mut impl FnMut(&SqlInstruction, &mut HostFrame) -> Result<(), E>,
) -> Result<(), BodyError<E>> {
    execute_sql_records(program, frame, limits, None, dispatch)
}
pub(crate) fn execute_sql_records<E>(
    program: &Program,
    frame: &mut HostFrame,
    limits: crate::ExecutionLimits,
    input: Option<&mut dyn crate::io::RecordFiles>,
    dispatch: &mut impl FnMut(&SqlInstruction, &mut HostFrame) -> Result<(), E>,
) -> Result<(), BodyError<E>> {
    execute_sql_records_debug(program, frame, limits, input, dispatch, None)
}
pub(crate) fn execute_sql_records_debug<E>(
    program: &Program,
    frame: &mut HostFrame,
    limits: crate::ExecutionLimits,
    input: Option<&mut dyn crate::io::RecordFiles>,
    dispatch: &mut impl FnMut(&SqlInstruction, &mut HostFrame) -> Result<(), E>,
    debug: Option<&mut dyn crate::debug::Hooks>,
) -> Result<(), BodyError<E>> {
    if !program.files.is_empty() && input.is_none() {
        return Err(fail(
            Span::START,
            "SQL record body requires explicitly bound records",
        )
        .into());
    }
    validate_frame(program, frame).map_err(BodyError::Rpg)?;
    let budget = Budget::new(limits).map_err(BodyError::Rpg)?;
    Engine {
        program,
        frame,
        dispatch,
        input,
        budget,
        debug,
    }
    .run(&program.body, &mut Scope::default())
    .map(|_| ())
}
pub(crate) fn initialize(
    program: &Program,
    inputs: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, Value>, Diagnostic> {
    let mut values = program
        .symbols
        .iter()
        .map(|(name, s)| (name.clone(), s.initial.clone()))
        .collect::<BTreeMap<_, _>>();
    let mut seen = BTreeSet::new();
    for (name, text) in inputs {
        let name =
            normalize(name).ok_or_else(|| fail(Span::START, "Invalid input variable name"))?;
        if !seen.insert(name.clone()) {
            return Err(fail(Span::START, format!("Duplicate input {name}")));
        }
        let symbol = program
            .symbols
            .get(&name)
            .ok_or_else(|| fail(Span::START, format!("Unknown input {name}")))?;
        values.insert(name, input(symbol.kind, text, symbol.span)?);
    }
    Ok(values)
}

pub(crate) fn detached_frame(
    program: &Program,
    inputs: &BTreeMap<String, String>,
    limits: crate::ExecutionLimits,
) -> Result<(HostFrame, Budget), Diagnostic> {
    if let Some(decl) = program.files.values().next() {
        return Err(fail(
            decl.span,
            "File input requires an explicitly bound io::InputSession",
        ));
    }
    if let Some(sql) = crate::sql::instructions(program).first() {
        return Err(fail(
            sql.span(),
            "SQL execution is not connected; cannot execute a precompiled program",
        ));
    }
    let budget = Budget::new(limits)?;
    Ok((
        HostFrame::new(Execution {
            symbols: program.symbols.clone(),
            values: initialize(program, inputs)?,
        }),
        budget,
    ))
}
pub(crate) fn run_detached(
    program: &Program,
    frame: &mut HostFrame,
    budget: Budget,
    debug: Option<&mut dyn crate::debug::Hooks>,
) -> Result<(), Diagnostic> {
    let mut disconnected = |s: &SqlInstruction, _: &mut HostFrame| -> Result<(), Diagnostic> {
        Err(fail(s.span(), "SQL execution is not connected"))
    };
    Engine {
        program,
        frame,
        dispatch: &mut disconnected,
        input: None,
        budget,
        debug,
    }
    .run(&program.body, &mut Scope::default())
    .map_err(|e| match e {
        BodyError::Rpg(d) | BodyError::Sql { error: d, .. } => d,
    })
    .map(|_| ())
}
pub(crate) fn execute(
    program: &Program,
    inputs: &BTreeMap<String, String>,
    limits: crate::ExecutionLimits,
) -> Result<Execution, Diagnostic> {
    let (mut frame, budget) = detached_frame(program, inputs, limits)?;
    run_detached(program, &mut frame, budget, None)?;
    Ok(frame.inner)
}

pub(crate) fn execute_input(
    program: &Program,
    frame: &mut HostFrame,
    limits: crate::ExecutionLimits,
    input: &mut dyn crate::io::RecordFiles,
) -> Result<(), Diagnostic> {
    execute_input_debug(program, frame, limits, input, None)
}

pub(crate) fn execute_input_debug(
    program: &Program,
    frame: &mut HostFrame,
    limits: crate::ExecutionLimits,
    input: &mut dyn crate::io::RecordFiles,
    debug: Option<&mut dyn crate::debug::Hooks>,
) -> Result<(), Diagnostic> {
    if let Some(sql) = crate::sql::instructions(program).first() {
        return Err(fail(
            sql.span(),
            "SQL record body requires an explicit SQL dispatcher",
        ));
    }
    validate_frame(program, frame)?;
    let budget = Budget::new(limits)?;
    let mut disconnected = |s: &SqlInstruction, _: &mut HostFrame| -> Result<(), Diagnostic> {
        Err(fail(
            s.span(),
            "SQL and record input are not combined in this profile",
        ))
    };
    Engine {
        program,
        frame,
        dispatch: &mut disconnected,
        input: Some(input),
        budget,
        debug,
    }
    .run(&program.body, &mut Scope::default())
    .map_err(|e| match e {
        BodyError::Rpg(d) | BodyError::Sql { error: d, .. } => d,
    })
    .map(|_| ())
}
