//! Preflight and constant propagation for the closed LLVM profile.
//! Known text values, bounded monitors/RETURN and single inline integer IF;
//! no inputs, dynamic predicates or observable runtime variable addresses.
use crate::{
    ast::{Command, Condition, Parameter, Program, RelationalOperator, Statement, Value},
    declarations::{self, Spec},
};
use std::collections::BTreeMap;

type Values<'a> = BTreeMap<String, &'a str>;
type Capacities = BTreeMap<String, usize>;
type InlineChildren<'a> = Vec<(&'a Command, &'a Command)>;

struct Declaration<'a> {
    name: String,
    initializer: Option<&'a Value>,
    capacity: usize,
}

fn unsupported(command: &Command) -> String {
    format!(
        "LLVM lowering is not implemented for this {} form; use the C backend",
        command.name
    )
}

fn declaration(command: &Command) -> Result<Declaration<'_>, String> {
    let mut name = None;
    let mut character = false;
    let mut initializer = None;
    let mut length_seen = false;
    for parameter in &command.parameters {
        match parameter {
            Parameter::Named(key, Value::Variable(value))
                if key == "VAR" && name.is_none() && !value.is_empty() =>
            {
                name = Some(declarations::storage_name(value));
            }
            Parameter::Named(key, Value::Keyword(kind))
                if key == "TYPE" && !character && kind == "*CHAR" =>
            {
                character = true;
            }
            Parameter::Named(key, value @ (Value::StringLiteral(_) | Value::Variable(_)))
                if key == "VALUE" && initializer.is_none() =>
            {
                initializer = Some(value);
            }
            Parameter::Named(key, _) if key == "LEN" && !length_seen => {
                length_seen = true;
            }
            _ => return Err(unsupported(command)),
        }
    }
    match name {
        Some(name) if character => {
            let specification =
                declarations::specification(command, false).map_err(|_| unsupported(command))?;
            if !matches!(specification, Spec::Legacy | Spec::Character(_)) {
                return Err(unsupported(command));
            }
            Ok(Declaration {
                name,
                initializer,
                capacity: specification.capacity(),
            })
        }
        _ => Err(unsupported(command)),
    }
}

fn assignment<'a>(command: &'a Command, values: &Values<'a>) -> Result<(String, &'a str), String> {
    let mut name = None;
    let mut literal = None;
    for parameter in &command.parameters {
        match parameter {
            Parameter::Named(key, Value::Variable(value))
                if key == "VAR" && name.is_none() && !value.is_empty() =>
            {
                let target = declarations::storage_name(value);
                if !values.contains_key(&target) {
                    return Err(unsupported(command));
                }
                name = Some(target);
            }
            Parameter::Named(key, value)
                if (key == "VALUE" || key == "VAL") && literal.is_none() =>
            {
                literal = Some(text(value, values).ok_or_else(|| unsupported(command))?);
            }
            _ => return Err(unsupported(command)),
        }
    }
    let name = name.ok_or_else(|| unsupported(command))?;
    let value = literal.unwrap_or("");
    Ok((name, value))
}

fn text<'a>(value: &'a Value, values: &Values<'a>) -> Option<&'a str> {
    match value {
        Value::StringLiteral(text) if !text.contains('\0') => Some(text),
        Value::Variable(name) => values.get(&declarations::storage_name(name)).copied(),
        _ => None,
    }
}

fn message<'a>(command: &'a Command, values: &Values<'a>) -> Result<&'a str, String> {
    if let [Parameter::Positional(value)] = command.parameters.as_slice() {
        return text(value, values).ok_or_else(|| unsupported(command));
    }
    let mut message = None;
    let mut info_seen = false;
    for parameter in &command.parameters {
        match parameter {
            Parameter::Named(name, value) if name == "MSG" && message.is_none() => {
                message = Some(text(value, values).ok_or_else(|| unsupported(command))?);
            }
            Parameter::Named(name, Value::Keyword(kind) | Value::StringLiteral(kind))
                if name == "MSGTYPE" && !info_seen && kind.eq_ignore_ascii_case("*INFO") =>
            {
                info_seen = true;
            }
            _ => return Err(unsupported(command)),
        }
    }
    message.ok_or_else(|| unsupported(command))
}

