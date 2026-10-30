//! Named commands for bounded, literal-only CL control flow.
//! Dynamic values and inline nested commands remain unsupported.
use crate::cl;
use std::collections::BTreeMap;

pub(super) fn parse(
    tokens: &[String],
    values: &super::integers::KnownInts,
) -> Result<(bool, Vec<String>), String> {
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
        super::known_condition::parse(raw_condition, values)?,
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

pub(super) fn parse_while(tokens: &[String]) -> Result<String, String> {
    if tokens.len() != 2 || !tokens[0].eq_ignore_ascii_case("DOWHILE") {
        return Err("CLJOB1 DOWHILE requires explicit COND(...)".into());
    }
    let (key, raw) = cl::named_argument(&tokens[1])
        .map_err(|e| e.to_string())?
        .ok_or("CLJOB1 DOWHILE requires named COND")?;
    if key != "COND" || !tokens[1].to_ascii_uppercase().starts_with("COND(") {
        return Err("CLJOB1 DOWHILE requires explicit COND(...)".into());
    }
    Ok(raw)
}
