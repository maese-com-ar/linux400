use super::expr::{Expr, Kind};
use super::{
    Argument, CallerFrame, Declaration, DynamicHost, ExecuteError, Fault, Frame, Step, Width, name,
    tokens,
};
use std::collections::BTreeMap;

enum Statement {
    Assign(String, Expr),
    Message(String),
    Sql(String),
    Return,
    Group(Block),
    If {
        condition: Expr,
        then: Block,
        otherwise: Option<Block>,
    },
    While(Expr, Block),
}
struct Block {
    statements: Vec<Statement>,
    entry: bool,
    end: bool,
}
pub struct Template {
    definitions: Vec<Declaration>,
    parameters: Vec<String>,
    body: Block,
}
struct Parser {
    lines: Vec<Vec<String>>,
    at: usize,
    used: usize,
    definitions: Vec<Declaration>,
    symbols: BTreeMap<String, Width>,
    parameters: Vec<String>,
    declaring: bool,
}
fn exactly(tokens: &[String], key: &str) -> bool {
    tokens.len() == 1 && tokens[0].eq_ignore_ascii_case(key)
}
fn fields(values: &[String], allowed: &[&str]) -> Result<BTreeMap<String, String>, Fault> {
    let mut result = BTreeMap::new();
    for token in &values[1..] {
        let (key, value) = crate::cl::named_argument(token)
            .map_err(|e| Fault::Syntax(e.to_string()))?
            .ok_or(Fault::Unsupported)?;
        if !allowed.contains(&key.as_str())
            || !token.to_ascii_uppercase().starts_with(&format!("{key}("))
            || result.insert(key, value).is_some()
        {
            return Err(Fault::Unsupported);
        }
    }
    Ok(result)
}
fn required<'a>(fields: &'a BTreeMap<String, String>, key: &str) -> Result<&'a str, Fault> {
    fields
        .get(key)
        .map(String::as_str)
        .ok_or(Fault::Unsupported)
}
fn literal(values: &[String], key: &str, maximum: usize) -> Result<String, Fault> {
    if values.len() != 2 {
        return Err(Fault::Unsupported);
    }
    let f = fields(values, &[key])?;
    let raw = required(&f, key)?;
    let text = crate::cl::decode_value(raw);
    if crate::cl::quote_value(&text) != raw || !raw.starts_with('\'') || text.len() > maximum {
        return Err(Fault::Unsupported);
    }
    Ok(text)
}
impl Parser {
    fn charge(&mut self) -> Result<(), Fault> {
        self.used += 1;
        if self.used > 128 {
            Err(Fault::Capacity)
        } else {
            Ok(())
        }
    }
    fn declaration(&mut self, values: &[String]) -> Result<(), Fault> {
        let f = fields(values, &["VAR", "TYPE", "LEN", "VALUE"])?;
        let key = name(required(&f, "VAR")?)?;
        if self.symbols.contains_key(&key) {
            return Err(Fault::DuplicateName);
        }
        if !required(&f, "TYPE")?.eq_ignore_ascii_case("*INT") {
            return Err(Fault::Unsupported);
        }
        let width = Width::parse(f.get("LEN").map(String::as_str).unwrap_or("4"))?;
        let initial = f
            .get("VALUE")
            .map(|v| v.parse::<i64>().map_err(|_| Fault::Unsupported))
            .transpose()?;
        if initial.is_some_and(|v| !width.fits(v)) {
            return Err(Fault::Overflow);
        }
        if initial.is_some() && self.parameters.iter().any(|p| p == &format!("&{key}")) {
            return Err(Fault::Unsupported);
        }
        self.symbols.insert(key.clone(), width);
        self.definitions.push(Declaration {
            name: format!("&{key}"),
            width,
            initial,
        });
        Ok(())
    }
    fn simple(&self, values: &[String]) -> Result<Statement, Fault> {
        if exactly(values, "RETURN") {
            return Ok(Statement::Return);
        }
        match values.first().map(|v| v.to_ascii_uppercase()).as_deref() {
            Some("SNDPGMMSG") => Ok(Statement::Message(literal(values, "MSG", 4096)?)),
            Some("RUNSQL") => {
                let sql = literal(values, "SQL", 5000)?;
                if sql.is_empty() {
                    return Err(Fault::Unsupported);
                }
                Ok(Statement::Sql(sql))
            }
            Some("CHGVAR") => {
                let f = fields(values, &["VAR", "VALUE"])?;
                let target = name(required(&f, "VAR")?)?;
                let width = *self.symbols.get(&target).ok_or(Fault::UnknownVariable)?;
                let value = Expr::parse(
                    required(&f, "VALUE")?,
                    Kind::Integer,
                    &self.symbols,
                    Some(width),
                )?;
                Ok(Statement::Assign(format!("&{target}"), value))
            }
            _ => Err(Fault::Unsupported),
        }
    }
    fn group(&mut self, depth: usize) -> Result<Block, Fault> {
        if depth >= 16 {
            return Err(Fault::Depth);
        }
        self.sequence("ENDDO", depth + 1)
    }
    fn while_statement(&mut self, values: &[String], depth: usize) -> Result<Statement, Fault> {
        if values.len() != 2 {
            return Err(Fault::Unsupported);
        }
        let f = fields(values, &["COND"])?;
        let condition = Expr::parse(required(&f, "COND")?, Kind::Logical, &self.symbols, None)?;
        let body = self.group(depth)?;
        Ok(Statement::While(condition, body))
    }
    fn command(&mut self, values: &[String], depth: usize) -> Result<Block, Fault> {
        self.charge()?;
        if exactly(values, "DO") {
            let mut block = self.group(depth)?;
            block.entry = true;
            Ok(block)
        } else {
            let statement = if values
                .first()
                .is_some_and(|v| v.eq_ignore_ascii_case("DOWHILE"))
            {
                self.while_statement(values, depth)?
            } else {
                self.simple(values)?
            };
            Ok(Block {
                statements: vec![statement],
                entry: false,
                end: false,
            })
        }
    }
    fn sequence(&mut self, end: &str, depth: usize) -> Result<Block, Fault> {
        let mut result = Vec::new();
        while let Some(values) = self.lines.get(self.at).cloned() {
            self.at += 1;
            if exactly(&values, end) {
                if end == "ENDDO" {
                    self.charge()?;
                }
                return Ok(Block {
                    statements: result,
                    entry: false,
                    end: end == "ENDDO",
                });
            }
            if exactly(&values, "ENDPGM") || exactly(&values, "ENDDO") {
                return Err(Fault::Unsupported);
            }
            self.charge()?;
            if values
                .first()
                .is_some_and(|v| v.eq_ignore_ascii_case("DCL"))
            {
                if !self.declaring || depth != 0 {
                    return Err(Fault::Unsupported);
                }
                self.declaration(&values)?;
                continue;
            }
            self.declaring = false;
            let statement = match values.first().map(|v| v.to_ascii_uppercase()).as_deref() {
                Some("IF") => {
                    let f = fields(&values, &["COND", "THEN"])?;
                    let condition =
                        Expr::parse(required(&f, "COND")?, Kind::Logical, &self.symbols, None)?;
                    let then = self.command(&tokens(required(&f, "THEN")?)?, depth)?;
                    Statement::If {
                        condition,
                        then,
                        otherwise: None,
                    }
                }
                Some("ELSE") => {
                    if values.len() != 2 {
                        return Err(Fault::Unsupported);
                    }
                    let f = fields(&values, &["CMD"])?;
                    let alternative = self.command(&tokens(required(&f, "CMD")?)?, depth)?;
                    match result.last_mut() {
                        Some(Statement::If { otherwise, .. }) if otherwise.is_none() => {
                            *otherwise = Some(alternative)
                        }
                        _ => return Err(Fault::Unsupported),
                    }
                    continue;
                }
                Some("DO") if exactly(&values, "DO") => Statement::Group(self.group(depth)?),
                Some("DOWHILE") => self.while_statement(&values, depth)?,
                _ => self.simple(&values)?,
            };
            result.push(statement);
        }
        Err(Fault::Unsupported)
    }
}
fn pulse<H: DynamicHost>(
    host: &mut H,
    frame: &Frame<'_>,
    kind: Step,
) -> Result<(), ExecuteError<H::Error>> {
    if !frame.matches(host.scope()) {
        return Err(ExecuteError::Local(Fault::ForeignScope));
    }
    #[cfg(test)]
    let _checkpoint = crate::execution_witness::checkpoint(kind);
    host.checkpoint(kind).map_err(ExecuteError::Host)?;
    if !frame.matches(host.scope()) {
        return Err(ExecuteError::Local(Fault::ForeignScope));
    }
    Ok(())
}
struct Executor<'a, H: DynamicHost> {
    host: &'a mut H,
    visits: usize,
}
impl<H: DynamicHost> Executor<'_, H> {
    fn visit(&mut self, frame: &Frame<'_>) -> Result<(), ExecuteError<H::Error>> {
        if self.visits >= 128 {
            return Err(ExecuteError::Local(Fault::Capacity));
        }
        self.visits += 1;
        pulse(self.host, frame, Step::Statement)
    }
    fn value(
        &mut self,
        expression: &Expr,
        frame: &Frame<'_>,
    ) -> Result<super::expr::Value, ExecuteError<H::Error>> {
        expression.evaluate(frame, &mut || pulse(self.host, frame, Step::Expression))
    }
    fn block(
        &mut self,
        block: &Block,
        frame: &mut Frame<'_>,
    ) -> Result<bool, ExecuteError<H::Error>> {
        if block.entry {
            self.visit(frame)?;
        }
        for statement in &block.statements {
            if let Statement::While(condition, body) = statement {
                loop {
                    self.visit(frame)?;
                    #[cfg(test)]
                    crate::execution_witness::current(
                        crate::execution_witness::Kind::EngineStatement,
                        0,
                    );
                    if !self
                        .value(condition, frame)?
                        .logical()
                        .map_err(ExecuteError::Local)?
                    {
                        break;
                    }
                    if self.block(body, frame)? {
                        return Ok(true);
                    }
                }
                continue;
            }
            self.visit(frame)?;
            #[cfg(test)]
            crate::execution_witness::current(crate::execution_witness::Kind::EngineStatement, 0);
            match statement {
                Statement::Return => return Ok(true),
                Statement::Assign(target, value) => {
                    let value = self
                        .value(value, frame)?
                        .integer()
                        .map_err(ExecuteError::Local)?;
                    let _mutation = self.host.mutation_boundary().map_err(ExecuteError::Host)?;
                    if !frame.matches(self.host.scope()) {
                        return Err(ExecuteError::Local(Fault::ForeignScope));
                    }
                    frame.write(target, value).map_err(ExecuteError::Local)?;
                }
                Statement::Message(text) => {
                    self.host.send_message(text).map_err(ExecuteError::Host)?
                }
                Statement::Sql(sql) => self.host.run_sql(sql).map_err(ExecuteError::Host)?,
                Statement::Group(body) => {
                    if self.block(body, frame)? {
                        return Ok(true);
                    }
                }
                Statement::If {
                    condition,
                    then,
                    otherwise,
                } => {
                    let selected = self
                        .value(condition, frame)?
                        .logical()
                        .map_err(ExecuteError::Local)?;
                    if selected {
                        if self.block(then, frame)? {
                            return Ok(true);
                        }
                    } else if let Some(body) = otherwise
                        && self.block(body, frame)?
                    {
                        return Ok(true);
                    }
                }
                Statement::While(..) => unreachable!(),
            }
        }
        if block.end {
            self.visit(frame)?;
        }
        Ok(false)
    }
}
impl Template {
    pub fn parameter_count(&self) -> usize {
        self.parameters.len()
    }

