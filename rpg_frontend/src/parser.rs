use crate::lexer::{Token, TokenKind, lex};
use crate::{
    Class, Diagnostic, Expr, ExprKind, Program, Span, Statement, Symbol, Type, Value, fail,
    normalize, runtime,
};
use l400_prtf::DecimalType;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) fn parse(source: &str) -> Result<Program, Diagnostic> {
    parse_profile(source, false)
}
pub(crate) fn parse_profile(source: &str, allow_sql: bool) -> Result<Program, Diagnostic> {
    let mut p = Parser {
        tokens: lex(source)?,
        at: 0,
        symbols: BTreeMap::new(),
        structures: BTreeMap::new(),
        characters: 0,
        statements: 0,
        allow_sql,
        sql_count: 0,
        loops: 0,
        local_names: BTreeSet::new(),
        local_scope: false,
        result: None,
    };
    while p.word("DCL-S") || p.word("DCL-DS") {
        p.declaration()?;
    }
    let body = p.block(0, &["DCL-PROC"])?;
    let mut procedures = vec![];
    while p.eat_word("DCL-PROC") {
        let (name, span) = p.name()?;
        if p.symbols.contains_key(&name)
            || p.structures.contains_key(&name)
            || procedures
                .iter()
                .any(|proc: &crate::Procedure| proc.name == name)
        {
            return Err(fail(
                span,
                "Procedure name conflicts with another declaration",
            ));
        }
        if procedures.len() >= 32 {
            return Err(fail(span, "At most 32 internal procedures"));
        }
        p.expect_mark(";")?;
        let globals = p.symbols.clone();
        p.local_names.clear();
        p.local_scope = true;
        p.result = None;
        let mut parameters = vec![];
        if p.eat_word("DCL-PI") {
            p.expect_mark("*")?;
            p.expect_word("N")?;
            if !p.mark(";") {
                p.result = Some(p.data_type()?);
            }
            p.expect_mark(";")?;
            while !p.word("END-PI") {
                let (name, at) = p.name()?;
                let kind = p.data_type()?;
                if !p.eat_word("VALUE") {
                    return Err(fail(
                        at,
                        "Parameters require explicit VALUE; reference/CONST are not supported",
                    ));
                }
                if p.word("INZ") {
                    return Err(fail(at, "Parameter defaults are unsupported"));
                }
                if parameters.len() >= 16 {
                    return Err(fail(at, "At most 16 VALUE parameters"));
                }
                p.declare(name.clone(), kind, at)?;
                parameters.push(name);
            }
            p.expect_word("END-PI")?;
            p.expect_mark(";")?;
        }
        while p.word("DCL-S") {
            p.declaration()?;
        }
        if p.word("DCL-DS") {
            return Err(fail(
                p.peek().span,
                "Local data structures are not supported",
            ));
        }
        p.loops = 0;
        let body = p.block(0, &["END-PROC"])?;
        p.expect_word("END-PROC")?;
        p.expect_mark(";")?;
        if p.result.is_some() && !must_return(&body) {
            return Err(fail(
                span,
                "Typed procedure must return a value on every fallthrough path",
            ));
        }
        let locals = p
            .local_names
            .iter()
            .map(|name| (name.clone(), p.symbols[name].clone()))
            .collect();
        procedures.push(crate::Procedure {
            name,
            body,
            span,
            parameters,
            locals,
            result: p.result,
        });
        p.symbols = globals;
        p.local_names.clear();
        p.local_scope = false;
        p.result = None;
    }
    if p.peek().kind != TokenKind::End {
        return Err(fail(
            p.peek().span,
            "Only procedure declarations may follow the main body",
        ));
    }
    let program = Program {
        symbols: p.symbols,
        structures: p.structures,
        body,
        procedures,
    };
    validate_calls(&program.body, &program, &program.symbols)?;
    for proc in &program.procedures {
        for (name, symbol) in &proc.locals {
            if program.procedures.iter().any(|p| p.name == *name) {
                return Err(fail(
                    symbol.span,
                    "Local/parameter name conflicts with a procedure",
                ));
            }
        }
        let mut symbols = program.symbols.clone();
        symbols.extend(proc.locals.clone());
        validate_calls(&proc.body, &program, &symbols)?;
    }
    Ok(program)
}
struct Parser {
    tokens: Vec<Token>,
    at: usize,
    symbols: BTreeMap<String, Symbol>,
    structures: BTreeMap<String, Span>,
    characters: usize,
    statements: usize,
    allow_sql: bool,
    sql_count: usize,
    loops: usize,
    local_names: BTreeSet<String>,
    local_scope: bool,
    result: Option<Type>,
}
impl Parser {
    fn peek(&self) -> &Token {
        &self.tokens[self.at]
    }
    fn take(&mut self) -> Token {
        let t = self.peek().clone();
        if t.kind != TokenKind::End {
            self.at += 1;
        }
        t
    }
    fn word(&self, w: &str) -> bool {
        matches!(&self.peek().kind,TokenKind::Word(s)if s==w)
    }
    fn eat_word(&mut self, w: &str) -> bool {
        if self.word(w) {
            self.take();
            true
        } else {
            false
        }
    }
    fn mark(&self, m: &str) -> bool {
        matches!(&self.peek().kind,TokenKind::Mark(s)if *s==m)
    }
    fn eat_mark(&mut self, m: &str) -> bool {
        if self.mark(m) {
            self.take();
            true
        } else {
            false
        }
    }
    fn expect_mark(&mut self, m: &str) -> Result<(), Diagnostic> {
        if self.eat_mark(m) {
            Ok(())
        } else {
            Err(fail(self.peek().span, format!("Expected '{m}'")))
        }
    }
    fn expect_word(&mut self, w: &str) -> Result<(), Diagnostic> {
        if self.eat_word(w) {
            Ok(())
        } else {
            Err(fail(self.peek().span, format!("Expected {w}")))
        }
    }
    fn name(&mut self) -> Result<(String, Span), Diagnostic> {
        let t = self.take();
        let TokenKind::Word(name) = t.kind else {
            return Err(fail(t.span, "Expected an identifier"));
        };
        if normalize(&name).is_none()
            || matches!(
                name.as_str(),
                "DCL"
                    | "END"
                    | "DCL-S"
                    | "DCL-DS"
                    | "END-DS"
                    | "QUALIFIED"
                    | "CHAR"
                    | "PACKED"
                    | "IND"
                    | "INT"
                    | "INZ"
                    | "DCL-PROC"
                    | "END-PROC"
                    | "DCL-PI"
                    | "END-PI"
                    | "DOW"
                    | "DOU"
                    | "ENDDO"
                    | "LEAVE"
                    | "ITER"
                    | "RETURN"
                    | "IF"
                    | "ELSE"
                    | "ENDIF"
                    | "AND"
                    | "OR"
                    | "NOT"
                    | "ON"
                    | "OFF"
            )
        {
            return Err(fail(
                t.span,
                "Identifier requires 1-32 letters/digits/underscore, beginning with a letter, and must not be reserved",
            ));
        }
        Ok((name, t.span))
    }
    fn unsigned(&mut self) -> Result<u32, Diagnostic> {
        let t = self.take();
        match t.kind {
            TokenKind::Number(n) if n.bytes().all(|b| b.is_ascii_digit()) => n
                .parse()
                .map_err(|_| fail(t.span, "Type parameter is too large")),
            _ => Err(fail(
                t.span,
                "Expected a constant unsigned integer type parameter",
            )),
        }
    }
    fn data_type(&mut self) -> Result<Type, Diagnostic> {
        let t = self.take();
        match t.kind {
            TokenKind::Word(ref w) if w == "CHAR" => {
                self.expect_mark("(")?;
                let n = self.unsigned()?;
                self.expect_mark(")")?;
                if !(1..=4096).contains(&n) {
                    return Err(fail(t.span, "CHAR requires length 1-4096"));
                }
                Ok(Type::Character(n as usize))
            }
            TokenKind::Word(ref w) if w == "PACKED" => {
                self.expect_mark("(")?;
                let p = self.unsigned()?;
                self.expect_mark(":")?;
                let s = self.unsigned()?;
                self.expect_mark(")")?;
                Ok(Type::Packed(
                    DecimalType::new(p, s).map_err(|e| fail(t.span, e.to_string()))?,
                ))
            }
            TokenKind::Word(ref w) if w == "IND" => Ok(Type::Indicator),
            TokenKind::Word(ref w) if w == "INT" => {
                self.expect_mark("(")?;
                let digits = self.unsigned()?;
                self.expect_mark(")")?;
                if digits != 5 {
                    return Err(fail(t.span, "Only INT(5), signed 16-bit, is supported"));
                }
                Ok(Type::Integer16)
            }
            _ => Err(fail(
                t.span,
                "Supported types are CHAR(n), PACKED(p:s), INT(5) and IND",
            )),
        }
    }
    fn constant(&mut self) -> Result<Value, Diagnostic> {
        let negative = self.eat_mark("-");
        let positive = !negative && self.eat_mark("+");
        let signed = negative || positive;
        let t = self.take();
        let value = match t.kind {
            TokenKind::Text(text) if !signed => Value::Text(text),
            TokenKind::Number(text) => {
                let mut n = runtime::literal(&text, t.span)?;
                if negative {
                    n.coefficient = -n.coefficient;
                }
                Value::Number(n)
            }
            TokenKind::Mark("*") if !signed => {
                if self.eat_word("ON") {
                    Value::Boolean(true)
                } else if self.eat_word("OFF") {
                    Value::Boolean(false)
                } else {
                    return Err(fail(t.span, "Expected *ON or *OFF"));
                }
            }
            _ => {
                return Err(fail(
                    t.span,
                    "INZ requires a numeric, character or indicator literal",
                ));
            }
        };
        Ok(value)
    }
    fn declare(&mut self, name: String, kind: Type, span: Span) -> Result<(), Diagnostic> {
        if self.symbols.len() >= 256 {
            return Err(fail(span, "Program exceeds 256 variables/subfields"));
        }
        if (self.symbols.contains_key(&name)
            && (!self.local_scope || self.local_names.contains(&name)))
            || (self.local_scope && self.structures.contains_key(&name))
        {
            return Err(fail(
                span,
                format!("Duplicate/conflicting declaration {name}"),
            ));
        }
        if self.local_scope {
            self.local_names.insert(name.clone());
        }
        if let Type::Character(length) = kind {
            self.characters += length;
            if self.characters > 65536 {
                return Err(fail(span, "Program exceeds 65536 character-storage bytes"));
            }
        }
        let initial = if self.eat_word("INZ") {
            self.expect_mark("(")?;
            let value = self.constant()?;
            self.expect_mark(")")?;
            runtime::coerce(kind, value, span)?
        } else {
            runtime::default_value(kind)
        };
        self.expect_mark(";")?;
        self.symbols.insert(
            name,
            Symbol {
                kind,
                span,
                initial,
            },
        );
        Ok(())
    }
    fn declaration(&mut self) -> Result<(), Diagnostic> {
        let scalar = self.eat_word("DCL-S");
        if !scalar {
            self.expect_word("DCL-DS")?;
        }
        let (name, span) = self.name()?;
        if self.structures.contains_key(&name) || self.symbols.contains_key(&name) {
            return Err(fail(span, format!("Duplicate declaration {name}")));
        }
        if scalar {
            let kind = self.data_type()?;
            return self.declare(name, kind, span);
        }
        if self.structures.len() >= 32 {
            return Err(fail(span, "Program exceeds 32 structures"));
        }
        self.expect_word("QUALIFIED")?;
        self.expect_mark(";")?;
        self.structures.insert(name.clone(), span);
        let mut count = 0;
        while !self.word("END-DS") {
            let (member, at) = self.name()?;
            let kind = self.data_type()?;
            self.declare(format!("{name}.{member}"), kind, at)?;
            count += 1;
            if count > 128 {
                return Err(fail(at, "Structure exceeds 128 subfields"));
            }
        }
        self.take();
        self.expect_mark(";")?;
        if count == 0 {
            return Err(fail(span, "Structure requires at least one subfield"));
        }
        Ok(())
    }
    fn reference(&mut self) -> Result<(String, Span), Diagnostic> {
        let t = self.take();
        let TokenKind::Word(mut name) = t.kind else {
            return Err(fail(t.span, "Expected a declared variable"));
        };
        if self.eat_mark(".") {
            let member = self.take();
            let TokenKind::Word(field) = member.kind else {
                return Err(fail(member.span, "Expected a qualified subfield"));
            };
            name.push('.');
            name.push_str(&field);
        }
        if !self.symbols.contains_key(&name) {
            return Err(fail(
                t.span,
                format!("Unsupported statement or undeclared variable {name}"),
            ));
        }
        Ok((name, t.span))
    }
    fn block(&mut self, depth: usize, stops: &[&str]) -> Result<Vec<Statement>, Diagnostic> {
        if depth > 32 {
            return Err(fail(self.peek().span, "Block nesting exceeds 32"));
        }
        let mut body = vec![];
        while self.peek().kind != TokenKind::End {
            if stops.iter().any(|s| self.word(s)) {
                break;
            }
            if ["ELSE", "ENDIF", "ENDDO", "END-PROC", "DCL-PROC"]
                .iter()
                .any(|s| self.word(s))
            {
                return Err(fail(
                    self.peek().span,
                    "Unexpected block terminator or nested procedure",
                ));
            }
            self.statements += 1;
            if self.statements > 2048 {
                return Err(fail(self.peek().span, "Program exceeds 2048 statements"));
            }
            if let TokenKind::Sql(raw) = self.peek().kind.clone() {
                if !self.allow_sql {
                    return Err(fail(
                        self.peek().span,
                        "Embedded SQL requires sql::SqlProgram::precompile; ordinary execution is not connected",
                    ));
                }
                self.sql_count += 1;
                if self.sql_count > 256 {
                    return Err(fail(
                        self.peek().span,
                        "Program exceeds 256 embedded SQL statements",
                    ));
                }
                self.take();
                let instruction = crate::sql::compile(raw, &self.symbols)?;
                if self.local_scope && sql_uses_locals(&instruction, &self.local_names) {
                    return Err(fail(
                        instruction.span(),
                        "SQL hosts local to a procedure need an activation binding; only global hosts supported",
                    ));
                }
                body.push(Statement::Sql(instruction));
            } else if self.eat_word("IF") {
                let condition = self.expression(0, 0)?;
                if condition.class != Class::Boolean {
                    return Err(fail(
                        condition.span,
                        "IF requires an indicator or comparison",
                    ));
                }
                self.expect_mark(";")?;
                let yes = self.block(depth + 1, &["ELSE", "ENDIF"])?;
                let no = if self.eat_word("ELSE") {
                    self.expect_mark(";")?;
                    self.block(depth + 1, &["ENDIF"])?
                } else {
                    vec![]
                };
                self.expect_word("ENDIF")?;
                self.expect_mark(";")?;
                body.push(Statement::If { condition, yes, no });
            } else if self.word("DOW") || self.word("DOU") {
                let until = self.word("DOU");
                let span = self.take().span;
                let condition = self.expression(0, 0)?;
                if condition.class != Class::Boolean {
                    return Err(fail(
                        condition.span,
                        "DOW/DOU requires an indicator or comparison",
                    ));
                }
                self.expect_mark(";")?;
                self.loops += 1;
                let nested = self.block(depth + 1, &["ENDDO"])?;
                self.loops -= 1;
                self.expect_word("ENDDO")?;
                self.expect_mark(";")?;
                body.push(Statement::Loop {
                    condition,
                    until,
                    body: nested,
                    span,
                });
            } else if self.word("LEAVE") || self.word("ITER") || self.word("RETURN") {
                let leave = self.word("LEAVE");
                let iterate = self.word("ITER");
                let span = self.take().span;
                if (leave || iterate) && self.loops == 0 {
                    return Err(fail(
                        span,
                        "LEAVE/ITER requires an enclosing loop in this procedure",
                    ));
                }
                if leave || iterate {
                    self.expect_mark(";")?;
                    body.push(if leave {
                        Statement::Leave(span)
                    } else {
                        Statement::Iterate(span)
                    });
                } else {
                    let value = if self.mark(";") {
                        None
                    } else {
                        Some(self.expression(0, 0)?)
                    };
                    if value.as_ref().map(|e| e.class) != self.result.map(|t| t.class()) {
                        return Err(fail(
                            span,
                            "RETURN value does not match the procedure result",
                        ));
                    }
                    self.expect_mark(";")?;
                    body.push(Statement::Return { value, span });
                }
            } else if matches!(self.peek().kind, TokenKind::Word(_))
                && self
                    .tokens
                    .get(self.at + 1)
                    .is_some_and(|t| t.kind == TokenKind::Mark("("))
            {
                let (name, span) = self.name()?;
                let args = self.arguments()?;
                self.expect_mark(";")?;
                body.push(Statement::Call {
                    name,
                    args,
                    target: None,
                    span,
                });
            } else {
                let (name, span) = self.reference()?;
                let kind = self.symbols[&name].kind;
                let t = self.take();
                let op = match t.kind {
                    TokenKind::Mark(op @ ("=" | "+=" | "-=" | "*=")) => op,
                    _ => return Err(fail(t.span, "Expected assignment =, +=, -= or *=")),
                };
                if op == "="
                    && matches!(self.peek().kind, TokenKind::Word(_))
                    && self
                        .tokens
                        .get(self.at + 1)
                        .is_some_and(|t| t.kind == TokenKind::Mark("("))
                {
                    let (callee, at) = self.name()?;
                    let args = self.arguments()?;
                    self.expect_mark(";")?;
                    body.push(Statement::Call {
                        name: callee,
                        args,
                        target: Some(name),
                        span: at,
                    });
                    continue;
                }
                let value = self.expression(0, 0)?;
                self.expect_mark(";")?;
                if value.class != kind.class() || (op != "=" && kind.class() != Class::Number) {
                    return Err(fail(
                        span,
                        "Assignment type does not match its target; compound assignment requires a number",
                    ));
                }
                body.push(Statement::Assign {
                    name,
                    op,
                    value,
                    span,
                });
            }
        }
        Ok(body)
    }
    fn arguments(&mut self) -> Result<Vec<Expr>, Diagnostic> {
        self.expect_mark("(")?;
        let mut args = vec![];
        if !self.mark(")") {
            loop {
                args.push(self.expression(0, 0)?);
                if args.len() > 16 {
                    return Err(fail(self.peek().span, "At most 16 call arguments"));
                }
                if !self.eat_mark(":") {
                    break;
                }
            }
        }
        self.expect_mark(")")?;
        Ok(args)
    }
    fn expression(&mut self, min: u8, level: usize) -> Result<Expr, Diagnostic> {
        if level > 32 {
            return Err(fail(self.peek().span, "Expression nesting exceeds 32"));
        }
        let mut left = self.primary(level)?;
        loop {
            let op = match &self.peek().kind {
                TokenKind::Word(w) if w == "OR" => ("OR", 1),
                TokenKind::Word(w) if w == "AND" => ("AND", 2),
                TokenKind::Mark(op @ ("=" | "<>" | "<" | "<=" | ">" | ">=")) => (*op, 3),
                TokenKind::Mark(op @ ("+" | "-")) => (*op, 4),
                TokenKind::Mark("*") => ("*", 5),
                _ => break,
            };
            if op.1 < min {
                break;
            }
            let at = self.take().span;
            let right = self.expression(op.1 + 1, level + 1)?;
            let class = match op.0 {
                "+" | "-" | "*" if left.class == Class::Number && right.class == Class::Number => {
                    Class::Number
                }
                "AND" | "OR" if left.class == Class::Boolean && right.class == Class::Boolean => {
                    Class::Boolean
                }
                "=" | "<>" if left.class == right.class => Class::Boolean,
                "<" | "<=" | ">" | ">="
                    if left.class == right.class && left.class != Class::Boolean =>
                {
                    Class::Boolean
                }
                _ => return Err(fail(at, "Operator operands have incompatible types")),
            };
            let depth = left.depth.max(right.depth) + 1;
            if depth > 32 {
                return Err(fail(at, "Expression tree exceeds depth 32"));
            }
            left = Expr {
                kind: ExprKind::Binary(op.0, Box::new(left), Box::new(right)),
                class,
                span: at,
                depth,
            };
        }
        Ok(left)
    }
    fn primary(&mut self, level: usize) -> Result<Expr, Diagnostic> {
        let t = self.peek().clone();
        if self.eat_mark("(") {
            let value = self.expression(0, level + 1)?;
            self.expect_mark(")")?;
            return Ok(value);
        }
        let unary = if self.eat_mark("-") {
            Some("-")
        } else if self.eat_mark("+") {
            Some("+")
        } else if self.eat_word("NOT") {
            Some("NOT")
        } else {
            None
        };
        if let Some(op) = unary {
            let value = self.expression(if op == "NOT" { 3 } else { 6 }, level + 1)?;
            if value.class
                != if op == "NOT" {
                    Class::Boolean
                } else {
                    Class::Number
                }
            {
                return Err(fail(t.span, "Unary operator has an incompatible operand"));
            }
            let depth = value.depth + 1;
            if depth > 32 {
                return Err(fail(t.span, "Expression tree exceeds depth 32"));
            }
            let class = value.class;
            return Ok(Expr {
                kind: ExprKind::Unary(op, Box::new(value)),
                class,
                span: t.span,
                depth,
            });
        }
        let (kind, class) = match t.kind {
            TokenKind::Text(text) => {
                self.take();
                (ExprKind::Literal(Value::Text(text)), Class::Text)
            }
            TokenKind::Number(text) => {
                self.take();
                (
                    ExprKind::Literal(Value::Number(runtime::literal(&text, t.span)?)),
                    Class::Number,
                )
            }
            TokenKind::Mark("*") => {
                self.take();
                let on = if self.eat_word("ON") {
                    true
                } else if self.eat_word("OFF") {
                    false
                } else {
                    return Err(fail(t.span, "Expected *ON or *OFF"));
                };
                (ExprKind::Literal(Value::Boolean(on)), Class::Boolean)
            }
            TokenKind::Word(_) => {
                let (name, _) = self.reference()?;
                let class = self.symbols[&name].kind.class();
                (ExprKind::Variable(name), class)
            }
            _ => {
                return Err(fail(
                    t.span,
                    "Expected an expression; calls, builtins and other operations are unsupported",
                ));
            }
        };
        Ok(Expr {
            kind,
            class,
            span: t.span,
            depth: 1,
        })
    }
}

