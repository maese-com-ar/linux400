use crate::ast::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    message: String,
    line: Option<usize>,
    column: Option<usize>,
    cpf: &'static str,
}

impl ParseError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            line: None,
            column: None,
            cpf: "CPF0006",
        }
    }

    fn with_location(mut self, line: usize, column: usize) -> Self {
        self.line = Some(line);
        self.column = Some(column);
        self
    }

    pub fn cpf(&self) -> &'static str {
        self.cpf
    }

    pub fn line(&self) -> Option<usize> {
        self.line
    }

    pub fn column(&self) -> Option<usize> {
        self.column
    }
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match (self.line, self.column) {
            (Some(line), Some(column)) => {
                write!(
                    f,
                    "{} line={} column={}: {}",
                    self.cpf, line, column, self.message
                )
            }
            _ => write!(f, "{}: {}", self.cpf, self.message),
        }
    }
}

impl std::error::Error for ParseError {}

enum Frame {
    Root(Vec<Statement>),
    If {
        condition: Condition,
        then_branch: Vec<Statement>,
        else_branch: Vec<Statement>,
        in_else: bool,
    },
    Do(Vec<Statement>),
    While {
        condition: Condition,
        body: Vec<Statement>,
        until: bool,
    },
}

impl Frame {
    fn push(&mut self, statement: Statement) {
        match self {
            Frame::Root(statements) | Frame::Do(statements) => statements.push(statement),
            Frame::While { body, .. } => body.push(statement),
            Frame::If {
                then_branch,
                else_branch,
                in_else,
                ..
            } => {
                if *in_else {
                    else_branch.push(statement);
                } else {
                    then_branch.push(statement);
                }
            }
        }
    }
}

pub fn parse_file(source: &str) -> Result<Program, ParseError> {
    parse_located(source).map(|(program, _)| program)
}

