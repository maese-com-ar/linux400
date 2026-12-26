use crate::{Class, Diagnostic, Expr, ExprKind, Program, Span, Statement, Type, Value, runtime};
use std::{collections::BTreeMap, fmt::Write};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Ordinary,
    Inspection,
    ServiceClient,
    BorrowedService,
    Sql,
    RecordIo,
    SqlRecordIo,
}
impl Mode {
    fn has_sql(self) -> bool {
        matches!(self, Self::Sql | Self::SqlRecordIo)
    }
    fn has_records(self) -> bool {
        matches!(self, Self::RecordIo | Self::SqlRecordIo)
    }
    fn has_context(self) -> bool {
        matches!(self, Self::Sql | Self::RecordIo | Self::SqlRecordIo)
    }
    fn context(self) -> &'static str {
        match self {
            Self::Ordinary | Self::Inspection | Self::ServiceClient | Self::BorrowedService => "",
            Self::Sql | Self::SqlRecordIo => "SqlContext",
            Self::RecordIo => "IoContext",
        }
    }
}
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
    mode: Mode,
) -> String {
    let at = site(expr.span);
    match &expr.kind {
        ExprKind::FileStatus { file, status, .. } => {
            format!("_ctx.status({file:?},l400_rpg_frontend::io::Status::{status:?})?")
        }
        ExprKind::Call { name, args } => call_expression(
            name,
            args,
            expr.span,
            names,
            types,
            program,
            CallOptions { mode, tick: true },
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
            let value = expression(value, names, types, program, mode);
            match *op {
                "NOT" => format!("(!{value})"),
                "-" => format!("native::negate({value}, {at})?"),
                "+" => value,
                _ => unreachable!("typed unary"),
            }
        }
        ExprKind::Binary(op, left, right) => {
            let a = expression(left, names, types, program, mode);
            let b = expression(right, names, types, program, mode);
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
    mode: Mode,
) -> String {
    let mut text = expression(expr, names, types, program, mode);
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
    mode: Mode,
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
                    expression(arg, names, types, program, options.mode),
                    arg.span
                )
            )
        });
        writeln!(text, "let _arg{i} = {value};").unwrap();
    }
    if proc.external {
        return external_call(text, proc, at, options.mode);
    }
    writeln!(text, "_budget.enter({})?;", site(at)).unwrap();
    let args = (0..args.len())
        .map(|n| format!(", _arg{n}"))
        .collect::<String>();
    writeln!(
        text,
        "let _call=proc{id}(_state,_budget{}{args});\n_budget.leave();\n_call?\n}}",
        if options.mode.has_context() {
            ", _ctx"
        } else if options.mode == Mode::ServiceClient {
            ", _dispatch"
        } else {
            ""
        }
    )
    .unwrap();
    text
}
fn signature_expr(p: &crate::Procedure) -> String {
    let mut s = format!(
        "native::service::Signature{{name:{:?}.into(),parameters:vec![",
        p.name
    );
    for n in &p.parameters {
        write!(s,"native::service::Parameter{{name:{n:?}.into(),kind:{},passing:native::service::Passing::{:?}}},",kind(p.locals[n].kind),p.modes[n]).unwrap();
    }
    write!(
        s,
        "],result:{}}}",
        p.result
            .map_or("None".into(), |k| format!("Some({})", kind(k)))
    )
    .unwrap();
    s
}
fn external_call(mut text: String, p: &crate::Procedure, at: Span, mode: Mode) -> String {
    for (i, n) in p.parameters.iter().enumerate() {
        if p.modes[n] != crate::Passing::Reference {
            continue;
        }
        for (j, m) in p.parameters.iter().enumerate().take(i) {
            if p.modes[m] == crate::Passing::Reference {
                writeln!(text,"if _arg{i}.aliases(&_arg{j}){{return Err(Diagnostic{{line:{},column:{},message:\"External reference outputs alias\".into()}});}}",at.line,at.column).unwrap();
            }
        }
    }
    writeln!(text, "let _signature={};", signature_expr(p)).unwrap();
    writeln!(
        text,
        "let _inputs=vec![{}];",
        p.parameters
            .iter()
            .enumerate()
            .map(|(i, n)| service_text(&format!("_arg{i}.get()"), p.locals[n].kind))
            .collect::<Vec<_>>()
            .join(",")
    )
    .unwrap();
    writeln!(
        text,
        "let mut _returned:Option<{}>=None;\n_budget.enter({})?;",
        p.result.map_or("()", rust_type),
        site(at)
    )
    .unwrap();
    if mode == Mode::BorrowedService {
        text.push_str("let _call=_budget.invoke(&_signature,&_inputs,&mut |_transfer|{\nif _returned.is_some(){return Err(Diagnostic{line:1,column:1,message:\"Duplicate service acceptance\".into()});}\nlet _accepted=native::service::Accepted::new(&_signature,_transfer)?;\n");
    } else {
        text.push_str("let _call=_dispatch.invoke(&_signature,&_inputs,&mut |_transfer|{\nif _returned.is_some(){return Err(Diagnostic{line:1,column:1,message:\"Duplicate service acceptance\".into()});}\nlet _accepted=native::service::Accepted::new(&_signature,_transfer)?;\n");
    }
    for (i, n) in p.parameters.iter().enumerate() {
        if p.modes[n] == crate::Passing::Reference {
            writeln!(
                text,
                "let _copy{i}=_accepted.{}({i})?;",
                family(p.locals[n].kind)
            )
            .unwrap();
        }
    }
    if let Some(k) = p.result {
        writeln!(text, "let _value=_accepted.result_{}()?;", family(k)).unwrap();
    } else {
        text.push_str("let _value=();\n");
    }
    for (i, n) in p.parameters.iter().enumerate() {
        if p.modes[n] == crate::Passing::Reference {
            writeln!(text, "_arg{i}.put(_copy{i});").unwrap();
        }
    }
    text.push_str("_returned=Some(_value);Ok(())\n});\n_budget.leave();\n_call?;\n_returned.ok_or_else(||Diagnostic{line:1,column:1,message:\"Service response was not accepted\".into()})?\n}\n");
    text
}
struct Lower<'a> {
    program: &'a Program,
    names: BTreeMap<String, String>,
    types: BTreeMap<String, Type>,
    result: Option<Type>,
    label: usize,
    mode: Mode,
}
impl Lower<'_> {
    fn inspect(&self, out: &mut String, pad: &str, at: Span) {
        if self.mode == Mode::Inspection {
            writeln!(out, "{pad}if let Some(driver) = &mut _state._driver {{ driver.before({}, _procedure, &_locals)?; }}", site(at)).unwrap();
        }
    }
    fn body(
        &mut self,
        out: &mut String,
        statements: &[Statement],
        depth: usize,
        labels: Option<(usize, usize)>,
    ) {
        let pad = "    ".repeat(depth);
        for statement in statements {
            let at = runtime::statement_span(statement);
            writeln!(out, "{pad}_budget.step({})?;", site(at)).unwrap();
            if !matches!(statement, Statement::Loop { .. }) {
                self.inspect(out, &pad, at);
            }
            match statement {
                Statement::Assign {
                    name,
                    op,
                    value,
                    span,
                } => {
                    let target = &self.names[name];
                    let rhs = expression(value, &self.names, &self.types, self.program, self.mode);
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
                            self.mode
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
                        self.inspect(out, &pad, *span);
                        writeln!(
                            out,
                            "{pad}    _budget.step({})?;\n{pad}    let _condition = {};\n{pad}    if !_condition {{ break 'loop{id}; }}",
                            site(*span),
                            bare_expression(condition, &self.names, &self.types, self.program, self.mode)
                        )
                        .unwrap();
                    }
                    writeln!(out, "{pad}    'iteration{id}: {{").unwrap();
                    self.body(out, body, depth + 2, Some((id, id)));
                    writeln!(out, "{pad}    }}").unwrap();
                    if *until {
                        self.inspect(out, &pad, *span);
                        writeln!(
                            out,
                            "{pad}    _budget.step({})?;\n{pad}    let _condition = {};\n{pad}    if _condition {{ break 'loop{id}; }}",
                            site(*span),
                            bare_expression(condition, &self.names, &self.types, self.program, self.mode)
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
                            bare_expression(
                                expr,
                                &self.names,
                                &self.types,
                                self.program,
                                self.mode,
                            ),
                            *span,
                        );
                        if let Some(result) = value.strip_suffix('?') {
                            writeln!(
                                out,
                                "{pad}return {result}{};",
                                if self.mode.has_sql() {
                                    ".map_err(Into::into)"
                                } else {
                                    ""
                                }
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
                            mode: self.mode,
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
                Statement::Input(i) => {
                    let index = crate::io::instructions(self.program)
                        .iter()
                        .position(|s| s.span == i.span)
                        .expect("record instruction metadata");
                    writeln!(out, "{pad}{{").unwrap();
                    // Evaluate keys in source order before borrowing the context
                    // for transfer. Procedure calls may themselves change records.
                    for (n, key) in i.key.iter().enumerate() {
                        let value =
                            expression(key, &self.names, &self.types, self.program, self.mode);
                        let kind = if key.class == Class::Text {
                            "character"
                        } else {
                            "decimal"
                        };
                        writeln!(out, "{pad}let _key{n}=native::IoKey::{kind}({value});").unwrap();
                    }
                    let keys = (0..i.key.len())
                        .map(|n| format!("_key{n}"))
                        .collect::<Vec<_>>()
                        .join(",");
                    writeln!(
                        out,
                        "{pad}_scope.operate(_ctx,{index},&[{keys}])?;
{pad}}}"
                    )
                    .unwrap();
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
    emit_profile(program, Mode::Ordinary)
}
pub(crate) fn emit_inspection(program: &Program) -> Result<String, Diagnostic> {
    emit_profile(program, Mode::Inspection)
}
pub(crate) fn emit_client(program: &Program) -> Result<String, Diagnostic> {
    emit_profile(program, Mode::ServiceClient)
}
pub(crate) fn emit_sql(program: &Program) -> Result<String, Diagnostic> {
    emit_profile(
        program,
        if program.files.is_empty() {
            Mode::Sql
        } else {
            Mode::SqlRecordIo
        },
    )
}
pub(crate) fn emit_io(program: &Program) -> Result<String, Diagnostic> {
    emit_profile(program, Mode::RecordIo)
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
// Create cell handles once per lexical scope, only for an opted-in job.
fn inspection_scope(
    out: &mut String,
    procedure: &str,
    names: &BTreeMap<String, String>,
    types: &BTreeMap<String, Type>,
) {
    writeln!(
        out,
        "let _procedure={procedure:?};\nlet _locals = if _state._driver.is_some() {{ vec!["
    )
    .unwrap();
    for (name, cell) in names {
        writeln!(
            out,
            "(native::SqlBinding::{}({name:?}, &{cell}), {}),",
            family(types[name]),
            kind(types[name])
        )
        .unwrap();
    }
    out.push_str("] } else { Vec::new() };\n");
}
fn emit_profile(program: &Program, mode: Mode) -> Result<String, Diagnostic> {
    if mode != Mode::ServiceClient && program.procedures.iter().any(|p| p.external) {
        return Err(crate::fail(
            Span::START,
            "External prototypes require the explicit native client emitter",
        ));
    }

    if !mode.has_records()
        && let Some(decl) = program.files.values().next()
    {
        return Err(crate::fail(
            decl.span,
            "Native file input requires the explicit IoProgram emitter",
        ));
    }
    if !mode.has_sql()
        && let Some(sql) = crate::sql::instructions(program).first()
    {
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
    out.push_str(match mode {
        Mode::Sql | Mode::SqlRecordIo => {
            "use l400_rpg_frontend::{native,Diagnostic,sql::{SqlProgram,BodyError}};\n"
        }
        Mode::RecordIo => "use l400_rpg_frontend::{native,Diagnostic,io::IoProgram};\n",
        Mode::Ordinary | Mode::Inspection => {
            "use l400_rpg_frontend::{native,Diagnostic,Execution};\n"
        }
        Mode::ServiceClient | Mode::BorrowedService => {
            "use l400_rpg_frontend::{native,Diagnostic};\n"
        }
    });
    let error = if mode.has_sql() {
        "BodyError<()>"
    } else {
        "Diagnostic"
    };

    out.push_str("struct Globals {\n");
    if mode == Mode::Inspection {
        out.push_str("_driver: Option<native::inspection::Driver>,\n");
    }
    for (i, s) in program.symbols.values().enumerate() {
        writeln!(out, "    g{i}: native::Var<{}>,", rust_type(s.kind)).unwrap();
    }
    out.push_str("}\n");
    if mode == Mode::RecordIo {
        let contract = crate::io::IoProgram {
            program: program.clone(),
        }
        .native_contract();
        writeln!(out,"pub fn program(metadata:&IoProgram)->Result<native::NativeIoProgram,Diagnostic>{{ native::NativeIoProgram::new(metadata,{contract:?},execute) }}").unwrap();
    } else if mode.has_sql() {
        let contract = crate::sql::SqlProgram {
            program: program.clone(),
        }
        .native_contract();
        writeln!(out,"pub fn program(metadata:&SqlProgram)->Result<native::NativeSqlProgram,Diagnostic>{{ native::NativeSqlProgram::new(metadata,{contract:?},execute) }}").unwrap();
    } else {
        if mode == Mode::ServiceClient {
            out.push_str("pub fn program()->Result<native::service::NativeClient,Diagnostic>{native::service::NativeClient::new(&[\n");
        } else {
            out.push_str("pub fn program() -> Result<native::NativeProgram,Diagnostic> { native::NativeProgram::new(&[\n");
        }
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
        if mode == Mode::ServiceClient {
            writeln!(
                out,
                "],vec![{}],execute)}}",
                program
                    .procedures
                    .iter()
                    .filter(|p| p.external)
                    .map(signature_expr)
                    .collect::<Vec<_>>()
                    .join(",")
            )
            .unwrap();
        } else {
            out.push_str("], execute) }\n");
        }
    }
    out.push_str(GENERATED_ALLOW);
    if mode.has_context() {
        writeln!(out,"fn execute(_ctx:&mut native::{}<'_>,_limits:l400_rpg_frontend::ExecutionLimits)->Result<(),{error}> {{\nlet mut _state=Globals {{",mode.context()).unwrap();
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
        if mode == Mode::ServiceClient {
            out.push_str("fn execute(frame:&mut native::Frame,_dispatch:&mut dyn native::service::Dispatcher)->Result<(),Diagnostic>{\nlet mut _state=Globals{\n");
        } else {
            out.push_str("fn execute(mut frame:native::Frame)->Result<Execution,Diagnostic> {\nlet mut _state=Globals {\n");
        }
        for (i, (name, s)) in program.symbols.iter().enumerate() {
            writeln!(
                out,
                "g{i}: native::Var::new(frame.{}({name:?})?),",
                family(s.kind)
            )
            .unwrap();
        }
        if mode == Mode::Inspection {
            let sites: std::collections::BTreeSet<_> = program
                .debug_sites()
                .into_iter()
                .map(|s| s.location.line)
                .collect();
            let sites: Vec<_> = sites.into_iter().collect();
            writeln!(out, "_driver: native::inspection::Driver::attach(std::env::var(\"L400_RPG_DEBUG\").ok().as_deref(), &{sites:?}, __l400_runtime::ffi::rpg_debug_stop)?,").unwrap();
        }
        if mode == Mode::ServiceClient {
            out.push_str("};\nlet mut _budget=native::ControlBudget::new(frame.execution_limits())?;\nlet _result=main_body(&mut _state,&mut _budget,_dispatch);\n");
        } else {
            out.push_str("};\nlet mut _budget=native::ControlBudget::new(frame.execution_limits())?;\nmain_body(&mut _state,&mut _budget)?;\n");
        }
        for (i, (name, s)) in program.symbols.iter().enumerate() {
            writeln!(
                out,
                "frame.put_{}({name:?},_state.g{i}.get())?;",
                family(s.kind)
            )
            .unwrap();
        }
        if mode == Mode::ServiceClient {
            out.push_str("_result\n}\n");
        } else {
            out.push_str("Ok(frame.finish())\n}\n");
        }
    }
    out.push_str(GENERATED_ALLOW);
    let context = if mode.has_context() {
        format!(",_ctx:&mut native::{}<'_>", mode.context())
    } else if mode == Mode::ServiceClient {
        ",_dispatch:&mut dyn native::service::Dispatcher".into()
    } else {
        String::new()
    };
    writeln!(out,"fn main_body(_state:&mut Globals,_budget:&mut native::ControlBudget{context})->Result<(),{error}> {{").unwrap();
    if mode.has_context() {
        writeln!(
            out,
            "let mut _scope=_ctx.scope(None,&[{}])?;",
            cell_bindings(&globals, &types)
        )
        .unwrap();
    }

    if mode == Mode::Inspection {
        inspection_scope(&mut out, "*MAIN", &globals, &types);
    }
    Lower {
        program,
        names: globals.clone(),
        types: types.clone(),
        result: None,
        label: 0,
        mode,
    }
    .body(&mut out, &program.body, 1, None);
    out.push_str("Ok(())\n}\n");
    emit_procedures(&mut out, program, &globals, &types, mode);
    Ok(out)
}

fn emit_procedures(
    out: &mut String,
    program: &Program,
    globals: &BTreeMap<String, String>,
    types: &BTreeMap<String, Type>,
    mode: Mode,
) {
    let context = if mode.has_context() {
        format!(",_ctx:&mut native::{}<'_>", mode.context())
    } else if mode == Mode::ServiceClient {
        ",_dispatch:&mut dyn native::service::Dispatcher".into()
    } else {
        String::new()
    };
    let error = if mode.has_sql() {
        "BodyError<()>"
    } else {
        "Diagnostic"
    };
    for (id, proc) in program
        .procedures
        .iter()
        .enumerate()
        .filter(|(_, p)| !p.external)
    {
        out.push_str(GENERATED_ALLOW);
        write!(
            out,
            "fn proc{id}(_state:&mut Globals,_budget:&mut {}{context}",
            if mode == Mode::BorrowedService {
                "dyn native::service::BorrowedContext"
            } else {
                "native::ControlBudget"
            }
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
        if mode.has_context() {
            writeln!(
                out,
                "let mut _scope=_ctx.scope(Some({:?}),&[{}])?;",
                proc.name,
                cell_bindings(&names, &scoped_types)
            )
            .unwrap();
        }
        if mode == Mode::Inspection {
            inspection_scope(out, &proc.name, &names, &scoped_types);
        }
        Lower {
            program,
            names,
            types: scoped_types,
            result: proc.result,
            label: 0,
            mode,
        }
        .body(out, &proc.body, 1, None);
        if proc.result.is_some() {
            writeln!(
                out,
                "Err(Diagnostic{{line:{},column:{},message:{:?}.into()}}{})",
                proc.span.line,
                proc.span.column,
                "Missing typed procedure result",
                if mode.has_sql() { ".into()" } else { "" }
            )
            .unwrap();
        } else {
            out.push_str("Ok(())\n");
        }
        out.push_str("}\n");
    }
}

pub(crate) fn emit_service(program: &Program, exports: &[&str]) -> Result<String, Diagnostic> {
    emit_service_profile(program, exports, false)
}
pub(crate) fn emit_borrowed_service(
    program: &Program,
    exports: &[&str],
) -> Result<String, Diagnostic> {
    emit_service_profile(program, exports, true)
}
fn emit_service_profile(
    program: &Program,
    exports: &[&str],
    borrowed: bool,
) -> Result<String, Diagnostic> {
    if (!borrowed && program.procedures.iter().any(|p| p.external))
        || !program.body.is_empty()
        || !program.files.is_empty()
        || !crate::sql::instructions(program).is_empty()
    {
        return Err(crate::fail(
            Span::START,
            "Service exports require procedure-only source without SQL or DCL-F",
        ));
    }
    if exports.is_empty() || exports.len() > 32 {
        return Err(crate::fail(
            Span::START,
            "Select 1-32 service procedures explicitly",
        ));
    }
    if borrowed {
        reject_service_cycles(program)?;
    }
    let mut selected = Vec::new();
    for name in exports {
        let name = crate::normalize(name)
            .ok_or_else(|| crate::fail(Span::START, "Invalid service export name"))?;
        let (id, proc) = program
            .procedures
            .iter()
            .enumerate()
            .find(|(_, p)| p.name == name && !p.external)
            .ok_or_else(|| crate::fail(Span::START, "Unknown service export"))?;
        if selected.contains(&id) {
            return Err(crate::fail(proc.span, "Duplicate service export"));
        }
        selected.push(id);
    }
    let globals = program
        .symbols
        .keys()
        .enumerate()
        .map(|(i, n)| (n.clone(), format!("_state.g{i}")))
        .collect::<BTreeMap<_, _>>();
    let types = program
        .symbols
        .iter()
        .map(|(n, s)| (n.clone(), s.kind))
        .collect::<BTreeMap<_, _>>();
    let service_trait = if borrowed {
        "BorrowedService"
    } else {
        "NativeService"
    };
    let mut out = String::from(
        "// Generated RPG local service: direct native procedure bodies, no AST execution.\nuse l400_rpg_frontend::{native,Diagnostic};\n",
    );
    writeln!(out,"use native::service::{{{service_trait},Signature,Parameter,Passing,Invocation,Transfer}};\nstruct Globals {{").unwrap();
    for (i, s) in program.symbols.values().enumerate() {
        writeln!(out, "g{i}:native::Var<{}>,", rust_type(s.kind)).unwrap();
    }
    writeln!(out,"}}\npub struct Service {{ globals:Globals }}\nimpl {service_trait} for Service {{\nfn create()->Result<Self,Diagnostic>{{Ok(Self{{globals:Globals{{").unwrap();
    for (i, s) in program.symbols.values().enumerate() {
        writeln!(out, "g{i}:native::Var::new({}),", literal(&s.initial)).unwrap();
    }
    out.push_str("}})}\nfn signatures()->Vec<Signature>{vec![\n");
    for id in &selected {
        let p = &program.procedures[*id];
        writeln!(out, "Signature{{name:{:?}.into(),parameters:vec![", p.name).unwrap();
        for name in &p.parameters {
            writeln!(
                out,
                "Parameter{{name:{name:?}.into(),kind:{},passing:Passing::{:?}}},",
                kind(p.locals[name].kind),
                p.modes[name]
            )
            .unwrap();
        }
        writeln!(
            out,
            "],result:{}}},",
            p.result
                .map_or("None".into(), |k| format!("Some({})", kind(k)))
        )
        .unwrap();
    }
    out.push_str("]}\n");
    if borrowed {
        writeln!(
            out,
            "fn imports()->Vec<Signature>{{vec![{}]}}",
            program
                .procedures
                .iter()
                .filter(|p| p.external)
                .map(signature_expr)
                .collect::<Vec<_>>()
                .join(",")
        )
        .unwrap();
    }
    out.push_str(GENERATED_ALLOW);
    if borrowed {
        out.push_str("fn invoke_shared(&mut self,expected:&Signature,inputs:&[&str],_budget:&mut dyn native::service::BorrowedContext)");
    } else {
        out.push_str("fn invoke(&mut self,expected:&Signature,inputs:&[&str],limits:l400_rpg_frontend::ExecutionLimits)");
    }
    out.push_str("->Result<Transfer,Diagnostic>{\nlet signatures=Self::signatures();\nlet index=signatures.iter().position(|s|s==expected).ok_or_else(||Diagnostic{line:1,column:1,message:\"Service signature mismatch\".into()})?;\nlet mut frame=Invocation::new(&signatures[index],expected,inputs)?;\n");
    if !borrowed {
        out.push_str("let mut _budget=native::ControlBudget::new(limits)?;\n");
    }
    out.push_str("let _state=&mut self.globals;\nmatch index {\n");
    for (index, id) in selected.iter().enumerate() {
        let p = &program.procedures[*id];
        writeln!(out, "{index}=>{{").unwrap();
        for (i, n) in p.parameters.iter().enumerate() {
            writeln!(
                out,
                "let arg{i}=native::Var::new(frame.{}({i})?);",
                family(p.locals[n].kind)
            )
            .unwrap();
        }
        writeln!(out, "_budget.enter({})?;", site(p.span)).unwrap();
        writeln!(
            out,
            "let result=proc{id}(_state,{}{});\n_budget.leave();\n{}result?;",
            if borrowed { "_budget" } else { "&mut _budget" },
            (0..p.parameters.len())
                .map(|i| format!(",arg{i}.clone()"))
                .collect::<String>(),
            if p.result.is_some() {
                "let result="
            } else {
                ""
            }
        )
        .unwrap();
        for (i, n) in p.parameters.iter().enumerate() {
            if p.modes[n] == crate::Passing::Reference {
                writeln!(
                    out,
                    "frame.set({i},&{})?;",
                    service_text(&format!("arg{i}.get()"), p.locals[n].kind)
                )
                .unwrap();
            }
        }
        writeln!(
            out,
            "frame.finish({})\n}},",
            p.result.map_or("None".into(), |k| format!(
                "Some({})",
                service_text("result", k)
            ))
        )
        .unwrap();
    }
    out.push_str("_=>unreachable!(),\n}\n}\n}\n");
    emit_procedures(
        &mut out,
        program,
        &globals,
        &types,
        if borrowed {
            Mode::BorrowedService
        } else {
            Mode::Ordinary
        },
    );
    Ok(out)
}
fn service_text(value: &str, t: Type) -> String {
    match t {
        Type::Character(_) => value.into(),
        Type::Indicator => format!("native::service::indicator_text({value})"),
        Type::Packed(_) | Type::Integer16 => {
            format!("native::service::decimal_text({value},{})?", kind(t))
        }
    }
}

fn reject_service_cycles(program: &Program) -> Result<(), Diagnostic> {
    fn expr(e: &Expr, calls: &mut Vec<String>) {
        match &e.kind {
            ExprKind::Call { name, args } => {
                calls.push(name.clone());
                for a in args {
                    expr(a, calls);
                }
            }
            ExprKind::Unary(_, a) => expr(a, calls),
            ExprKind::Binary(_, a, b) => {
                expr(a, calls);
                expr(b, calls);
            }
            _ => {}
        }
    }
    fn body(statements: &[Statement], calls: &mut Vec<String>) {
        for s in statements {
            match s {
                Statement::Loop {
                    condition, body: b, ..
                } => {
                    expr(condition, calls);
                    body(b, calls);
                }
                Statement::If { condition, yes, no } => {
                    expr(condition, calls);
                    body(yes, calls);
                    body(no, calls);
                }
                Statement::Call { name, args, .. } => {
                    calls.push(name.clone());
                    for a in args {
                        expr(a, calls);
                    }
                }
                Statement::Return { value: Some(e), .. } | Statement::Assign { value: e, .. } => {
                    expr(e, calls)
                }
                _ => {}
            }
        }
    }
    let mut edges = BTreeMap::new();
    for p in program.procedures.iter().filter(|p| !p.external) {
        let mut calls = Vec::new();
        body(&p.body, &mut calls);
        edges.insert(p.name.clone(), calls);
    }
    fn visit(
        name: &str,
        edges: &BTreeMap<String, Vec<String>>,
        active: &mut Vec<String>,
        done: &mut Vec<String>,
    ) -> bool {
        if active.iter().any(|n| n == name) {
            return false;
        }
        if done.iter().any(|n| n == name) {
            return true;
        }
        active.push(name.into());
        if let Some(calls) = edges.get(name) {
            for n in calls {
                if !visit(n, edges, active, done) {
                    return false;
                }
            }
        }
        active.pop();
        done.push(name.into());
        true
    }
    let mut done = Vec::new();
    for name in edges.keys() {
        if !visit(name, &edges, &mut Vec::new(), &mut done) {
            return Err(crate::fail(
                Span::START,
                "Borrowed service local procedure cycles are unsupported",
            ));
        }
    }
    Ok(())
}