fn validate_calls(
    body: &[Statement],
    program: &Program,
    symbols: &BTreeMap<String, Symbol>,
) -> Result<(), Diagnostic> {
    for statement in body {
        match statement {
            Statement::Call {
                name,
                args,
                target,
                span,
            } => {
                let proc = program
                    .procedures
                    .iter()
                    .find(|p| p.name == *name)
                    .ok_or_else(|| fail(*span, format!("Unknown internal procedure {name}")))?;
                if args.len() != proc.parameters.len()
                    || args
                        .iter()
                        .zip(&proc.parameters)
                        .any(|(arg, name)| arg.class != proc.locals[name].kind.class())
                {
                    return Err(fail(
                        *span,
                        "VALUE argument count/type does not match procedure interface",
                    ));
                }
                let actual = target.as_ref().map(|n| symbols[n].kind.class());
                if actual != proc.result.map(|t| t.class()) {
                    return Err(fail(
                        *span,
                        "Procedure result must match an assignment target, or both must be void",
                    ));
                }
            }
            Statement::If { yes, no, .. } => {
                validate_calls(yes, program, symbols)?;
                validate_calls(no, program, symbols)?;
            }
            Statement::Loop { body, .. } => validate_calls(body, program, symbols)?,
            _ => (),
        }
    }
    Ok(())
}
fn must_return(body: &[Statement]) -> bool {
    body.iter().any(|s| match s {
        Statement::Return { value: Some(_), .. } => true,
        Statement::If { yes, no, .. } => must_return(yes) && must_return(no),
        _ => false,
    })
}
fn sql_uses_locals(instruction: &crate::sql::SqlInstruction, names: &BTreeSet<String>) -> bool {
    use crate::sql::InstructionKind as I;
    let hosts: Vec<_> = match instruction.kind() {
        I::Statement(p) | I::DeclareCursor { query: p, .. } => {
            p.parameters().iter().chain(p.targets()).collect()
        }
        I::FetchCursor { output, .. } => output.targets().iter().collect(),
        _ => vec![],
    };
    hosts
        .iter()
        .any(|h| names.contains(&h.name) || h.indicator.as_ref().is_some_and(|n| names.contains(n)))
}