#[derive(Debug, PartialEq)]
pub(super) enum Action<'a> {
    Message(&'a str),
    Cpf0006,
    ClearStatus,
    Return,
}

fn inconsistent() -> String {
    "LLVM lowering is not implemented for inconsistent command/statement views; use the C backend"
        .into()
}

fn monitor(command: &Command) -> Result<(String, Option<Command>), String> {
    if command.name != "MONMSG" {
        return Err(inconsistent());
    }
    let mut id = None;
    let mut exec = None;
    let mut exec_seen = false;
    for parameter in &command.parameters {
        match parameter {
            Parameter::Named(key, Value::Identifier(value) | Value::StringLiteral(value))
                if key == "MSGID" && id.is_none() =>
            {
                let value = value.trim().to_ascii_uppercase();
                if !l400::status::is_cpf_identifier(&value) {
                    return Err(unsupported(command));
                }
                id = Some(value);
            }
            Parameter::Named(key, value) if key == "EXEC" && !exec_seen => {
                exec_seen = true;
                exec =
                    crate::parser::command_from_value(value).map_err(|_| unsupported(command))?;
                if !matches!(
                    exec.as_ref().map(|c| c.name.as_str()),
                    Some("CHGVAR" | "SNDPGMMSG" | "RETURN" | "IF")
                ) {
                    return Err(unsupported(command));
                }
            }
            _ => return Err(unsupported(command)),
        }
    }
    Ok((id.ok_or_else(|| unsupported(command))?, exec))
}

fn integer(value: &Value) -> Result<i64, String> {
    let error = || {
        "LLVM lowering is not implemented for this IF integer predicate; use the C backend"
            .to_string()
    };
    let Value::Identifier(raw) = value else {
        return Err(error());
    };
    let digits = raw.strip_prefix(['+', '-']).unwrap_or(raw);
    // Bounded exact decimal subset; no floats, exponents, quoted/variable inputs
    // or runtime conversion failures. The existing C numeric contract is wider.
    if digits.is_empty() || digits.len() > 15 || !digits.bytes().all(|c| c.is_ascii_digit()) {
        return Err(error());
    }
    raw.parse().map_err(|_| error())
}

fn predicate(condition: &Condition) -> Result<bool, String> {
    // Every AST node costs at least one source token; a relational leaf costs
    // three. Preserve the parser's256-token upper bound even for raw AST callers,
    // without treating a64-leaf left-associated chain as32 grouped levels.
    predicate_with_budget(condition, &mut 256)
}

fn predicate_with_budget(condition: &Condition, remaining: &mut usize) -> Result<bool, String> {
    let cost = if matches!(condition, Condition::Relational { .. }) {
        3
    } else {
        1
    };
    *remaining = remaining.checked_sub(cost).ok_or_else(|| {
        "LLVM lowering is not implemented beyond256 IF predicate tokens; use the C backend"
            .to_string()
    })?;
    match condition {
        Condition::Not(inner) => return Ok(!predicate_with_budget(inner, remaining)?),
        Condition::And(left, right) | Condition::Or(left, right) => {
            // Validate both sides before folding. Boolean short-circuit here
            // would hide an unsupported operand in an unevaluated source branch.
            let left = predicate_with_budget(left, remaining)?;
            let right = predicate_with_budget(right, remaining)?;
            return Ok(if matches!(condition, Condition::And(..)) {
                left && right
            } else {
                left || right
            });
        }
        _ => {}
    }
    let Condition::Relational {
        left,
        operator,
        right,
    } = condition
    else {
        return Err(
            "LLVM lowering is not implemented for this IF predicate; use the C backend".into(),
        );
    };
    let left = integer(left)?;
    let right = integer(right)?;
    match RelationalOperator::parse(operator) {
        Some(RelationalOperator::Eq) => Ok(left == right),
        Some(RelationalOperator::Ne) => Ok(left != right),
        Some(RelationalOperator::Gt) => Ok(left > right),
        Some(RelationalOperator::Lt) => Ok(left < right),
        Some(RelationalOperator::Ge) => Ok(left >= right),
        Some(RelationalOperator::Le) => Ok(left <= right),
        None => {
            Err("LLVM lowering is not implemented for this IF operator; use the C backend".into())
        }
    }
}

