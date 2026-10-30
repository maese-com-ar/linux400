//! Initial closed condition: two signed integer literals and one relation.
//! Dynamic values, logical composition and nested commands remain unsupported.
use crate::cl;
use std::collections::BTreeMap;

fn condition(raw: &str) -> Result<bool, String> {
    let tokens = cl::tokenize(raw).map_err(|e| e.to_string())?;
    if tokens.len() != 3 {
        return Err("CLJOB1 COND requires integer relation integer".into());
    }
    let left = tokens[0]
        .parse::<i64>()
        .map_err(|_| "CLJOB1 COND requires signed integer literals")?;
    let right = tokens[2]
        .parse::<i64>()
        .map_err(|_| "CLJOB1 COND requires signed integer literals")?;
    match tokens[1].to_ascii_uppercase().as_str() {
        "*EQ" | "EQ" | "=" => Ok(left == right),
        "*NE" | "NE" | "<>" => Ok(left != right),
        "*LT" | "LT" | "<" => Ok(left < right),
        "*GT" | "GT" | ">" => Ok(left > right),
        "*LE" | "LE" | "<=" => Ok(left <= right),
        "*GE" | "GE" | ">=" => Ok(left >= right),
        _ => Err("CLJOB1 COND requires EQ/NE/LT/GT/LE/GE".into()),
    }
}

pub(super) fn parse(tokens: &[String]) -> Result<(bool, Vec<String>), String> {
    if tokens.len() != 3 || !tokens[0].eq_ignore_ascii_case("IF") {
        return Err("CLJOB1 IF requires explicit COND(...) and THEN(...)".into());
    }
    let mut fields = BTreeMap::new();
    for token in &tokens[1..] {
        let (key, raw) = cl::named_argument(token)
            .map_err(|e| e.to_string())?
            .ok_or("CLJOB1 IF requires named COND and THEN")?;
        if !["COND", "THEN"].contains(&key.as_str())
            || !token.to_ascii_uppercase().starts_with(&format!("{key}("))
            || fields.insert(key, raw).is_some()
        {
            return Err("Unsupported or duplicate CLJOB1 IF field".into());
        }
    }
    let raw_condition = fields.get("COND").ok_or("CLJOB1 IF requires COND")?;
    let raw_command = fields.get("THEN").ok_or("CLJOB1 IF requires THEN")?;
    // Parse both operands before selecting; caller validates the command even
    // for false conditions before discarding its closed operation.
    Ok((
        condition(raw_condition)?,
        cl::tokenize(raw_command).map_err(|e| e.to_string())?,
    ))
}

pub(super) fn parse_else(tokens: &[String]) -> Result<Vec<String>, String> {
    if tokens.len() != 2 || !tokens[0].eq_ignore_ascii_case("ELSE") {
        return Err("CLJOB1 ELSE requires explicit CMD(simple command)".into());
    }
    let (key, raw) = cl::named_argument(&tokens[1])
        .map_err(|e| e.to_string())?
        .ok_or("CLJOB1 ELSE requires named CMD")?;
    if key != "CMD" || !tokens[1].to_ascii_uppercase().starts_with("CMD(") {
        return Err("CLJOB1 ELSE requires explicit CMD(simple command)".into());
    }
    cl::tokenize(&raw).map_err(|e| e.to_string())
}
