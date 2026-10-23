use crate::{Class, Diagnostic, Expr, ExprKind, Program, Span, Statement, Type, Value, runtime};
use std::{collections::BTreeMap, fmt::Write};

fn site(at: Span) -> String {
    format!("native::Site::new({}, {})", at.line, at.column)
}
fn kind(t: Type) -> String {
    match t {
        Type::Character(n) => format!("native::Kind::Character({n})"),
        Type::Packed(d) => format!("native::Kind::Packed({}, {})", d.precision(), d.scale()),
        Type::Indicator => "native::Kind::Indicator".into(),
        Type::Integer16 => "native::Kind::Integer16".into(),
    }
}
fn family(t: Type) -> &'static str {
    match t {
        Type::Character(_) => "character",
        Type::Packed(_) | Type::Integer16 => "decimal",
        Type::Indicator => "indicator",
    }
}
fn expression(expr: &Expr, names: &BTreeMap<String, String>) -> String {
    let at = site(expr.span);
    match &expr.kind {
        ExprKind::Literal(Value::Text(s)) => format!("{s:?}.to_string()"),
        ExprKind::Literal(Value::Number(n)) => {
            format!("native::number({}i128, {}, {at})?", n.coefficient, n.scale)
        }
        ExprKind::Literal(Value::Boolean(b)) => b.to_string(),
        ExprKind::Variable(name) => {
            let n = &names[name];
            if expr.class == Class::Text {
                format!("({n}).clone()")
            } else {
                n.clone()
            }
        }
        ExprKind::Unary(op, value) => {
            let value = expression(value, names);
            match *op {
                "NOT" => format!("(!{value})"),
                "-" => format!("native::negate({value}, {at})?"),
                "+" => value,
                _ => unreachable!("typed unary"),
            }
        }
        ExprKind::Binary(op, left, right) => {
            let a = expression(left, names);
            let b = expression(right, names);
            match *op {
                "+" => format!("native::add({a}, {b}, {at})?"),
                "-" => format!("native::subtract({a}, {b}, {at})?"),
                "*" => format!("native::multiply({a}, {b}, {at})?"),
                "AND" => format!("({a} && {b})"),
                "OR" => format!("({a} || {b})"),
                _ => {
                    if left.class == Class::Boolean {
                        let operator = if *op == "=" { "==" } else { "!=" };
                        return format!("({a} {operator} {b})");
                    }
                    let compare = if left.class == Class::Number {
                        format!("native::compare({a}, {b})")
                    } else {
                        format!("({a}).trim_end_matches(' ').cmp(({b}).trim_end_matches(' '))")
                    };
                    let (operator, ordering) = match *op {
                        "=" => ("==", "Equal"),
                        "<>" => ("!=", "Equal"),
                        "<" => ("==", "Less"),
                        "<=" => ("!=", "Greater"),
                        ">" => ("==", "Greater"),
                        ">=" => ("!=", "Less"),
                        _ => unreachable!("typed comparison"),
                    };
                    format!("({compare} {operator} std::cmp::Ordering::{ordering})")
                }
            }
        }
    }
}
fn bare_expression(expr: &Expr, names: &BTreeMap<String, String>) -> String {
    let mut text = expression(expr, names);
    if matches!(
        &expr.kind,
        ExprKind::Unary("NOT", _)
            | ExprKind::Binary("AND" | "OR" | "=" | "<>" | "<" | "<=" | ">" | ">=", _, _)
    ) {
        text.remove(0);
        text.pop();
    }
    text
}
// Abstract exits from this sequence: fallthrough=1, LEAVE=2, ITER=4, RETURN=8.
// A one-iteration RPG group can be a labeled block without losing its step sites.
fn exits(body: &[Statement]) -> u8 {
    let mut result = 1;
    for s in body {
        if result & 1 == 0 {
            break;
        }
        let next = match s {
            Statement::Leave(_) => 2,
            Statement::Iterate(_) => 4,
            Statement::Return { .. } => 8,
            Statement::If { yes, no, .. } => exits(yes) | exits(no),
            Statement::Loop { body, .. } => 1 | (exits(body) & 8),
            _ => 1,
        };
        result = (result & !1) | next;
    }
    result
}