    pub fn parse(source: &str) -> Result<Self, Fault> {
        if source.len() > 65536 || source.contains('\0') {
            return Err(Fault::Capacity);
        }
        let source = crate::cl::strip_comments(source).map_err(|e| Fault::Syntax(e.to_string()))?;
        let lines = source
            .lines()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(tokens)
            .collect::<Result<Vec<_>, _>>()?;
        let first = lines.first().ok_or(Fault::Unsupported)?;
        if !first.first().is_some_and(|v| v.eq_ignore_ascii_case("PGM")) {
            return Err(Fault::Unsupported);
        }
        let f = fields(first, &["PARM"])?;
        let mut parameters = Vec::new();
        if let Some(raw) = f.get("PARM") {
            for raw in tokens(raw)? {
                let key = format!("&{}", name(&raw)?);
                if parameters.contains(&key) {
                    return Err(Fault::DuplicateName);
                }
                parameters.push(key);
            }
        }
        if first.len() != 1 + usize::from(f.contains_key("PARM")) || parameters.len() > 64 {
            return Err(Fault::ArgumentCount);
        }
        let mut parser = Parser {
            lines,
            at: 1,
            used: 0,
            definitions: Vec::new(),
            symbols: BTreeMap::new(),
            parameters,
            declaring: true,
        };
        let body = parser.sequence("ENDPGM", 0)?;
        if parser.at != parser.lines.len() {
            return Err(Fault::Unsupported);
        }
        if parser
            .parameters
            .iter()
            .any(|p| !parser.symbols.contains_key(&p[1..]))
        {
            return Err(Fault::UnknownVariable);
        }
        Ok(Self {
            definitions: parser.definitions,
            parameters: parser.parameters,
            body,
        })
    }
    pub fn execute<H: DynamicHost>(
        &self,
        host: &mut H,
        caller: &mut CallerFrame,
        arguments: &[Argument],
    ) -> Result<(), ExecuteError<H::Error>> {
        let scope = host.scope().clone();
        let mut frame = Frame::bind(
            &self.definitions,
            &self.parameters,
            arguments,
            caller,
            &scope,
        )
        .map_err(ExecuteError::Local)?;
        pulse(host, &frame, Step::Enter)?;
        let mut executor = Executor { host, visits: 0 };
        for _ in &self.definitions {
            executor.visit(&frame)?;
        }
        executor.block(&self.body, &mut frame)?;
        pulse(executor.host, &frame, Step::Exit)
    }
}