/// Return the physical source line of each flattened command. An inline
/// command shares its enclosing line. Structural markers have no opcode.
pub fn parse_located(source: &str) -> Result<(Program, Vec<usize>), ParseError> {
    if let Some(offset) = source.find('\0') {
        return Err(
            ParseError::new("NUL is not representable in CL text source").with_location(
                source[..offset].bytes().filter(|b| *b == b'\n').count() + 1,
                1,
            ),
        );
    }
    let source = l400::cl::strip_comments(source).map_err(|error| {
        let prefix = &source[..error.offset];
        let line = prefix.bytes().filter(|ch| *ch == b'\n').count() + 1;
        let column = prefix
            .rsplit('\n')
            .next()
            .unwrap_or_default()
            .chars()
            .count()
            + 1;
        ParseError::new(error.message).with_location(line, column)
    })?;
    let mut frames = vec![Frame::Root(Vec::new())];
    let mut commands = Vec::new();
    let mut locations = Vec::new();
    let mut parameters = Vec::new();

    for (line_index, raw_line) in source.lines().enumerate() {
        let line_number = line_index + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        let upper = line.to_uppercase();
        if upper == "ELSE" || upper == "ELSE DO" || upper == "ELSEDO" {
            match frames.last_mut() {
                Some(Frame::If { in_else, .. }) => *in_else = true,
                _ => {
                    return Err(
                        ParseError::new("ELSE without matching IF").with_location(line_number, 1)
                    );
                }
            }
            continue;
        }
        if upper == "ENDDO" {
            let closed = frames.pop().ok_or_else(|| {
                ParseError::new("ENDDO without open block").with_location(line_number, 1)
            })?;
            let statement = match closed {
                Frame::If {
                    condition,
                    then_branch,
                    else_branch,
                    ..
                } => Statement::If {
                    condition,
                    then_branch,
                    else_branch,
                },
                Frame::While {
                    condition,
                    body,
                    until,
                } => Statement::While {
                    condition,
                    body,
                    until,
                },
                Frame::Do(statements) => {
                    for statement in statements {
                        frames
                            .last_mut()
                            .ok_or_else(|| {
                                ParseError::new("internal parser stack underflow")
                                    .with_location(line_number, 1)
                            })?
                            .push(statement);
                    }
                    continue;
                }
                Frame::Root(_) => {
                    return Err(
                        ParseError::new("ENDDO closes root block").with_location(line_number, 1)
                    );
                }
            };
            frames
                .last_mut()
                .ok_or_else(|| {
                    ParseError::new("internal parser stack underflow").with_location(line_number, 1)
                })?
                .push(statement);
            continue;
        }

        let command =
            parse_command_line(line).map_err(|error| error.with_location(line_number, 1))?;
        let in_loop = frames
            .iter()
            .any(|frame| matches!(frame, Frame::While { .. }));
        let nested = validate_inline_commands(&command, in_loop, 0)
            .map_err(|error| error.with_location(line_number, 1))?;
        locations.extend(std::iter::repeat_n(line_number, nested.len()));
        commands.extend(nested);
        if command.name == "IF" {
            let condition =
                parse_condition(&command).map_err(|error| error.with_location(line_number, 1))?;
            if command_uses_do(&command, "THEN") {
                frames.push(Frame::If {
                    condition,
                    then_branch: Vec::new(),
                    else_branch: Vec::new(),
                    in_else: false,
                });
            } else if let Some(inline) = named_param(&command, "THEN")
                .map(command_from_value)
                .transpose()
                .map_err(|error| error.with_location(line_number, 1))?
                .flatten()
            {
                frames.last_mut().unwrap().push(Statement::If {
                    condition,
                    then_branch: vec![Statement::Command(inline.clone())],
                    else_branch: Vec::new(),
                });
            } else {
                return Err(ParseError::new("IF requires THEN(DO) or THEN(command)")
                    .with_location(line_number, 1));
            }
            commands.push(command);
            locations.push(line_number);
            continue;
        }
        if command.name == "DO" {
            frames.push(Frame::Do(Vec::new()));
            commands.push(command);
            locations.push(line_number);
            continue;
        }
        if command.name == "DOWHILE" || command.name == "DOUNTIL" {
            let condition =
                parse_condition(&command).map_err(|error| error.with_location(line_number, 1))?;
            frames.push(Frame::While {
                condition,
                body: Vec::new(),
                until: command.name == "DOUNTIL",
            });
            commands.push(command);
            locations.push(line_number);
            continue;
        }

        if command.name == "MONMSG" {
            let msgid = named_param(&command, "MSGID")
                .map(value_to_plain)
                .or_else(|| first_positional(&command))
                .unwrap_or_else(|| "CPF0000".to_string());
            let exec = named_param(&command, "EXEC")
                .map(command_from_value)
                .transpose()
                .map_err(|error| error.with_location(line_number, 1))?
                .flatten();
            frames.last_mut().unwrap().push(Statement::MonMsg {
                msgid,
                exec: exec.clone(),
            });
            commands.push(command);
            locations.push(line_number);
            continue;
        }

        if command.name == "PGM" {
            parameters = named_param(&command, "PARM")
                .map(value_to_list)
                .unwrap_or_default()
                .into_iter()
                .filter_map(|value| match value {
                    Value::Variable(name) => Some(name),
                    _ => None,
                })
                .collect();
        }
        frames
            .last_mut()
            .unwrap()
            .push(Statement::Command(command.clone()));
        commands.push(command);
        locations.push(line_number);
    }

    if frames.len() != 1 {
        return Err(ParseError::new("unclosed DO/IF block"));
    }
    let statements = match frames.pop().unwrap() {
        Frame::Root(statements) => statements,
        _ => unreachable!(),
    };
    crate::declarations::validate(&commands, &parameters).map_err(|(index, message)| {
        ParseError::new(message).with_location(locations.get(index).copied().unwrap_or(1), 1)
    })?;
    Ok((
        Program {
            commands,
            statements,
            parameters,
        },
        locations,
    ))
}

