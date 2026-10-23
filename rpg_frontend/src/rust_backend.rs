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
fn expression(
    expr: &Expr,
    names: &BTreeMap<String, String>,
    types: &BTreeMap<String, Type>,
    program: &Program,
    sql: bool,
) -> String {
    let at = site(expr.span);
    match &expr.kind {
        ExprKind::FileStatus { .. } => {
            unreachable!("File input is rejected before native lowering")
        }
        ExprKind::Call { name, args } => call_expression(
            name,
            args,
            expr.span,
            names,
            types,
            program,
            CallOptions { sql, tick: true },
        ),
        ExprKind::Literal(Value::Text(s)) => format!("{s:?}.to_string()"),
        ExprKind::Literal(Value::Number(n)) => {
            format!("native::number({}i128, {}, {at})?", n.coefficient, n.scale)
        }
        ExprKind::Literal(Value::Boolean(b)) => b.to_string(),
        ExprKind::Variable(name) => {
            let n = &names[name];
            format!("{n}.get()")
        }
        ExprKind::Unary(op, value) => {
            let value = expression(value, names, types, program, sql);
            match *op {
                "NOT" => format!("(!{value})"),
                "-" => format!("native::negate({value}, {at})?"),
                "+" => value,
                _ => unreachable!("typed unary"),
            }
        }
        ExprKind::Binary(op, left, right) => {
            let a = expression(left, names, types, program, sql);
            let b = expression(right, names, types, program, sql);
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
fn bare_expression(
    expr: &Expr,
    names: &BTreeMap<String, String>,
    types: &BTreeMap<String, Type>,
    program: &Program,
    sql: bool,
) -> String {
    let mut text = expression(expr, names, types, program, sql);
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
struct CallOptions {
    sql: bool,
    tick: bool,
}
fn call_expression(
    name: &str,
    args: &[Expr],
    at: Span,
    names: &BTreeMap<String, String>,
    types: &BTreeMap<String, Type>,
    program: &Program,
    options: CallOptions,
) -> String {
    let id = program
        .procedures
        .iter()
        .position(|p| p.name == name)
        .expect("validated procedure");
    let proc = &program.procedures[id];
    let mut text = String::from("{\n");
    if options.tick {
        writeln!(text, "_budget.step({})?;", site(at)).unwrap();
    }
    for (i, (arg, param)) in args.iter().zip(&proc.parameters).enumerate() {
        let mode = proc.modes[param];
        let kind = proc.locals[param].kind;
        let alias = match &arg.kind {
            ExprKind::Variable(n) if mode != crate::Passing::Value && types[n] == kind => {
                Some(format!("{}.clone()", names[n]))
            }
            _ => None,
        };
        let value = alias.unwrap_or_else(|| {
            format!(
                "native::Var::new({})",
                coerced(
                    kind,
                    expression(arg, names, types, program, options.sql),
                    arg.span
                )
            )
        });
        writeln!(text, "let _arg{i} = {value};").unwrap();
    }
    writeln!(text, "_budget.enter({})?;", site(at)).unwrap();
    let args = (0..args.len())
        .map(|n| format!(", _arg{n}"))
        .collect::<String>();
    writeln!(
        text,
        "let _call=proc{id}(_state,_budget{}{args});\n_budget.leave();\n_call?\n}}",
        if options.sql { ", _ctx" } else { "" }
    )
    .unwrap();
    text
}
struct Lower<'a> {
    program: &'a Program,
    names: BTreeMap<String, String>,
    types: BTreeMap<String, Type>,
    result: Option<Type>,
    label: usize,
    sql: bool,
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
                Statement::Sql(i) => i.span(),
                Statement::Input(i) => i.span,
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
                    let rhs = expression(value, &self.names, &self.types, self.program, self.sql);
                    writeln!(out, "{pad}{{ let _rhs = {rhs};").unwrap();
                    let value = if *op != "=" {
                        let f = match *op {
                            "+=" => "add",
                            "-=" => "subtract",
                            "*=" => "multiply",
                            _ => unreachable!(),
                        };
                        format!("native::{f}({target}.get(), _rhs, {})?", site(*span))
                    } else {
                        "_rhs".into()
                    };
                    writeln!(
                        out,
                        "{pad}    {target}.put({}); }}",
                        coerced(self.types[name], value, *span)
                    )
                    .unwrap();
                }
                Statement::If { condition, yes, no } => {
                    writeln!(
                        out,
                        "{pad}let _condition = {};\n{pad}if _condition {{",
                        bare_expression(
                            condition,
                            &self.names,
                            &self.types,
                            self.program,
                            self.sql
                        )
                    )
                    .unwrap();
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
                            "{pad}    _budget.step({})?;\n{pad}    let _condition = {};\n{pad}    if !_condition {{ break 'loop{id}; }}",
                            site(*span),
                            bare_expression(condition, &self.names, &self.types, self.program, self.sql)
                        )
                        .unwrap();
                    }
                    writeln!(out, "{pad}    'iteration{id}: {{").unwrap();
                    self.body(out, body, depth + 2, Some((id, id)));
                    writeln!(out, "{pad}    }}").unwrap();
                    if *until {
                        writeln!(
                            out,
                            "{pad}    _budget.step({})?;\n{pad}    let _condition = {};\n{pad}    if _condition {{ break 'loop{id}; }}",
                            site(*span),
                            bare_expression(condition, &self.names, &self.types, self.program, self.sql)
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
                        let value = coerced(
                            kind,
                            bare_expression(expr, &self.names, &self.types, self.program, self.sql),
                            *span,
                        );
                        if let Some(result) = value.strip_suffix('?') {
                            writeln!(
                                out,
                                "{pad}return {result}{};",
                                if self.sql { ".map_err(Into::into)" } else { "" }
                            )
                            .unwrap();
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
                    let value = call_expression(
                        name,
                        args,
                        *span,
                        &self.names,
                        &self.types,
                        self.program,
                        CallOptions {
                            sql: self.sql,
                            tick: false,
                        },
                    );
                    if let Some(target) = target {
                        writeln!(
                            out,
                            "{pad}{}.put({});",
                            self.names[target],
                            coerced(self.types[target], value, *span)
                        )
                        .unwrap();
                    } else {
                        writeln!(out, "{pad}{value};").unwrap();
                    }
                }
                Statement::Input(_) => {
                    unreachable!("File input is rejected before native lowering")
                }
                Statement::Sql(i) => {
                    let index = crate::sql::instructions(self.program)
                        .iter()
                        .position(|s| s.span() == i.span())
                        .expect("instruction metadata");
                    writeln!(out, "{pad}_scope.dispatch(_ctx,{index})?;").unwrap();
                }
            }
        }
    }
}
const GENERATED_ALLOW: &str = "#[allow(unused_mut, unused_assignments, unused_parens, unused_labels, unreachable_code, dead_code)]\n";
pub(crate) fn emit(program: &Program) -> Result<String, Diagnostic> {
    emit_profile(program, false)
}
pub(crate) fn emit_sql(program: &Program) -> Result<String, Diagnostic> {
    emit_profile(program, true)
}
fn cell_bindings(names: &BTreeMap<String, String>, types: &BTreeMap<String, Type>) -> String {
    names
        .iter()
        .map(|(name, cell)| {
            format!(
                "native::SqlBinding::{}({name:?},&{cell}),\n",
                family(types[name])
            )
        })
        .collect()
}
fn emit_profile(program: &Program, sql: bool) -> Result<String, Diagnostic> {
    if let Some(decl) = program.files.values().next() {
        return Err(crate::fail(
            decl.span,
            "Native file input is not implemented; cannot emit this program",
        ));
    }
    if !sql && let Some(sql) = crate::sql::instructions(program).first() {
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
        "// Generated by l400-rpg-frontend: native typed control flow, no AST execution.\n",
    );
    out.push_str(if sql {
        "use l400_rpg_frontend::{native,Diagnostic,sql::{SqlProgram,BodyError}};\n"
    } else {
        "use l400_rpg_frontend::{native,Diagnostic,Execution};\n"
    });
    let error = if sql { "BodyError<()>" } else { "Diagnostic" };

    out.push_str("struct Globals {\n");
    for (i, s) in program.symbols.values().enumerate() {
        writeln!(out, "    g{i}: native::Var<{}>,", rust_type(s.kind)).unwrap();
    }
    out.push_str("}\n");
    if sql {
        let contract = crate::sql::SqlProgram {
            program: program.clone(),
        }
        .native_contract();
        writeln!(out,"pub fn program(metadata:&SqlProgram)->Result<native::NativeSqlProgram,Diagnostic>{{ native::NativeSqlProgram::new(metadata,{contract:?},execute) }}").unwrap();
    } else {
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
    }
    out.push_str(GENERATED_ALLOW);
    if sql {
        out.push_str("fn execute(_ctx:&mut native::SqlContext<'_>,_limits:l400_rpg_frontend::ExecutionLimits)->Result<(),BodyError<()>> {\nlet mut _state=Globals {\n");
        for (i, (name, s)) in program.symbols.iter().enumerate() {
            writeln!(
                out,
                "g{i}:native::Var::new(_ctx.{}({name:?})?),",
                family(s.kind)
            )
            .unwrap();
        }
        out.push_str("};\nlet mut _budget=native::ControlBudget::new(_limits)?;\nlet _result=main_body(&mut _state,&mut _budget,_ctx);\n");
        writeln!(
            out,
            "_ctx.write_globals(&[{}])?;\n_result\n}}",
            cell_bindings(&globals, &types)
        )
        .unwrap();
    } else {
        out.push_str("fn execute(mut frame:native::Frame)->Result<Execution,Diagnostic> {\nlet mut _state=Globals {\n");
        for (i, (name, s)) in program.symbols.iter().enumerate() {
            writeln!(
                out,
                "g{i}: native::Var::new(frame.{}({name:?})?),",
                family(s.kind)
            )
            .unwrap();
        }
        out.push_str("};\nlet mut _budget=native::ControlBudget::new(frame.execution_limits())?;\nmain_body(&mut _state,&mut _budget)?;\n");
        for (i, (name, s)) in program.symbols.iter().enumerate() {
            writeln!(
                out,
                "frame.put_{}({name:?},_state.g{i}.get())?;",
                family(s.kind)
            )
            .unwrap();
        }
        out.push_str("Ok(frame.finish())\n}\n");
    }
    out.push_str(GENERATED_ALLOW);
    let context = if sql {
        ",_ctx:&mut native::SqlContext<'_>"
    } else {
        ""
    };
    writeln!(out,"fn main_body(_state:&mut Globals,_budget:&mut native::ControlBudget{context})->Result<(),{error}> {{").unwrap();
    if sql {
        writeln!(
            out,
            "let mut _scope=_ctx.scope(None,&[{}])?;",
            cell_bindings(&globals, &types)
        )
        .unwrap();
    }

    Lower {
        program,
        names: globals.clone(),
        types: types.clone(),
        result: None,
        label: 0,
        sql,
    }
    .body(&mut out, &program.body, 1, None);
    out.push_str("Ok(())\n}\n");
    for (id, proc) in program.procedures.iter().enumerate() {
        out.push_str(GENERATED_ALLOW);
        write!(
            out,
            "fn proc{id}(_state:&mut Globals,_budget:&mut native::ControlBudget{context}"
        )
        .unwrap();
        for (i, name) in proc.parameters.iter().enumerate() {
            write!(
                out,
                ", _arg{i}: native::Var<{}>",
                rust_type(proc.locals[name].kind)
            )
            .unwrap();
        }
        writeln!(
            out,
            ") -> Result<{},{error}> {{",
            proc.result.map_or("()", rust_type)
        )
        .unwrap();
        let mut names = globals.clone();
        let mut scoped_types = types.clone();
        for (n, (name, s)) in proc.locals.iter().enumerate() {
            let init = proc.parameters.iter().position(|p| p == name).map_or_else(
                || format!("native::Var::new({})", literal(&s.initial)),
                |i| format!("_arg{i}"),
            );
            writeln!(out, "let mut _local{n} = {init};").unwrap();
            names.insert(name.clone(), format!("_local{n}"));
            scoped_types.insert(name.clone(), s.kind);
        }
        if sql {
            writeln!(
                out,
                "let mut _scope=_ctx.scope(Some({:?}),&[{}])?;",
                proc.name,
                cell_bindings(&names, &scoped_types)
            )
            .unwrap();
        }
        Lower {
            program,
            names,
            types: scoped_types,
            result: proc.result,
            label: 0,
            sql,
        }
        .body(&mut out, &proc.body, 1, None);
        if proc.result.is_some() {
            writeln!(
                out,
                "Err(Diagnostic{{line:{},column:{},message:{:?}.into()}}{})",
                proc.span.line,
                proc.span.column,
                "Missing typed procedure result",
                if sql { ".into()" } else { "" }
            )
            .unwrap();
        } else {
            out.push_str("Ok(())\n");
        }
        out.push_str("}\n");
    }
    Ok(out)
}