fn rust_type(kind: Type) -> &'static str {
    match kind {
        Type::Character(_) => "String",
        Type::Indicator => "bool",
        _ => "native::Decimal",
    }
}
fn coerced(kind: Type, value: String, at: Span) -> String {
    let at = site(at);
    match kind {
        Type::Character(n) => format!("native::character({value}, {n}, {at})?"),
        Type::Packed(d) => format!(
            "native::packed({value}, {}, {}, {at})?",
            d.precision(),
            d.scale()
        ),
        Type::Integer16 => format!("native::integer16({value}, {at})?"),
        Type::Indicator => value,
    }
}
fn literal(value: &Value) -> String {
    match value {
        Value::Text(v) => format!("{v:?}.to_string()"),
        Value::Boolean(v) => v.to_string(),
        Value::Number(n) => format!(
            "native::number({}i128, {}, native::Site::new(1,1))?",
            n.coefficient, n.scale
        ),
    }
}
struct Lower<'a> {
    program: &'a Program,
    names: BTreeMap<String, String>,
    types: BTreeMap<String, Type>,
    result: Option<Type>,
    label: usize,
}
impl Lower<'_> {
    fn body(
        &mut self,
        out: &mut String,
        statements: &[Statement],
        depth: usize,
        labels: Option<(usize, usize)>,
    ) {
        let pad = "    ".repeat(depth);
        for statement in statements {
            let at = match statement {
                Statement::Assign { span, .. }
                | Statement::Call { span, .. }
                | Statement::Loop { span, .. }
                | Statement::Return { span, .. }
                | Statement::Leave(span)
                | Statement::Iterate(span) => *span,
                Statement::If { condition, .. } => condition.span,
                Statement::Sql(_) => unreachable!("SQL is rejected before lowering"),
            };
            writeln!(out, "{pad}_budget.step({})?;", site(at)).unwrap();
            match statement {
                Statement::Assign {
                    name,
                    op,
                    value,
                    span,
                } => {
                    let target = &self.names[name];
                    let mut rhs = expression(value, &self.names);
                    if *op != "=" {
                        let fun = match *op {
                            "+=" => "add",
                            "-=" => "subtract",
                            "*=" => "multiply",
                            _ => unreachable!(),
                        };
                        rhs = format!("native::{fun}({target}, {rhs}, {})?", site(*span));
                    }
                    writeln!(
                        out,
                        "{pad}{target} = {};",
                        coerced(self.types[name], rhs, *span)
                    )
                    .unwrap();
                }
                Statement::If { condition, yes, no } => {
                    writeln!(out, "{pad}if {} {{", expression(condition, &self.names)).unwrap();
                    self.body(out, yes, depth + 1, labels);
                    if !no.is_empty() {
                        writeln!(out, "{pad}}} else {{").unwrap();
                        self.body(out, no, depth + 1, labels);
                    }
                    writeln!(out, "{pad}}}").unwrap();
                }
                Statement::Loop {
                    condition,
                    until,
                    body,
                    span,
                } => {
                    let id = self.label;
                    self.label += 1;
                    let once = exits(body) & 5 == 0
                        || matches!(
                            (&condition.kind, until),
                            (ExprKind::Literal(Value::Boolean(false)), false)
                                | (ExprKind::Literal(Value::Boolean(true)), true)
                        );
                    writeln!(out, "{pad}'loop{id}: {}{{", if once { "" } else { "loop " }).unwrap();
                    if !until {
                        writeln!(
                            out,
                            "{pad}    _budget.step({})?;\n{pad}    if !({}) {{ break 'loop{id}; }}",
                            site(*span),
                            bare_expression(condition, &self.names)
                        )
                        .unwrap();
                    }
                    writeln!(out, "{pad}    'iteration{id}: {{").unwrap();
                    self.body(out, body, depth + 2, Some((id, id)));
                    writeln!(out, "{pad}    }}").unwrap();
                    if *until {
                        writeln!(
                            out,
                            "{pad}    _budget.step({})?;\n{pad}    if {} {{ break 'loop{id}; }}",
                            site(*span),
                            expression(condition, &self.names)
                        )
                        .unwrap();
                    }
                    writeln!(out, "{pad}}}").unwrap();
                }
                Statement::Leave(_) => writeln!(
                    out,
                    "{pad}break 'loop{};",
                    labels.expect("validated loop").0
                )
                .unwrap(),
                Statement::Iterate(_) => writeln!(
                    out,
                    "{pad}break 'iteration{};",
                    labels.expect("validated loop").1
                )
                .unwrap(),
                Statement::Return { value, span } => match (self.result, value) {
                    (Some(kind), Some(expr)) => {
                        let value = coerced(kind, bare_expression(expr, &self.names), *span);
                        if let Some(result) = value.strip_suffix('?') {
                            writeln!(out, "{pad}return {result};").unwrap();
                        } else {
                            writeln!(out, "{pad}return Ok({value});").unwrap();
                        }
                    }
                    (None, None) => writeln!(out, "{pad}return Ok(());").unwrap(),
                    _ => unreachable!("validated return"),
                },
                Statement::Call {
                    name,
                    args,
                    target,
                    span,
                } => {
                    let id = self
                        .program
                        .procedures
                        .iter()
                        .position(|p| p.name == *name)
                        .expect("validated call");
                    let proc = &self.program.procedures[id];
                    writeln!(out, "{pad}{{").unwrap();
                    for (n, (arg, param)) in args.iter().zip(&proc.parameters).enumerate() {
                        writeln!(
                            out,
                            "{pad}    let _arg{n} = {};",
                            coerced(
                                proc.locals[param].kind,
                                expression(arg, &self.names),
                                arg.span
                            )
                        )
                        .unwrap();
                    }
                    writeln!(out, "{pad}    _budget.enter({})?;", site(*span)).unwrap();
                    let args = (0..args.len())
                        .map(|n| format!(", _arg{n}"))
                        .collect::<String>();
                    writeln!(out,"{pad}    let _call = proc{id}(_state, _budget{args});\n{pad}    _budget.leave();").unwrap();
                    if target.is_some() {
                        writeln!(out, "{pad}    let _returned = _call?;").unwrap();
                    } else {
                        writeln!(out, "{pad}    _call?;").unwrap();
                    }
                    if let Some(target) = target {
                        writeln!(
                            out,
                            "{pad}    {} = {};",
                            self.names[target],
                            coerced(self.types[target], "_returned".into(), *span)
                        )
                        .unwrap();
                    }
                    writeln!(out, "{pad}}}").unwrap();
                }
                Statement::Sql(_) => unreachable!(),
            }
        }
    }
}
const GENERATED_ALLOW: &str = "#[allow(unused_mut, unused_assignments, unused_parens, unused_labels, unreachable_code, dead_code)]\n";
pub(crate) fn emit(program: &Program) -> Result<String, Diagnostic> {
    if let Some(sql) = crate::sql::instructions(program).first() {
        return Err(crate::fail(
            sql.span(),
            "Native SQL execution is not connected; cannot emit this program",
        ));
    }
    let globals: BTreeMap<_, _> = program
        .symbols
        .keys()
        .enumerate()
        .map(|(i, n)| (n.clone(), format!("_state.g{i}")))
        .collect();
    let types = program
        .symbols
        .iter()
        .map(|(n, s)| (n.clone(), s.kind))
        .collect::<BTreeMap<_, _>>();
    let mut out = String::from(
        "// Generated by l400-rpg-frontend: native typed control flow, no AST execution.\nuse l400_rpg_frontend::{native, Diagnostic, Execution};\n",
    );
    out.push_str("struct Globals {\n");
    for (i, s) in program.symbols.values().enumerate() {
        writeln!(out, "    g{i}: {},", rust_type(s.kind)).unwrap();
    }
    out.push_str("}\n");
    out.push_str("pub fn program() -> Result<native::NativeProgram,Diagnostic> { native::NativeProgram::new(&[\n");
    for (name, s) in &program.symbols {
        writeln!(
            out,
            "native::Field {{name:{name:?},kind:{},initial:{:?},site:{}}},",
            kind(s.kind),
            runtime::text(s.kind, &s.initial, s.span)?,
            site(s.span)
        )
        .unwrap();
    }
    out.push_str("], &[\n");
    for (name, span) in &program.structures {
        writeln!(
            out,
            "native::Structure{{name:{name:?},site:{}}},",
            site(*span)
        )
        .unwrap();
    }
    out.push_str("], execute) }\n");
    out.push_str(GENERATED_ALLOW);
    out.push_str("fn execute(mut frame:native::Frame)->Result<Execution,Diagnostic> {\nlet mut _state=Globals {\n");
    for (i, (name, s)) in program.symbols.iter().enumerate() {
        writeln!(out, "g{i}: frame.{}({name:?})?,", family(s.kind)).unwrap();
    }
    out.push_str("};\nlet mut _budget=native::ControlBudget::new(frame.execution_limits())?;\nmain_body(&mut _state,&mut _budget)?;\n");
    for (i, (name, s)) in program.symbols.iter().enumerate() {
        writeln!(out, "frame.put_{}({name:?},_state.g{i})?;", family(s.kind)).unwrap();
    }
    out.push_str("Ok(frame.finish())\n}\n");
    out.push_str(GENERATED_ALLOW);
    out.push_str("fn main_body(_state:&mut Globals,_budget:&mut native::ControlBudget)->Result<(),Diagnostic> {\n");
    Lower {
        program,
        names: globals.clone(),
        types: types.clone(),
        result: None,
        label: 0,
    }
    .body(&mut out, &program.body, 1, None);
    out.push_str("Ok(())\n}\n");
    for (id, proc) in program.procedures.iter().enumerate() {
        out.push_str(GENERATED_ALLOW);
        write!(
            out,
            "fn proc{id}(_state:&mut Globals,_budget:&mut native::ControlBudget"
        )
        .unwrap();
        for (i, name) in proc.parameters.iter().enumerate() {
            write!(out, ", _arg{i}: {}", rust_type(proc.locals[name].kind)).unwrap();
        }
        writeln!(
            out,
            ") -> Result<{},Diagnostic> {{",
            proc.result.map_or("()", rust_type)
        )
        .unwrap();
        let mut names = globals.clone();
        let mut scoped_types = types.clone();
        for (n, (name, s)) in proc.locals.iter().enumerate() {
            let init = proc
                .parameters
                .iter()
                .position(|p| p == name)
                .map_or_else(|| literal(&s.initial), |i| format!("_arg{i}"));
            writeln!(out, "let mut _local{n} = {init};").unwrap();
            names.insert(name.clone(), format!("_local{n}"));
            scoped_types.insert(name.clone(), s.kind);
        }
        Lower {
            program,
            names,
            types: scoped_types,
            result: proc.result,
            label: 0,
        }
        .body(&mut out, &proc.body, 1, None);
        if proc.result.is_some() {
            writeln!(
                out,
                "Err(Diagnostic{{line:{},column:{},message:{:?}.into()}})",
                proc.span.line, proc.span.column, "Missing typed procedure result"
            )
            .unwrap();
        } else {
            out.push_str("Ok(())\n");
        }
        out.push_str("}\n");
    }
    Ok(out)
}