// Flatten every embedded command for the existing type/helper/dependency
// analyses, while retaining its lexical source line and loop scope.
fn validate_inline_commands(
    command: &Command,
    in_loop: bool,
    depth: usize,
) -> Result<Vec<Command>, ParseError> {
    if depth > 32 {
        return Err(ParseError::new("inline command exceeds 32 embedded levels"));
    }
    validate_loop_scope(command, in_loop)?;
    if depth != 0
        && matches!(
            command.name.as_str(),
            "DO" | "DOWHILE" | "DOUNTIL" | "ELSE" | "ENDDO" | "PGM" | "ENDPGM" | "MONMSG"
        )
    {
        return Err(ParseError::new(
            "inline command cannot open/close a block or declare a monitor",
        ));
    }
    let key = match command.name.as_str() {
        "IF" => {
            parse_condition(command)?;
            "THEN"
        }
        "MONMSG" => "EXEC",
        _ => return Ok(Vec::new()),
    };
    let Some(value) = named_param(command, key) else {
        return if key == "EXEC" {
            Ok(Vec::new())
        } else {
            Err(ParseError::new(
                "IF requires THEN(command) or a top-level THEN(DO)",
            ))
        };
    };
    if command_uses_do(command, key) {
        return if depth == 0 && key == "THEN" {
            Ok(Vec::new())
        } else {
            Err(ParseError::new("inline command cannot open a DO block"))
        };
    }
    let child = command_from_value(value)?
        .ok_or_else(|| ParseError::new("inline command must not be empty"))?;
    let descendants = validate_inline_commands(&child, in_loop, depth + 1)?;
    let mut flattened = vec![child];
    flattened.extend(descendants);
    Ok(flattened)
}

fn validate_loop_scope(command: &Command, in_loop: bool) -> Result<(), ParseError> {
    if matches!(command.name.as_str(), "LEAVE" | "ITERATE") && !in_loop {
        return Err(ParseError::new(format!(
            "{} requires a lexically enclosing DOWHILE or DOUNTIL loop",
            command.name
        )));
    }
    Ok(())
}

fn parse_command_line(line: &str) -> Result<Command, ParseError> {
    let tokens = l400::cl::tokenize(line).map_err(|error| ParseError::new(error.message))?;
    let (name, args) = tokens
        .split_first()
        .ok_or_else(|| ParseError::new("expected CL command name"))?;
    l400::cl::validate_arguments(args).map_err(|error| ParseError::new(error.message))?;
    let mut command = Command {
        name: name.to_uppercase(),
        parameters: args
            .iter()
            .map(|token| {
                parse_parameter(
                    token,
                    ["IF", "DOWHILE", "DOUNTIL"]
                        .iter()
                        .any(|control| name.eq_ignore_ascii_case(control)),
                    name.eq_ignore_ascii_case("DCL") || name.eq_ignore_ascii_case("CHGVAR"),
                )
            })
            .collect::<Result<_, _>>()?,
    };
    if command.name == "RETURN" && !command.parameters.is_empty() {
        return Err(ParseError::new(
            "RETURN accepts no operands; RTNVAL/value-return ABI is not supported",
        ));
    }
    if matches!(command.name.as_str(), "LEAVE" | "ITERATE") && !command.parameters.is_empty() {
        return Err(ParseError::new(format!(
            "{} accepts no operands; labelled loop transfers are not supported",
            command.name
        )));
    }
    if matches!(command.name.as_str(), "DCL" | "CHGVAR")
        && !matches!(named_param(&command,"VAR"),Some(Value::Variable(name)) if !name.is_empty())
    {
        return Err(ParseError::new(format!(
            "{} requires VAR(&NAME) with one nonempty variable",
            command.name
        )));
    }
    crate::declarations::normalize(&mut command).map_err(ParseError::new)?;
    let control: Option<&[&str]> = match command.name.as_str() {
        "IF" => Some(&["COND", "THEN"]),
        "DOWHILE" | "DOUNTIL" => Some(&["COND"]),
        "DO" | "ENDPGM" | "ELSE" | "ENDDO" => Some(&[]),
        _ => None,
    };
    if let Some(allowed) = control
        && command
            .parameters
            .iter()
            .any(|p| !matches!(p,Parameter::Named(key,_) if allowed.contains(&key.as_str())))
    {
        return Err(ParseError::new(format!(
            "{} has an unsupported control parameter",
            command.name
        )));
    }
    Ok(command)
}