fn if_parts(command: &Command) -> Result<(Condition, &Value), String> {
    if command.name != "IF" {
        return Err(inconsistent());
    }
    let mut condition = None;
    let mut target = None;
    for parameter in &command.parameters {
        match parameter {
            Parameter::Named(name, value) if name == "COND" && condition.is_none() => {
                condition =
                    Some(crate::conditions::parse(value).map_err(|_| unsupported(command))?);
            }
            Parameter::Named(name, value) if name == "THEN" && target.is_none() => {
                target = Some(value)
            }
            _ => return Err(unsupported(command)),
        }
    }
    let condition = condition.ok_or_else(|| unsupported(command))?;
    predicate(&condition)?;
    Ok((condition, target.ok_or_else(|| unsupported(command))?))
}

fn block_condition(command: &Command) -> Result<Option<Condition>, String> {
    let (condition, target) = if_parts(command)?;
    Ok(matches!(target, Value::Identifier(value) if value == "DO").then_some(condition))
}

fn inline_if(command: &Command) -> Result<(Condition, Command), String> {
    let (condition, target) = if_parts(command)?;
    let child = crate::parser::command_from_value(target)
        .map_err(|_| unsupported(command))?
        .ok_or_else(|| unsupported(command))?;
    if !matches!(
        child.name.as_str(),
        "SNDPGMMSG" | "CHGVAR" | "RETURN" | "IF"
    ) {
        return Err(unsupported(command));
    }
    Ok((condition, child))
}

fn consume_inline<'a>(
    command: &'a Command,
    commands: &'a [Command],
    index: &mut usize,
    children: &mut InlineChildren<'a>,
    depth: usize,
) -> Result<(), String> {
    // Same embedding boundary as the shared parser, including the final
    // simple command. Validate even a false or unreachable nested predicate.
    if depth > 32 || commands.get(*index) != Some(command) {
        return Err(inconsistent());
    }
    *index += 1;
    if command.name == "IF" {
        let (_, expected) = inline_if(command)?;
        let child = commands.get(*index).ok_or_else(inconsistent)?;
        if child != &expected {
            return Err(inconsistent());
        }
        children.push((command, child));
        consume_inline(child, commands, index, children, depth + 1)?;
    }
    Ok(())
}

fn validate_statements<'a>(
    commands: &'a [Command],
    statements: &'a [Statement],
    index: &mut usize,
    children: &mut InlineChildren<'a>,
    depth: usize,
) -> Result<(), String> {
    if depth > 32 {
        return Err("LLVM lowering is not implemented beyond32 structured IF block levels; use the C backend".into());
    }
    for statement in statements {
        match statement {
            Statement::Command(command) => {
                if command.name == "IF" || commands.get(*index) != Some(command) {
                    return Err(inconsistent());
                }
                *index += 1;
            }
            Statement::If {
                condition,
                then_branch,
                else_branch,
            } => {
                let first = commands.get(*index).ok_or_else(inconsistent)?;
                let block = if first.name == "IF" {
                    block_condition(first)?
                } else {
                    None
                };
                if let Some(parsed) = block {
                    if &parsed != condition {
                        return Err(inconsistent());
                    }
                    *index += 1;
                    // The parser omits ELSE/ENDDO from Commands. Structured
                    // statements own branch boundaries, as in the C backend;
                    // this view proves complete ordered inventory, not a second
                    // independent encoding of those boundaries.
                    validate_statements(commands, then_branch, index, children, depth + 1)?;
                    validate_statements(commands, else_branch, index, children, depth + 1)?;
                } else {
                    let [Statement::Command(child)] = then_branch.as_slice() else {
                        return Err(inconsistent());
                    };
                    if !else_branch.is_empty() {
                        return Err(inconsistent());
                    }
                    consume_inline(child, commands, index, children, 1)?;
                    let raw = commands.get(*index).ok_or_else(inconsistent)?;
                    let (parsed_condition, parsed_child) = inline_if(raw)?;
                    if &parsed_condition != condition || &parsed_child != child {
                        return Err(inconsistent());
                    }
                    *index += 1;
                }
            }
            Statement::MonMsg { msgid, exec } => {
                if let Some(child) = exec {
                    consume_inline(child, commands, index, children, 1)?;
                }
                let raw = commands.get(*index).ok_or_else(inconsistent)?;
                let (id, child) = monitor(raw)?;
                if id != msgid.trim().to_ascii_uppercase() || child.as_ref() != exec.as_ref() {
                    return Err(inconsistent());
                }
                *index += 1;
            }
            _ => {
                return Err(
                    "LLVM lowering is not implemented for CL statements; use the C backend".into(),
                );
            }
        }
    }
    Ok(())
}

