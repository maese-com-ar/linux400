use crate::{Class, Diagnostic, Expr, ExprKind, Program, Span, Statement, Type, Value, runtime};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
};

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
fn expression(expr: &Expr, names: &BTreeMap<&str, usize>) -> String {
    let at = site(expr.span);
    match &expr.kind {
        ExprKind::Literal(Value::Text(s)) => format!("{s:?}.to_string()"),
        ExprKind::Literal(Value::Number(n)) => {
            format!("native::number({}i128, {}, {at})?", n.coefficient, n.scale)
        }
        ExprKind::Literal(Value::Boolean(b)) => b.to_string(),
        ExprKind::Variable(name) => {
            let n = names[name.as_str()];
            if expr.class == Class::Text {
                format!("v{n}.clone()")
            } else {
                format!("v{n}")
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
fn assigned(body: &[Statement], out: &mut BTreeSet<String>) {
    for s in body {
        match s {
            Statement::Sql(_) => {}
            Statement::Loop { body, .. } => assigned(body, out),
            Statement::Call { .. }
            | Statement::Leave(_)
            | Statement::Iterate(_)
            | Statement::Return(_) => (),
            Statement::Assign { name, .. } => {
                out.insert(name.clone());
            }
            Statement::If { yes, no, .. } => {
                assigned(yes, out);
                assigned(no, out);
            }
        }
    }
}
fn body(
    out: &mut String,
    statements: &[Statement],
    program: &Program,
    names: &BTreeMap<&str, usize>,
    depth: usize,
) {
    let pad = "    ".repeat(depth);
    for s in statements {
        match s {
            Statement::Loop { .. }
            | Statement::Call { .. }
            | Statement::Leave(_)
            | Statement::Iterate(_)
            | Statement::Return(_) => {
                unreachable!("emit rejects unsupported interpreted control flow")
            }
            Statement::Sql(_) => unreachable!("emit rejects embedded SQL before lowering"),
            Statement::Assign {
                name,
                op,
                value,
                span,
            } => {
                let n = names[name.as_str()];
                let at = site(*span);
                let mut rhs = expression(value, names);
                if *op != "=" {
                    let f = match *op {
                        "+=" => "add",
                        "-=" => "subtract",
                        "*=" => "multiply",
                        _ => unreachable!("typed assignment"),
                    };
                    rhs = format!("native::{f}(v{n}, {rhs}, {at})?");
                }
                rhs = match program.symbols[name].kind {
                    Type::Character(width) => format!("native::character({rhs}, {width}, {at})?"),
                    Type::Packed(d) => format!(
                        "native::packed({rhs}, {}, {}, {at})?",
                        d.precision(),
                        d.scale()
                    ),
                    Type::Indicator => rhs,
                    Type::Integer16 => format!("native::integer16({rhs}, {at})?"),
                };
                writeln!(out, "{pad}v{n} = {rhs};").unwrap();
            }
            Statement::If { condition, yes, no } => {
                writeln!(out, "{pad}if {} {{", expression(condition, names)).unwrap();
                body(out, yes, program, names, depth + 1);
                if !no.is_empty() {
                    writeln!(out, "{pad}}} else {{").unwrap();
                    body(out, no, program, names, depth + 1);
                }
                writeln!(out, "{pad}}}").unwrap();
            }
        }
    }
}
fn interpreted(body: &[Statement]) -> Option<Span> {
    for s in body {
        match s {
            Statement::Loop { span, .. }
            | Statement::Call { span, .. }
            | Statement::Leave(span)
            | Statement::Iterate(span)
            | Statement::Return(span) => return Some(*span),
            Statement::If { yes, no, .. } => {
                if let Some(at) = interpreted(yes).or_else(|| interpreted(no)) {
                    return Some(at);
                }
            }
            _ => (),
        }
    }
    None
}
pub(crate) fn emit(program: &Program) -> Result<String, Diagnostic> {
    if let Some(plan) = crate::sql::instructions(program).first() {
        return Err(crate::fail(
            plan.span(),
            "Native SQL execution is not connected; cannot emit this program",
        ));
    }
    if let Some(at) = program
        .procedures
        .first()
        .map(|p| p.span)
        .or_else(|| interpreted(&program.body))
    {
        return Err(crate::fail(
            at,
            "Loops/procedures/RETURN currently require interpreted execution; native lowering is not implemented",
        ));
    }
    let names = program
        .symbols
        .keys()
        .enumerate()
        .map(|(i, s)| (s.as_str(), i))
        .collect::<BTreeMap<_, _>>();
    let mut written = BTreeSet::new();
    assigned(&program.body, &mut written);
    let mut out = String::from(
        "// Generated by l400-rpg-frontend 0.1.0, RPG-FREE1 Rust module contract v1.\n// Native typed locals/control flow; no source parsing or AST evaluation at runtime.\nuse l400_rpg_frontend::{native, Diagnostic, Execution};\n\npub fn program() -> Result<native::NativeProgram, Diagnostic> {\n    native::NativeProgram::new(&[\n",
    );
    for (name, s) in &program.symbols {
        let initial = runtime::text(s.kind, &s.initial, s.span)?;
        writeln!(
            out,
            "        native::Field {{ name: {name:?}, kind: {}, initial: {initial:?}, site: {} }},",
            kind(s.kind),
            site(s.span)
        )
        .unwrap();
    }
    out.push_str("    ], &[\n");
    for (name, span) in &program.structures {
        writeln!(
            out,
            "        native::Structure {{ name: {name:?}, site: {} }},",
            site(*span)
        )
        .unwrap();
    }
    out.push_str("    ], execute)\n}\n\n// Preserve RPG expression grouping; initialized values may be replaced before a read.\n#[allow(unused_assignments, unused_parens)]\n");
    writeln!(
        out,
        "fn execute({}frame: native::Frame) -> Result<Execution, Diagnostic> {{",
        if program.symbols.is_empty() {
            ""
        } else {
            "mut "
        }
    )
    .unwrap();
    for (name, s) in &program.symbols {
        let mutable = if written.contains(name) { "mut " } else { "" };
        writeln!(
            out,
            "    let {mutable}v{} = frame.{}({name:?})?;",
            names[name.as_str()],
            family(s.kind)
        )
        .unwrap();
    }
    body(&mut out, &program.body, program, &names, 1);
    for (name, s) in &program.symbols {
        writeln!(
            out,
            "    frame.put_{}({name:?}, v{})?;",
            family(s.kind),
            names[name.as_str()]
        )
        .unwrap();
    }
    out.push_str("    Ok(frame.finish())\n}\n");
    Ok(out)
}
