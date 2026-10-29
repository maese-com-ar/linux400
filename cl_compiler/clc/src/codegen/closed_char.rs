//! Preflight and constant propagation for the closed, straight-line LLVM profile.
//! Only known text initializers/assignments/copies; no inputs or control flow
//! or observable variable addresses. This does not allocate runtime variables.
use crate::{
    ast::{Command, Parameter, Program, Value},
    declarations::{self, Spec},
};
use std::collections::BTreeMap;

type Values<'a> = BTreeMap<String, &'a str>;
type Capacities = BTreeMap<String, usize>;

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

fn assignment<'a>(
    command: &'a Command,
    values: &Values<'a>,
    capacities: &Capacities,
) -> Result<(String, &'a str), String> {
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
    let capacity = capacities.get(&name).ok_or_else(|| unsupported(command))?;
    if value.len() >= *capacity {
        return Err(unsupported(command));
    }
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

pub(super) fn messages(program: &Program) -> Result<Vec<&str>, String> {
    declarations::validate(&program.commands, &program.parameters).map_err(|(_, error)| {
        format!("LLVM lowering is not implemented for invalid CL declarations: {error}")
    })?;
    let declarations = program
        .commands
        .iter()
        .filter(|command| command.name == "DCL")
        .map(declaration)
        .collect::<Result<Vec<_>, _>>()?;
    // C allocates all local text buffers empty on entry; DCL initializes at its
    // lexical position. Forward references therefore observe empty text.
    let mut values: Values<'_> = declarations
        .iter()
        .map(|declaration| (declaration.name.clone(), ""))
        .collect();
    let capacities = declarations
        .iter()
        .map(|declaration| (declaration.name.clone(), declaration.capacity))
        .collect();
    let mut result = Vec::new();
    for command in &program.commands {
        match command.name.as_str() {
            "PGM" | "ENDPGM" if command.parameters.is_empty() => {}
            "DCL" => {
                let declaration = declaration(command)?;
                if let Some(value) = declaration.initializer {
                    let value = text(value, &values)
                        .filter(|text| text.len() < declaration.capacity)
                        .ok_or_else(|| unsupported(command))?;
                    values.insert(declaration.name, value);
                }
            }
            "CHGVAR" => {
                let (name, value) = assignment(command, &values, &capacities)?;
                values.insert(name, value);
            }
            "SNDPGMMSG" => result.push(message(command, &values)?),
            _ => return Err(unsupported(command)),
        }
    }
    Ok(result)
}