fn parse_parameter(token: &str, control: bool, assignment: bool) -> Result<Parameter, ParseError> {
    if let Some((key, raw)) =
        l400::cl::named_argument(token).map_err(|error| ParseError::new(error.message))?
    {
        let arithmetic = assignment && ["VALUE", "VAL"].contains(&key.as_str());
        let values = if control && key.eq_ignore_ascii_case("COND") {
            crate::conditions::values(&raw).map_err(ParseError::new)?
        } else if arithmetic {
            grouped_values(&raw, "VALUE").map_err(ParseError::new)?
        } else {
            l400::cl::tokenize(&raw)
                .map_err(|error| ParseError::new(error.message))?
                .iter()
                .map(|value| parse_value_token(value))
                .collect::<Vec<_>>()
        };
        let grouped_arithmetic = arithmetic && matches!(values.first(), Some(Value::List(_)));
        let value = if values.len() == 1
            && !(control && key.eq_ignore_ascii_case("COND"))
            && !grouped_arithmetic
        {
            values.into_iter().next().unwrap()
        } else {
            Value::List(values)
        };
        Ok(Parameter::Named(key, value))
    } else {
        Ok(Parameter::Positional(parse_value_token(token)))
    }
}

pub(crate) fn grouped_values(raw: &str, label: &str) -> Result<Vec<Value>, String> {
    fn nested(
        raw: &str,
        label: &str,
        depth: usize,
        remaining: &mut usize,
    ) -> Result<Vec<Value>, String> {
        if depth > 32 {
            return Err(format!("{label} exceeds 32 group/unary levels"));
        }
        l400::cl::tokenize(raw)
            .map_err(|e| e.message)?
            .into_iter()
            .map(|token| {
                *remaining = remaining
                    .checked_sub(1)
                    .ok_or_else(|| format!("{label} exceeds 256 tokens"))?;
                if let Some(inner) = token.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
                    Ok(Value::List(nested(inner, label, depth + 1, remaining)?))
                } else {
                    Ok(parse_value_token(&token))
                }
            })
            .collect()
    }
    let mut remaining = 256;
    nested(raw, label, 0, &mut remaining)
}

pub(crate) fn parse_value_token(token: &str) -> Value {
    let token = token.trim();
    if token.starts_with('\'') && token.ends_with('\'') && token.len() >= 2 {
        Value::StringLiteral(l400::cl::decode_value(token))
    } else if token.contains('(') {
        Value::Identifier(token.to_string())
    } else if token.starts_with('&') {
        Value::Variable(token.trim_start_matches('&').to_uppercase())
    } else if token.starts_with('*') {
        Value::Keyword(token.to_uppercase())
    } else {
        Value::Identifier(token.to_uppercase())
    }
}

fn named_param<'a>(command: &'a Command, key: &str) -> Option<&'a Value> {
    command
        .parameters
        .iter()
        .find_map(|parameter| match parameter {
            Parameter::Named(candidate, value) if candidate.eq_ignore_ascii_case(key) => {
                Some(value)
            }
            _ => None,
        })
}

fn first_positional(command: &Command) -> Option<String> {
    command
        .parameters
        .iter()
        .find_map(|parameter| match parameter {
            Parameter::Positional(value) => Some(value_to_plain(value)),
            _ => None,
        })
}

fn value_to_plain(value: &Value) -> String {
    match value {
        Value::StringLiteral(value)
        | Value::Keyword(value)
        | Value::Identifier(value)
        | Value::Variable(value) => value.clone(),
        Value::List(values) => values
            .iter()
            .map(value_to_plain)
            .collect::<Vec<_>>()
            .join(" "),
    }
}

fn value_to_list(value: &Value) -> Vec<Value> {
    match value {
        Value::List(values) => values.clone(),
        value => vec![value.clone()],
    }
}

fn parse_condition(command: &Command) -> Result<Condition, ParseError> {
    let value = named_param(command, "COND")
        .ok_or_else(|| ParseError::new(format!("{} requires COND(...)", command.name)))?;
    crate::conditions::parse(value)
        .map_err(|message| ParseError::new(format!("{} {message}", command.name)))
}

