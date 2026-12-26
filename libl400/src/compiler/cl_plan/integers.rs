//! Known, program-local signed INT values; no external parameters or job state.
use crate::cl;
use std::collections::BTreeMap;

#[derive(Clone, Copy)]
struct Integer {
    bytes: u8,
    value: i64,
}

#[derive(Default)]
pub(super) struct KnownInts(BTreeMap<String, Integer>);

fn name(raw: &str) -> Result<String, String> {
    let raw = raw
        .strip_prefix('&')
        .ok_or("CLJOB1 requires a local &variable")?;
    if raw.is_empty()
        || raw.len() > 10
        || !raw.as_bytes()[0].is_ascii_alphabetic()
        || !raw.bytes().all(|c| c.is_ascii_alphanumeric())
    {
        return Err(
            "CLJOB1 variable names require 1-10 ASCII letters/digits, starting with a letter"
                .into(),
        );
    }
    Ok(raw.to_ascii_uppercase())
}

fn fields(tokens: &[String], allowed: &[&str]) -> Result<BTreeMap<String, String>, String> {
    let mut fields = BTreeMap::new();
    for token in &tokens[1..] {
        let (key, raw) = cl::named_argument(token)
            .map_err(|e| e.to_string())?
            .ok_or("CLJOB1 requires explicit named variable fields")?;
        if !allowed.contains(&key.as_str())
            || !token.to_ascii_uppercase().starts_with(&format!("{key}("))
            || fields.insert(key, raw).is_some()
        {
            return Err("Unsupported or duplicate CLJOB1 variable field".into());
        }
    }
    Ok(fields)
}

fn fits(bytes: u8, value: i64) -> bool {
    match bytes {
        2 => i16::try_from(value).is_ok(),
        4 => i32::try_from(value).is_ok(),
        _ => false,
    }
}

impl KnownInts {
    pub(super) fn declare(&mut self, tokens: &[String]) -> Result<(), String> {
        let fields = fields(tokens, &["VAR", "TYPE", "LEN", "VALUE"])?;
        let key = name(fields.get("VAR").ok_or("CLJOB1 DCL requires VAR")?)?;
        if !fields
            .get("TYPE")
            .is_some_and(|v| v.eq_ignore_ascii_case("*INT"))
        {
            return Err("CLJOB1 DCL currently requires TYPE(*INT)".into());
        }
        let bytes = fields
            .get("LEN")
            .map(String::as_str)
            .unwrap_or("4")
            .parse::<u8>()
            .map_err(|_| "CLJOB1 INT LEN requires 2 or 4")?;
        let value = fields
            .get("VALUE")
            .map(String::as_str)
            .unwrap_or("0")
            .parse::<i64>()
            .map_err(|_| "CLJOB1 INT initialization requires an integer literal")?;
        if !fits(bytes, value) {
            return Err("CLJOB1 INT requires LEN(2/4) and a fitting signed value".into());
        }
        if self.0.contains_key(&key) {
            return Err("Duplicate CLJOB1 local variable".into());
        }
        self.0.insert(key, Integer { bytes, value });
        Ok(())
    }

    pub(super) fn resolve(&self, raw: &str) -> Result<i64, String> {
        if raw.starts_with('&') {
            let key = name(raw)?;
            self.0
                .get(&key)
                .map(|v| v.value)
                .ok_or_else(|| "Unknown CLJOB1 local integer".into())
        } else {
            raw.parse::<i64>().map_err(|_| {
                "CLJOB1 COND/VALUE requires integer literals or declared local INT values".into()
            })
        }
    }

    pub(super) fn assign(&mut self, tokens: &[String], active: bool) -> Result<(), String> {
        let fields = fields(tokens, &["VAR", "VALUE"])?;
        let key = name(fields.get("VAR").ok_or("CLJOB1 CHGVAR requires VAR")?)?;
        let target = *self.0.get(&key).ok_or("Unknown CLJOB1 CHGVAR target")?;
        let raw = fields.get("VALUE").ok_or("CLJOB1 CHGVAR requires VALUE")?;
        let value = super::arithmetic::evaluate(raw, |operand| {
            if operand.starts_with('&') {
                let source = self
                    .0
                    .get(&name(operand)?)
                    .ok_or("Unknown CLJOB1 CHGVAR source")?;
                if source.bytes > target.bytes {
                    return Err("CLJOB1 integer narrowing conversion is not implemented".into());
                }
            }
            self.resolve(operand)
        })?;
        if !fits(target.bytes, value) {
            return Err("CLJOB1 assigned literal does not fit declared INT length".into());
        }
        if active {
            self.0.insert(key, Integer { value, ..target });
        }
        Ok(())
    }
}