fn validate_views(program: &Program) -> Result<InlineChildren<'_>, String> {
    let mut index = 0;
    let mut children = Vec::new();
    validate_statements(
        &program.commands,
        &program.statements,
        &mut index,
        &mut children,
        0,
    )?;
    if index != program.commands.len() {
        return Err(inconsistent());
    }
    Ok(children)
}

#[derive(Clone, Copy)]
enum Flow {
    Continue,
    Failure,
    Return,
}

struct Model<'a> {
    values: Values<'a>,
    capacities: Capacities,
    actions: Vec<Action<'a>>,
    inline_children: InlineChildren<'a>,
}

impl<'a> Model<'a> {
    fn store(&mut self, command: &Command, name: String, value: &'a str) -> Result<Flow, String> {
        let capacity = self
            .capacities
            .get(&name)
            .ok_or_else(|| unsupported(command))?;
        if value.len() >= *capacity {
            // Preserve the old value. Only this known capacity failure is
            // lowered; invalid/unsupported source forms remain preflight errors.
            self.actions.push(Action::Cpf0006);
            Ok(Flow::Failure)
        } else {
            self.values.insert(name, value);
            Ok(Flow::Continue)
        }
    }

    fn command(&mut self, command: &'a Command) -> Result<Flow, String> {
        match command.name.as_str() {
            "PGM" | "ENDPGM" if command.parameters.is_empty() => Ok(Flow::Continue),
            "RETURN" if command.parameters.is_empty() => {
                self.actions.push(Action::Return);
                Ok(Flow::Return)
            }
            "IF" => {
                let (condition, _) = inline_if(command)?;
                if !predicate(&condition)? {
                    return Ok(Flow::Continue);
                }
                let child = self
                    .inline_children
                    .iter()
                    .find(|(owner, _)| std::ptr::eq(*owner, command))
                    .map(|(_, child)| *child)
                    .ok_or_else(inconsistent)?;
                self.command(child)
            }
            "DCL" => {
                let declaration = declaration(command)?;
                if let Some(value) = declaration.initializer {
                    let value = text(value, &self.values).ok_or_else(|| unsupported(command))?;
                    self.store(command, declaration.name, value)
                } else {
                    Ok(Flow::Continue)
                }
            }
            "CHGVAR" => {
                let (name, value) = assignment(command, &self.values)?;
                self.store(command, name, value)
            }
            "SNDPGMMSG" => {
                self.actions
                    .push(Action::Message(message(command, &self.values)?));
                Ok(Flow::Continue)
            }
            _ => Err(unsupported(command)),
        }
    }