fn command_uses_do(command: &Command, key: &str) -> bool {
    named_param(command, key)
        .map(value_to_plain)
        .is_some_and(|value| value.eq_ignore_ascii_case("DO"))
}

pub fn command_from_value(value: &Value) -> Result<Option<Command>, ParseError> {
    let value = value_to_plain(value);
    if value.eq_ignore_ascii_case("DO") || value.trim().is_empty() {
        Ok(None)
    } else {
        parse_command_line(&value).map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn located_commands_preserve_blank_lines_blocks_and_inline_commands() {
        let source = "PGM\n\nDCL VAR(&N) TYPE(*INT) LEN(4) VALUE(1)\nIF COND(&N *GT 0) THEN(CHGVAR VAR(&N) VALUE(9))\nDOWHILE COND(&N *GT 0)\nCHGVAR VAR(&N) VALUE(&N - 1)\nENDDO\nENDPGM";
        let (program, lines) = parse_located(source).unwrap();
        assert_eq!(program, parse_file(source).unwrap());
        assert_eq!(program.commands.len(), lines.len());
        assert_eq!(lines, [1, 3, 4, 4, 5, 6, 8]);
    }

    #[test]
    fn cl_inline_recursively_validates_hidden_commands_conditions_scope_and_depth() {
        for command in [
            "IF COND('x' *EQ 'x') THEN(IF COND(1 *BOGUS 2) THEN(RETURN))",
            "IF COND('x' *EQ 'x') THEN(IF COND(1 *EQ 1) THEN(RETURN 0))",
            "IF COND('x' *EQ 'x') THEN(IF COND(1 *EQ 1) THEN(LEAVE))",
            "MONMSG MSGID(CPF0006) EXEC(IF COND(1 *EQ 1) THEN(ITERATE))",
            "IF COND('x' *EQ 'x') THEN(IF COND(1 *EQ 1) THEN(CHGVAR VAR('bad') VALUE(0)))",
            "IF COND('x' *EQ 'x') THEN(IF COND(1 *EQ 1) THEN(DO))",
            "MONMSG MSGID(CPF0006) EXEC(DOWHILE COND(1 *EQ 1))",
        ] {
            let error = parse_file(&format!("PGM\n{command}\nENDPGM\n")).unwrap_err();
            assert_eq!(error.cpf(), "CPF0006");
            assert_eq!(error.line(), Some(2));
        }
        for (depth, accepted) in [(32, true), (33, false)] {
            let mut command = "SNDPGMMSG MSG('DONE')".to_string();
            for _ in 0..depth {
                command = format!("IF COND('x' *EQ 'x') THEN({command})");
            }
            let result = parse_file(&format!("PGM\n{command}\nENDPGM\n"));
            assert_eq!(result.is_ok(), accepted, "depth={depth}: {result:?}");
        }
    }
    #[test]
    fn cl_loop_rejects_operands_and_outside_scope_with_source_location() {
        for command in [
            "LEAVE",
            "ITERATE",
            "IF COND(1 *EQ 1) THEN(LEAVE)",
            "MONMSG MSGID(CPF0006) EXEC(ITERATE)",
        ] {
            let error = parse_file(&format!("PGM\n{command}\nENDPGM\n")).unwrap_err();
            assert_eq!(error.cpf(), "CPF0006");
            assert_eq!(error.line(), Some(2));
        }
        for command in [
            "LEAVE 0",
            "ITERATE CMDLBL(LOOP)",
            "IF COND(1 *EQ 1) THEN(LEAVE EXTRA(1))",
            "MONMSG MSGID(CPF0006) EXEC(ITERATE 0)",
        ] {
            let error = parse_file(&format!(
                "PGM\nDOWHILE COND(1 *EQ 1)\n{command}\nENDDO\nENDPGM\n"
            ))
            .unwrap_err();
            assert_eq!(error.cpf(), "CPF0006");
            assert_eq!(error.line(), Some(3));
        }
        let error = parse_file("PGM\nDOWHILE COND(1 *EQ 0)\nENDDO\nLEAVE\nENDPGM\n").unwrap_err();
        assert_eq!(error.line(), Some(4));
    }
    #[test]
    fn cl_return_rejects_operands_and_rtnval_with_source_location() {
        for command in [
            "RETURN 1",
            "RETURN RTNVAL(0)",
            "RETURN VALUE(&A)",
            "IF COND(1 *EQ 1) THEN(RETURN 0)",
            "MONMSG MSGID(CPF0006) EXEC(RETURN RTNVAL(1))",
        ] {
            let error = parse_file(&format!("PGM\n{command}\nENDPGM\n")).unwrap_err();
            assert_eq!(error.cpf(), "CPF0006");
            assert_eq!(error.line(), Some(2));
        }
    }
    #[test]
    fn declaration_and_assignment_targets_reject_invalid_forms_with_location() {
        for command in ["DCL", "CHGVAR"] {
            for target in ["", "VAR(A)", "VAR('A')", "VAR(&A &B)", "VAR()", "VAR(&)"] {
                let error =
                    parse_file(&format!("PGM\n{command} {target} VALUE(1)\nENDPGM\n")).unwrap_err();
                assert_eq!(
                    (error.cpf(), error.line(), error.column()),
                    ("CPF0006", Some(2), Some(1))
                );
                assert!(
                    error
                        .to_string()
                        .contains(&format!("{command} requires VAR")),
                    "{error}"
                );
            }
        }
        for (source, line) in [
            ("PGM\nIF COND(1 *EQ 1) THEN(CHGVAR VALUE(1))\nENDPGM\n", 2),
            (
                "PGM\nMONMSG MSGID(CPF0006) EXEC(CHGVAR VAR('A') VALUE(1))\nENDPGM\n",
                2,
            ),
            (
                "PGM\nDOWHILE COND(1 *EQ 1)\nDCL TYPE(*CHAR)\nENDDO\nENDPGM\n",
                3,
            ),
            (
                "PGM\nDOUNTIL COND(1 *EQ 1)\nCHGVAR VAR() VALUE(1)\nENDDO\nENDPGM\n",
                3,
            ),
        ] {
            let error = parse_file(source).unwrap_err();
            assert_eq!((error.cpf(), error.line()), ("CPF0006", Some(line)));
        }
    }

    #[test]
    fn valid_variable_targets_preserve_existing_value_forms() {
        for source in [
            "DCL VAR(&A) TYPE(*CHAR)",
            "DCL TYPE(*DEC) VAR(&A)",
            "DCL VAR(&A) TYPE(*CHAR) VALUE('')",
            "CHGVAR VAR(&A) VALUE(1)",
            "CHGVAR VAR(&A) VAL(&B)",
            "CHGVAR VAR(&A)",
        ] {
            let command = parse_command_line(source).unwrap();
            assert_eq!(
                named_param(&command, "VAR"),
                Some(&Value::Variable("A".into()))
            );
        }
    }

    #[test]
    fn unsupported_and_dynamic_conditions_report_the_actual_source_location() {
        for command in ["IF", "DOWHILE", "DOUNTIL"] {
            for operator in ["*BOGUS", "*AND", "!=", "==", "&EQ", "'bogus'"] {
                let tail = if command == "IF" { " THEN(DO)" } else { "" };
                let source = format!(
                    "PGM\nDCL VAR(&EQ) TYPE(*CHAR) VALUE('*NE')\n{command} COND(1 {operator} 1){tail}\nENDDO\nENDPGM\n"
                );
                let error = parse_file(&source).unwrap_err();
                assert_eq!(
                    (error.cpf(), error.line(), error.column()),
                    ("CPF0006", Some(3), Some(1))
                );
                assert!(error.to_string().contains(command), "{error}");
                assert!(error.to_string().contains("operator"), "{error}");
            }
        }
        let error = parse_file("PGM\nDOWHILE COND(1 *EQ 1)\nIF COND(1 *UNKNOWN 1) THEN(SNDPGMMSG MSG('bad'))\nENDDO\nENDPGM\n").unwrap_err();
        assert_eq!(error.line(), Some(3));
        for command in ["IF", "DOWHILE", "DOUNTIL"] {
            let error = parse_file(&format!("PGM\n{command}\nENDPGM\n")).unwrap_err();
            assert!(
                error
                    .to_string()
                    .contains(&format!("{command} requires COND")),
                "{error}"
            );
        }
    }

    #[test]
    fn existing_relational_aliases_and_variable_operands_are_preserved() {
        for operator in [
            "*EQ", "EQ", "=", "*NE", "NE", "<>", "*GT", "GT", ">", "*LT", "LT", "<", "*GE", "GE",
            ">=", "*LE", "LE", "<=", "'eq'",
        ] {
            let command = parse_command_line(&format!(
                "IF COND(&A {operator} &B) THEN(SNDPGMMSG MSG('ok'))"
            ))
            .unwrap();
            let condition = parse_condition(&command).unwrap();
            let Condition::Relational {
                left,
                right,
                operator,
            } = condition
            else {
                panic!("expected comparison")
            };
            assert_eq!(left, Value::Variable("A".into()));
            assert_eq!(right, Value::Variable("B".into()));
            assert!(RelationalOperator::parse(&operator).is_some());
        }
    }

    #[test]
    fn comments_and_nested_commands_preserve_literal_case() {
        let program = parse_file(
            "PGM PARM(&A)\nIF COND(&A *EQ 'x') THEN(SNDPGMMSG MSG('O''Brien /* keep */'))\nENDPGM",
        )
        .unwrap();
        let nested = program
            .commands
            .iter()
            .find(|command| command.name == "SNDPGMMSG")
            .unwrap();
        assert_eq!(
            named_param(nested, "MSG"),
            Some(&Value::StringLiteral("O'Brien /* keep */".into()))
        );
        let error = parse_file("PGM\n/* multiple\nlines */\nCALL PGM(X))").unwrap_err();
        assert_eq!(error.line(), Some(4));
        assert!(parse_file("CALL PGM(X) PGM(Y)").is_err());
        assert!(parse_file("PGM\n/* unfinished").is_err());
    }

    #[test]
    fn parse_file_ignores_block_comments() {
        let program = parse_file("/* comentario inicial */\nPGM\n/* comentario medio */\nENDPGM\n")
            .expect("parse_file falló");

        assert_eq!(program.commands.len(), 2);
        assert_eq!(program.commands[0].name, "PGM");
        assert_eq!(program.commands[1].name, "ENDPGM");
    }

    #[test]
    fn parse_control_language_blocks() {
        let program = parse_file(
            "PGM PARM(&LIB)\nDCL VAR(&LIB) TYPE(*CHAR) VALUE('QGPL')\nIF COND(&LIB *EQ 'QGPL') THEN(DO)\nSNDPGMMSG MSG('ok')\nELSE\nSNDPGMMSG MSG('bad')\nENDDO\nDOWHILE COND(&LIB *EQ 'QGPL')\nSNDPGMMSG MSG('loop')\nENDDO\nMONMSG MSGID(CPF0000) EXEC(SNDPGMMSG MSG('ignored'))\nENDPGM\n",
        )
        .expect("parse_file falló");

        assert_eq!(program.parameters, vec!["LIB".to_string()]);
        assert!(
            program
                .statements
                .iter()
                .any(|statement| matches!(statement, Statement::If { .. }))
        );
        assert!(
            program
                .statements
                .iter()
                .any(|statement| matches!(statement, Statement::MonMsg { .. }))
        );
        assert!(
            program
                .statements
                .iter()
                .any(|statement| matches!(statement, Statement::While { .. }))
        );
    }

    #[test]
    fn parse_errors_include_cpf_and_location() {
        let error = parse_file("PGM\nIF COND(&A *EQ) THEN(DO)\nENDPGM\n").unwrap_err();

        assert_eq!(error.cpf(), "CPF0006");
        assert_eq!(error.line(), Some(2));
        assert_eq!(error.column(), Some(1));
        assert!(error.to_string().contains("line=2 column=1"));
    }
}
