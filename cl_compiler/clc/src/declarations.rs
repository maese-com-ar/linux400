//! Scalar declaration contract. Metadata is private to the generated CL program.
use crate::ast::{Command, Parameter, Program, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spec {
    Legacy,
    Character(usize),
    Decimal(usize, usize),
    Integer(usize),
    Logical,
}

impl Spec {
    pub fn capacity(self) -> usize {
        match self {
            Self::Character(n) => n + 1,
            Self::Logical => 2,
            _ => 1024,
        }
    }
    pub fn tags(self) -> (usize, usize, usize) {
        match self {
            Self::Legacy => (0, 0, 0),
            Self::Character(n) => (1, n, 0),
            Self::Decimal(p, s) => (2, p, s),
            Self::Integer(n) => (3, n, 0),
            Self::Logical => (4, 1, 0),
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
        if let Some(value @ Value::List(_)) = named(command, key) {
            if crate::logical_values::candidate(value) {
                crate::logical_values::parse(value)
                    .map_err(|message| format!("{} {key}: {message}", command.name))?;
            } else {
                crate::expressions::parse(value)
                    .map_err(|message| format!("{} {key}: {message}", command.name))?;
            }
        }
    }
    if command.name == "DCL" {
        for parameter in &mut command.parameters {
            if let Parameter::Named(key, value) = parameter
                && key == "TYPE"
            {
                let kind = match value {
                    Value::Keyword(v) | Value::StringLiteral(v) => v.to_ascii_uppercase(),
                    _ => {
                        return Err("DCL TYPE requires a literal *CHAR, *DEC, *INT, or *LGL".into());
                    }
                };
                if !["*CHAR", "*DEC", "*INT", "*LGL"].contains(&kind.as_str()) {
                    return Err(format!("DCL TYPE({kind}) is not implemented"));
                }
                *value = Value::Keyword(kind);
            }
        }
    }
    Ok(())
}

pub fn specification(command: &Command, fifo_length: bool) -> Result<Spec, String> {
    if matches!(named(command,"TYPE"),Some(Value::Keyword(kind)) if kind=="*LGL") {
        if named(command, "LEN").is_some_and(|v| integer(v) != Some(1)) {
            return Err("DCL *LGL requires omitted LEN or literal LEN(1)".into());
        }
        return Ok(Spec::Logical);
    }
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
        .filter(|c| named(c, "KEYHEX").is_none() && named(c, "KEYVAR").is_none())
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
    let mut logical = BTreeSet::new();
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
        let spec = specification(command, fifo.contains(name) && !formals.contains(name))
            .map_err(|message| (index, message))?;
        if spec == Spec::Logical {
            logical.insert(name.clone());
        }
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
    for (index, command) in commands.iter().enumerate() {
        if let Some(value) = crate::logical_values::value(command) {
            if !matches!(named(command,"VAR"), Some(Value::Variable(name)) if logical.contains(name))
            {
                return Err((
                    index,
                    "Logical VALUE requires an explicit TYPE(*LGL) target".into(),
                ));
            }
            let condition =
                crate::logical_values::parse(value).map_err(|message| (index, message))?;
            crate::conditions::validate_logical_types(&condition, &logical)
                .map_err(|message| (index, message))?;
        }
        if matches!(command.name.as_str(), "IF" | "DOWHILE" | "DOUNTIL")
            && let Some(value) = named(command, "COND")
        {
            let condition = crate::conditions::parse(value).map_err(|message| (index, message))?;
            crate::conditions::validate_logical_types(&condition, &logical)
                .map_err(|message| (index, message))?;
        }
        let outputs: &[&str] = match command.name.as_str() {
            "RCVMSG" => &["KEYVAR", "STATE", "MSG", "RPY", "DELIVERY"],
            "L400WAITMSG" => &["RPY", "STATE"],
            "SNDPGMMSG" => &["KEYVAR"],
            "RCVDTAQ" => &["HEXVAR", "KEYVAR", "LENVAR"],
            _ => &[],
        };
        for key in outputs {
            if let Some(Value::Variable(name)) = named(command, key)
                && logical.contains(name)
            {
                return Err((
                    index,
                    format!(
                        "{} {key} cannot write an untyped receipt into *LGL &{name}",
                        command.name
                    ),
                ));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn logical_spec_types_conditions_and_receipt_destinations_are_strict_before_artifacts() {
        for len in ["", "LEN(1)"] {
            let ast = crate::parser::parse_file(&format!(
                "PGM\nDCL VAR(&F) TYPE(*LGL) {len}\nIF COND(&F) THEN(SNDPGMMSG MSG(&F))\nENDPGM\n"
            ))
            .unwrap();
            assert_eq!(specs(&ast)["F"], Spec::Logical);
        }
        for (condition, accepted) in [
            (format!("{}&F", "*NOT ".repeat(32)), true),
            (format!("{}&F", "*NOT ".repeat(33)), false),
            (format!("*NOT {}", vec!["&F"; 128].join(" *OR ")), true),
            (vec!["&F"; 129].join(" *OR "), false),
        ] {
            let source = format!(
                "PGM\nDCL VAR(&F) TYPE(*LGL)\nIF COND({condition}) THEN(SNDPGMMSG MSG(ok))\nENDPGM\n"
            );
            assert_eq!(crate::parser::parse_file(&source).is_ok(), accepted);
        }
        for len in ["LEN(0)", "LEN(2)", "LEN(1 0)", "LEN(&F)"] {
            let e =
                crate::parser::parse_file(&format!("PGM\nDCL VAR(&F) TYPE(*LGL) {len}\nENDPGM\n"))
                    .unwrap_err();
            assert_eq!(e.cpf(), "CPF0006");
            assert_eq!(e.line(), Some(2));
        }
        for kind in ["*CHAR", "*DEC", "*INT"] {
            assert!(crate::parser::parse_file(&format!("PGM\nDCL VAR(&F) TYPE({kind})\nIF COND(&F) THEN(SNDPGMMSG MSG('bad'))\nENDPGM\n")).is_err());
        }
        for (command, key) in [
            ("RCVMSG", "MSG"),
            ("RCVMSG", "RPY"),
            ("RCVMSG", "STATE"),
            ("RCVMSG", "DELIVERY"),
            ("RCVMSG", "KEYVAR"),
            ("L400WAITMSG", "RPY"),
            ("L400WAITMSG", "STATE"),
            ("SNDPGMMSG", "KEYVAR"),
            ("RCVDTAQ", "HEXVAR"),
            ("RCVDTAQ", "LENVAR"),
        ] {
            let e = crate::parser::parse_file(&format!(
                "PGM\nDCL VAR(&F) TYPE(*LGL)\n{command} {key}(&F)\nENDPGM\n"
            ))
            .unwrap_err();
            assert_eq!(e.cpf(), "CPF0006");
            assert_eq!(e.line(), Some(3));
        }
    }
    #[test]
    fn unsupported_control_parameters_never_discard_a_branch_silently() {
        for command in [
            "IF COND(1 *EQ 1) THEN(SNDPGMMSG MSG('ok')) ELSE(SNDPGMMSG MSG('discarded'))",
            "IF COND(1 *EQ 1) THEN(DO) EXTRA(x)",
            "DOWHILE COND(1 *EQ 1) EXTRA(x)",
            "DO PARM(x)",
            "ENDPGM EXTRA(x)",
            "ELSE CMD(SNDPGMMSG MSG(ignored))",
            "ENDDO EXTRA(x)",
        ] {
            let e = crate::parser::parse_file(&format!("PGM\n{command}\nENDPGM\n")).unwrap_err();
            assert_eq!(
                (e.cpf(), e.line(), e.column()),
                ("CPF0006", Some(2), Some(1)),
                "{command}"
            );
            assert!(e.to_string().contains("unsupported control parameter"));
        }
    }
}
