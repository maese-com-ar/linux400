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
fn eval(
    expr: &Expr,
    values: &BTreeMap<String, Value>,
    locals: &BTreeMap<String, Value>,
) -> Result<Value, Diagnostic> {
    match &expr.kind {
        ExprKind::Literal(v) => Ok(v.clone()),
        ExprKind::Variable(name) => Ok(locals.get(name).unwrap_or_else(|| &values[name]).clone()),
        ExprKind::Unary(op, value) => match (op, eval(value, values, locals)?) {
            (&"NOT", Value::Boolean(b)) => Ok(Value::Boolean(!b)),
            (&"+", v) => Ok(v),
            (&"-", Value::Number(n)) => Ok(Value::Number(Number {
                coefficient: n
                    .coefficient
                    .checked_neg()
                    .ok_or_else(|| fail(expr.span, "Decimal intermediate overflow"))?,
                scale: n.scale,
            })),
            _ => Err(fail(expr.span, "Invalid unary operation")),
        },
        ExprKind::Binary(op, left, right) => {
            let a = eval(left, values, locals)?;
            if (*op == "AND" && a == Value::Boolean(false))
                || (*op == "OR" && a == Value::Boolean(true))
            {
                return Ok(a);
            }
            let b = eval(right, values, locals)?;
            if matches!(*op, "+" | "-" | "*") {
                let (Value::Number(a), Value::Number(b)) = (a, b) else {
                    return Err(fail(expr.span, "Expected numbers"));
                };
                return Ok(Value::Number(arithmetic(op, a, b, expr.span)?));
            }
            if matches!(*op, "AND" | "OR") {
                return Ok(b);
            }
            let ordering = match (a, b) {
                (Value::Number(a), Value::Number(b)) => compare(a, b),
                (Value::Text(a), Value::Text(b)) => {
                    a.trim_end_matches(' ').cmp(b.trim_end_matches(' '))
                }
                (Value::Boolean(a), Value::Boolean(b)) => a.cmp(&b),
                _ => return Err(fail(expr.span, "Comparison type mismatch")),
            };
            Ok(Value::Boolean(match *op {
                "=" => ordering == Ordering::Equal,
                "<>" => ordering != Ordering::Equal,
                "<" => ordering == Ordering::Less,
                "<=" => ordering != Ordering::Greater,
                ">" => ordering == Ordering::Greater,
                ">=" => ordering != Ordering::Less,
                _ => return Err(fail(expr.span, "Unknown comparison")),
            }))
        }
    }
}
#[derive(PartialEq, Eq)]
enum Flow {
    Next,
    Leave,
    Iterate,
    Return(Option<Value>),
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
fn statement_span(s: &Statement) -> Span {
    match s {
        Statement::Sql(s) => s.span(),
        Statement::Assign { span, .. }
        | Statement::Loop { span, .. }
        | Statement::Call { span, .. } => *span,
        Statement::If { condition, .. } => condition.span,
        Statement::Leave(at) | Statement::Iterate(at) | Statement::Return { span: at, .. } => *at,
    }
}
fn condition(expr: &Expr, frame: &HostFrame, scope: &Scope) -> Result<bool, Diagnostic> {
    match eval(expr, &frame.inner.values, &scope.values)? {
        Value::Boolean(b) => Ok(b),
        _ => Err(fail(expr.span, "Control flow requires an indicator")),
    }
}
#[derive(Default)]
struct Scope {
    symbols: BTreeMap<String, crate::Symbol>,
    values: BTreeMap<String, Value>,
    result: Option<Type>,
}
impl Scope {
    fn kind(&self, program: &Program, name: &str) -> Type {
        self.symbols
            .get(name)
            .unwrap_or_else(|| &program.symbols[name])
            .kind
    }
    fn get(&self, frame: &HostFrame, name: &str) -> Value {
        self.values
            .get(name)
            .unwrap_or_else(|| &frame.inner.values[name])
            .clone()
    }
    fn put(&mut self, frame: &mut HostFrame, name: &str, value: Value) {
        if self.symbols.contains_key(name) {
            self.values.insert(name.into(), value);
        } else {
            frame.inner.values.insert(name.into(), value);
        }
    }
}
fn run<E>(
    body: &[Statement],
    program: &Program,
    frame: &mut HostFrame,
    dispatch: &mut impl FnMut(&SqlInstruction, &mut HostFrame) -> Result<(), E>,
    budget: &mut Budget,
    scope: &mut Scope,
) -> Result<Flow, BodyError<E>> {
    for statement in body {
        budget
            .tick(statement_span(statement))
            .map_err(BodyError::Rpg)?;
        match statement {
            Statement::Sql(instruction) => {
                dispatch(instruction, frame).map_err(|error| BodyError::Sql {
                    line: instruction.line(),
                    column: instruction.column(),
                    error,
                })?;
                validate_frame(program, frame).map_err(BodyError::Rpg)?;
            }
            Statement::Assign {
                name,
                op,
                value,
                span,
            } => {
                let calculate = (|| {
                    let mut result = eval(value, &frame.inner.values, &scope.values)?;
                    if *op != "=" {
                        let (Value::Number(a), Value::Number(b)) = (scope.get(frame, name), result)
                        else {
                            return Err(fail(*span, "Compound assignment requires numbers"));
                        };
                        result = Value::Number(arithmetic(&op[..1], a, b, *span)?);
                    }
                    coerce(scope.kind(program, name), result, *span)
                })();
                let result = calculate.map_err(BodyError::Rpg)?;
                scope.put(frame, name, result);
            }
            Statement::If {
                condition: expr,
                yes,
                no,
            } => {
                let test = condition(expr, frame, scope).map_err(BodyError::Rpg)?;
                let flow = run(
                    if test { yes } else { no },
                    program,
                    frame,
                    dispatch,
                    budget,
                    scope,
                )?;
                if flow != Flow::Next {
                    return Ok(flow);
                }
            }
            Statement::Loop {
                condition: expr,
                until,
                body,
                span,
            } => loop {
                if !until {
                    budget.tick(*span).map_err(BodyError::Rpg)?;
                    if !condition(expr, frame, scope).map_err(BodyError::Rpg)? {
                        break;
                    }
                }
                match run(body, program, frame, dispatch, budget, scope)? {
                    flow @ Flow::Return(_) => return Ok(flow),
                    Flow::Leave => break,
                    Flow::Next | Flow::Iterate => (),
                }
                if *until {
                    budget.tick(*span).map_err(BodyError::Rpg)?;
                    if condition(expr, frame, scope).map_err(BodyError::Rpg)? {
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
                let procedure = program
                    .procedures
                    .iter()
                    .find(|p| p.name == *name)
                    .ok_or_else(|| BodyError::Rpg(fail(*span, "Unknown internal procedure")))?;
                let values = args
                    .iter()
                    .zip(&procedure.parameters)
                    .map(|(arg, name)| {
                        coerce(
                            procedure.locals[name].kind,
                            eval(arg, &frame.inner.values, &scope.values)?,
                            arg.span,
                        )
                    })
                    .collect::<Result<Vec<_>, Diagnostic>>()
                    .map_err(BodyError::Rpg)?;
                let mut local = Scope {
                    symbols: procedure.locals.clone(),
                    result: procedure.result,
                    values: procedure
                        .locals
                        .iter()
                        .map(|(n, s)| (n.clone(), s.initial.clone()))
                        .collect(),
                };
                for (name, value) in procedure.parameters.iter().zip(values) {
                    local.values.insert(name.clone(), value);
                }
                budget.enter(*span).map_err(BodyError::Rpg)?;
                let result = run(
                    &procedure.body,
                    program,
                    frame,
                    dispatch,
                    budget,
                    &mut local,
                );
                budget.leave();
                let result = match result? {
                    Flow::Next => None,
                    Flow::Return(value) => value,
                    _ => {
                        return Err(BodyError::Rpg(fail(
                            *span,
                            "Loop control cannot escape a procedure",
                        )));
                    }
                };
                match (procedure.result, result, target) {
                    (None, None, None) => (),
                    (Some(kind), Some(value), Some(target)) => {
                        let value = coerce(kind, value, *span)
                            .and_then(|v| coerce(scope.kind(program, target), v, *span))
                            .map_err(BodyError::Rpg)?;
                        scope.put(frame, target, value);
                    }
                    _ => {
                        return Err(BodyError::Rpg(fail(
                            *span,
                            "Procedure result is missing or incompatible",
                        )));
                    }
                }
            }
            Statement::Leave(_) => return Ok(Flow::Leave),
            Statement::Iterate(_) => return Ok(Flow::Iterate),
            Statement::Return { value, span } => {
                let result = value
                    .as_ref()
                    .map(|v| eval(v, &frame.inner.values, &scope.values))
                    .transpose()
                    .map_err(BodyError::Rpg)?;
                let result = match (scope.result, result) {
                    (Some(kind), Some(value)) => {
                        Some(coerce(kind, value, *span).map_err(BodyError::Rpg)?)
                    }
                    (None, None) => None,
                    _ => return Err(BodyError::Rpg(fail(*span, "Incompatible RETURN value"))),
                };
                return Ok(Flow::Return(result));
            }
        }
    }
    Ok(Flow::Next)
}

fn validate_frame(program: &Program, frame: &HostFrame) -> Result<(), Diagnostic> {
    if program.symbols.len() != frame.inner.symbols.len()
        || !program.symbols.iter().all(|(name, s)| {
            frame
                .inner
                .symbols
                .get(name)
                .is_some_and(|f| f.kind == s.kind)
        })
    {
        return Err(fail(
            Span::START,
            "Host frame does not match the complete program declarations",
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
    validate_frame(program, frame).map_err(BodyError::Rpg)?;
    let mut budget = Budget::new(limits).map_err(BodyError::Rpg)?;
    run(
        &program.body,
        program,
        frame,
        dispatch,
        &mut budget,
        &mut Scope::default(),
    )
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
pub(crate) fn execute(
    program: &Program,
    inputs: &BTreeMap<String, String>,
    limits: crate::ExecutionLimits,
) -> Result<Execution, Diagnostic> {
    if let Some(plan) = crate::sql::instructions(program).first() {
        return Err(fail(
            plan.span(),
            "SQL execution is not connected; cannot execute a precompiled program",
        ));
    }
    let mut budget = Budget::new(limits)?;
    let mut frame = HostFrame {
        inner: Execution {
            symbols: program.symbols.clone(),
            values: initialize(program, inputs)?,
        },
    };
    let mut disconnected =
        |instruction: &SqlInstruction, _: &mut HostFrame| -> Result<(), Diagnostic> {
            Err(fail(
                instruction.span(),
                "SQL execution is not connected; ordinary execution cannot dispatch SQL",
            ))
        };
    run(
        &program.body,
        program,
        &mut frame,
        &mut disconnected,
        &mut budget,
        &mut Scope::default(),
    )
    .map_err(|e| match e {
        BodyError::Rpg(e) | BodyError::Sql { error: e, .. } => e,
    })?;
    Ok(frame.inner)
}