    fn statement(
        &mut self,
        statement: &'a Statement,
        program: &[&'a Statement],
    ) -> Result<Flow, String> {
        match statement {
            Statement::Command(command) => self.command(command),
            Statement::If {
                condition,
                then_branch,
                else_branch,
            } => {
                let branch = if predicate(condition)? {
                    then_branch
                } else {
                    else_branch
                };
                let executable: Vec<_> = branch.iter().collect();
                self.sequence(&executable, program)
            }
            // A leading/orphan monitor is reached with known clean status;
            // adjacent monitors are consumed by sequence, program ones by plan.
            Statement::MonMsg { .. } => Ok(Flow::Continue),
            _ => Err(inconsistent()),
        }
    }

    fn sequence(
        &mut self,
        statements: &[&'a Statement],
        program: &[&'a Statement],
    ) -> Result<Flow, String> {
        let mut index = 0;
        while index < statements.len() {
            let compound = matches!(statements[index], Statement::If { .. });
            let compound_monitored = compound
                && statements
                    .get(index + 1)
                    .is_some_and(|s| matches!(s, Statement::MonMsg { .. }));
            // Match C generate_statements: a monitored compound intercepts
            // failure before a program monitor and skips remaining inner effects.
            let flow = self.statement(
                statements[index],
                if compound_monitored { &[] } else { program },
            )?;
            index += 1;
            let first = index;
            while index < statements.len() && matches!(statements[index], Statement::MonMsg { .. })
            {
                index += 1;
            }
            let flow = match flow {
                // An unmonitored compound inherits its caller's failure exit.
                // Its inner sequence already tried the program handler; retrying
                // here would clear/re-execute a failed handler at the same scope.
                Flow::Failure if compound && !compound_monitored => return Ok(Flow::Failure),
                Flow::Failure => self.handle(&statements[first..index], program)?,
                other => other,
            };
            if !matches!(flow, Flow::Continue) {
                return Ok(flow);
            }
        }
        Ok(Flow::Continue)
    }

    fn handle(
        &mut self,
        local: &[&'a Statement],
        program: &[&'a Statement],
    ) -> Result<Flow, String> {
        // All inputs and operations are closed/known. CPF0006 is the sole
        // possible status here; exact/generic selection can be folded. Do not
        // generalize this to dynamic status, inputs or authenticated commands.
        for statement in local.iter().chain(program.iter()) {
            let Statement::MonMsg { msgid, exec } = statement else {
                return Err(inconsistent());
            };
            if !["CPF0006", "CPF0000"]
                .iter()
                .any(|id| msgid.trim().eq_ignore_ascii_case(id))
            {
                continue;
            }
            self.actions.push(Action::ClearStatus);
            return match exec {
                Some(command) => self.command(command),
                None => Ok(Flow::Continue),
            };
        }
        Ok(Flow::Failure)
    }
}

pub(super) fn plan(program: &Program) -> Result<Vec<Action<'_>>, String> {
    if !program.parameters.is_empty() {
        return Err("LLVM lowering is not implemented for CL parameters; use the C backend".into());
    }
    let inline_children = validate_views(program)?;
    declarations::validate(&program.commands, &program.parameters).map_err(|(_, error)| {
        format!("LLVM lowering is not implemented for invalid CL declarations: {error}")
    })?;
    let declarations = program
        .commands
        .iter()
        .filter(|c| c.name == "DCL")
        .map(declaration)
        .collect::<Result<Vec<_>, _>>()?;
    let values: Values<'_> = declarations.iter().map(|d| (d.name.clone(), "")).collect();
    let capacities = declarations
        .iter()
        .map(|d| (d.name.clone(), d.capacity))
        .collect();
    // Validate every flattened command before evaluating any known path.
    for command in &program.commands {
        match command.name.as_str() {
            "PGM" | "ENDPGM" | "RETURN" if command.parameters.is_empty() => {}
            "MONMSG" => {
                monitor(command)?;
            }
            "IF" => {
                if block_condition(command)?.is_none() {
                    inline_if(command)?;
                }
            }
            "DCL" => {
                if let Some(value) = declaration(command)?.initializer {
                    text(value, &values).ok_or_else(|| unsupported(command))?;
                }
            }
            "CHGVAR" => {
                assignment(command, &values)?;
            }
            "SNDPGMMSG" => {
                message(command, &values)?;
            }
            _ => return Err(unsupported(command)),
        }
    }
    // Match the C initial PGM/DCL monitor section; later monitors are adjacent
    // command handlers. Values start empty and DCL executes lexically.
    let mut initial = true;
    let mut program_monitors = Vec::new();
    let mut executable = Vec::new();
    for statement in &program.statements {
        match statement {
            Statement::MonMsg { .. } if initial => program_monitors.push(statement),
            Statement::Command(command)
                if initial && matches!(command.name.as_str(), "PGM" | "DCL") =>
            {
                executable.push(statement)
            }
            _ => {
                initial = false;
                executable.push(statement);
            }
        }
    }
    let mut model = Model {
        values,
        capacities,
        actions: Vec::new(),
        inline_children,
    };
    model.sequence(&executable, &program_monitors)?;
    Ok(model.actions)
}

#[cfg(test)]
pub(super) fn messages(program: &Program) -> Result<Vec<&str>, String> {
    Ok(plan(program)?
        .into_iter()
        .filter_map(|action| match action {
            Action::Message(text) => Some(text),
            _ => None,
        })
        .collect())
}
