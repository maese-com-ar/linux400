//! Scalar declaration contract. Metadata is private to the generated CL program.
use crate::ast::{Command, Parameter, Program, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spec {
    Legacy,
    Character(usize),
    Decimal(usize, usize),
    Integer(usize),
}

impl Spec {
    pub fn capacity(self) -> usize {
        match self {
            Self::Character(n) => n + 1,
            _ => 1024,
        }
    }
    pub fn tags(self) -> (usize, usize, usize) {
        match self {
            Self::Legacy => (0, 0, 0),
            Self::Character(n) => (1, n, 0),
            Self::Decimal(p, s) => (2, p, s),
            Self::Integer(n) => (3, n, 0),
        }
    }
}

pub fn named<'a>(command: &'a Command, key: &str) -> Option<&'a Value> {
    command.parameters.iter().find_map(|p| match p {
        Parameter::Named(k, v) if k == key => Some(v),
        _ => None,
    })
}

pub fn storage_name(input: &str) -> String {
    let result: String = input
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    if result.is_empty() {
        "VAR".into()
    } else {
        result
    }
}

fn integer(value: &Value) -> Option<usize> {
    let text = match value {
        Value::Identifier(v) | Value::StringLiteral(v) => v,
        _ => return None,
    };
    (!text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

pub fn normalize(command: &mut Command) -> Result<(), String> {
    if !matches!(command.name.as_str(), "DCL" | "CHGVAR") {
        return Ok(());
    }
    let allowed: &[&str] = if command.name == "DCL" {
        &["VAR", "TYPE", "LEN", "VALUE"]
    } else {
        &["VAR", "VALUE", "VAL"]
    };
    let mut seen = BTreeSet::new();
    for parameter in &command.parameters {
        let Parameter::Named(key, _) = parameter else {
            return Err(format!("{} requires named scalar parameters", command.name));
        };
        if !allowed.contains(&key.as_str()) || !seen.insert(key.clone()) {
            return Err(format!(
                "{} has unsupported or duplicate keyword {key}",
                command.name
            ));
        }
    }
    if command.name == "CHGVAR" && seen.contains("VALUE") && seen.contains("VAL") {
        return Err("CHGVAR VALUE and VAL are mutually exclusive".into());
    }
    for key in ["VALUE", "VAL"] {
        if matches!(named(command, key), Some(Value::List(_))) {
            return Err(format!(
                "{} {key} requires a simple scalar value; expressions are not implemented",
                command.name
            ));
        }
    }
    if command.name == "DCL" {
        for parameter in &mut command.parameters {
            if let Parameter::Named(key, value) = parameter
                && key == "TYPE"
            {
                let kind = match value {
                    Value::Keyword(v) | Value::StringLiteral(v) => v.to_ascii_uppercase(),
                    _ => return Err("DCL TYPE requires a literal *CHAR, *DEC, or *INT".into()),
                };
                if !["*CHAR", "*DEC", "*INT"].contains(&kind.as_str()) {
                    return Err(format!("DCL TYPE({kind}) is not implemented"));
                }
                *value = Value::Keyword(kind);
            }
        }
    }
    Ok(())
}

pub fn specification(command: &Command, fifo_length: bool) -> Result<Spec, String> {
    let Some(length) = named(command, "LEN") else {
        return Ok(Spec::Legacy);
    };
    let Some(Value::Keyword(kind)) = named(command, "TYPE") else {
        return Err("DCL LEN requires an explicit supported TYPE".into());
    };
    match kind.as_str() {
        "*CHAR" => integer(length)
            .filter(|n| (1..=2000).contains(n))
            .map(Spec::Character)
            .ok_or_else(|| "DCL *CHAR requires literal LEN(1..2000) in bytes".into()),
        "*INT" => integer(length)
            .filter(|n| [2, 4, 8].contains(n))
            .map(Spec::Integer)
            .ok_or_else(|| "DCL *INT requires literal LEN(2|4|8) byte domain".into()),
        "*DEC" => {
            if fifo_length && integer(length).is_some_and(|n| (4..=18).contains(&n)) {
                return Ok(Spec::Legacy);
            }
            let Value::List(values) = length else {
                return Err("DCL *DEC requires explicit LEN(precision scale); scalar LEN is reserved for existing FIFO LENVAR".into());
            };
            if values.len() != 2 {
                return Err("DCL *DEC requires two literal LEN integers".into());
            }
            let (Some(p), Some(s)) = (integer(&values[0]), integer(&values[1])) else {
                return Err("DCL *DEC LEN requires literal ASCII integers".into());
            };
            if !(1..=63).contains(&p) || s > p {
                return Err("DCL *DEC precision must be 1..63 and scale 0..precision".into());
            }
            Ok(Spec::Decimal(p, s))
        }
        _ => Err("DCL TYPE is not implemented".into()),
    }
}

fn fifo_lengths(commands: &[Command]) -> BTreeSet<String> {
    commands
        .iter()
        .filter(|c| c.name == "RCVDTAQ" && named(c, "HEXVAR").is_some())
        .filter_map(|c| match named(c, "LENVAR") {
            Some(Value::Variable(v)) => Some(v.clone()),
            _ => None,
        })
        .collect()
}

pub fn specs(ast: &Program) -> BTreeMap<String, Spec> {
    let fifo = fifo_lengths(&ast.commands);
    ast.commands
        .iter()
        .filter(|c| c.name == "DCL")
        .filter_map(|c| {
            let Some(Value::Variable(v)) = named(c, "VAR") else {
                return None;
            };
            // Production input is validated by parse_file; unit fragments may omit context.
            Some((
                storage_name(v),
                specification(c, fifo.contains(v)).unwrap_or(Spec::Legacy),
            ))
        })
        .collect()
}

/// Index identifies a flattened source command; parse_file attaches its line.
pub fn validate(commands: &[Command], formals: &[String]) -> Result<(), (usize, String)> {
    let fifo = fifo_lengths(commands);
    let mut names = BTreeSet::new();
    let mut storage = BTreeMap::new();
    let mut declarations = BTreeSet::new();
    let pgm_index = commands.iter().position(|c| c.name == "PGM").unwrap_or(0);
    let programs: Vec<_> = commands
        .iter()
        .enumerate()
        .filter(|(_, c)| c.name == "PGM")
        .collect();
    if programs.len() > 1 {
        return Err((
            programs[1].0,
            "Multiple PGM declarations are ambiguous".into(),
        ));
    }
    for (index, command) in &programs {
        if command.parameters.len() > 1
            || command
                .parameters
                .iter()
                .any(|p| !matches!(p,Parameter::Named(k,_) if k=="PARM"))
        {
            return Err((
                *index,
                "PGM accepts one optional PARM list of distinct variables".into(),
            ));
        }
        if let Some(value) = named(command, "PARM") {
            let values = match value {
                Value::List(v) => v.as_slice(),
                _ => std::slice::from_ref(value),
            };
            if values
                .iter()
                .any(|v| !matches!(v,Value::Variable(name) if !name.is_empty()))
            {
                return Err((*index, "PGM PARM entries must be nonempty variables".into()));
            }
        }
    }
    for name in formals {
        let id = storage_name(name);
        if !names.insert(name.clone()) || storage.insert(id, name.clone()).is_some() {
            return Err((
                pgm_index,
                "PGM PARM variables must be distinct without storage aliases".into(),
            ));
        }
    }
    for (index, command) in commands.iter().enumerate() {
        if command.name != "DCL" {
            continue;
        }
        let Some(Value::Variable(name)) = named(command, "VAR") else {
            return Err((index, "DCL requires VAR(&NAME)".into()));
        };
        if !declarations.insert(name.clone()) {
            return Err((
                index,
                format!("Duplicate DCL for &{name}; block shadowing is not supported"),
            ));
        }
        let id = storage_name(name);
        if storage.get(&id).is_some_and(|other| other != name) {
            return Err((
                index,
                format!("Variable &{name} aliases another CL storage identifier"),
            ));
        }
        storage.insert(id, name.clone());
        names.insert(name.clone());
        specification(command, fifo.contains(name) && !formals.contains(name))
            .map_err(|message| (index, message))?;
    }
    fn variables(value: &Value, result: &mut Vec<String>) {
        match value {
            Value::Variable(v) => result.push(v.clone()),
            Value::List(values) => {
                for v in values {
                    variables(v, result)
                }
            }
            _ => {}
        }
    }
    for (index, command) in commands.iter().enumerate() {
        let mut references = Vec::new();
        for parameter in &command.parameters {
            if let Parameter::Named(key, value) = parameter {
                if (command.name == "DCL" && key == "VAR")
                    || (command.name == "PGM" && key == "PARM")
                {
                    continue;
                }
                variables(value, &mut references);
            } else if let Parameter::Positional(value) = parameter {
                variables(value, &mut references);
            }
        }
        for name in references {
            if !names.contains(&name) {
                return Err((index, format!("Undeclared CL variable &{name}")));
            }
        }
    }
    Ok(())
}
