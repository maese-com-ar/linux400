//! Strict resource syntax and static cursor-name resolution, without execution.
use super::{
    InstructionKind as I, RowBinding, SqlInstruction, TransactionControl as T, parse,
    scan::{Kind, Raw, Token},
};
use crate::{Diagnostic, Program, Symbol, fail};
use std::collections::{BTreeMap, BTreeSet};
fn keyword(raw: &Raw, at: usize, value: &str) -> bool {
    raw.tokens.get(at).is_some_and(|t| parse::word(t, value))
}
fn require(raw: &Raw, at: usize, value: &str) -> Result<(), Diagnostic> {
    if keyword(raw, at, value) {
        Ok(())
    } else {
        Err(fail(
            raw.tokens.get(at).map_or(raw.at, |t| t.at),
            format!("Expected {value} in EXEC SQL resource statement"),
        ))
    }
}
fn end(raw: &Raw, at: usize) -> Result<(), Diagnostic> {
    if let Some(t) = raw.tokens.get(at) {
        Err(fail(t.at, "Unsupported trailing cursor/transaction clause"))
    } else {
        Ok(())
    }
}
fn name(raw: &Raw, at: usize) -> Result<String, Diagnostic> {
    let t = raw
        .tokens
        .get(at)
        .ok_or_else(|| fail(raw.at, "Expected cursor name"))?;
    let Kind::Word(n) = &t.kind else {
        return Err(fail(
            t.at,
            "Cursor name must be an unquoted simple ASCII identifier",
        ));
    };
    if n.len() > 63
        || !n.bytes().next().is_some_and(|b| b.is_ascii_uppercase())
        || !n
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
    {
        return Err(fail(
            t.at,
            "Cursor name requires 1..63 ASCII letters/digits/underscore, starting with a letter",
        ));
    }
    Ok(n.clone())
}
fn output(
    raw: &Raw,
    symbols: &BTreeMap<String, Symbol>,
    mut i: usize,
) -> Result<RowBinding, Diagnostic> {
    let at = raw.tokens.get(i).map_or(raw.at, |t| t.at);
    let mut targets = vec![];
    let mut names = BTreeSet::new();
    loop {
        let t = raw
            .tokens
            .get(i)
            .ok_or_else(|| fail(at, "FETCH INTO requires :host targets"))?;
        if t.kind != Kind::Colon {
            return Err(fail(t.at, "FETCH INTO requires :host targets"));
        }
        let (host, next) = parse::host(raw, i, symbols)?;
        for name in std::iter::once(&host.name).chain(host.indicator.iter()) {
            if !names.insert(name.clone()) {
                return Err(fail(host.at, "FETCH targets/indicators must not alias"));
            }
        }
        targets.push(host);
        if targets.len() > 256 {
            return Err(fail(t.at, "Too many FETCH targets"));
        }
        i = next;
        if raw.tokens.get(i).is_some_and(|t| t.kind == Kind::Comma) {
            i += 1;
        } else {
            break;
        }
    }
    end(raw, i)?;
    Ok(RowBinding { targets, at })
}
pub(crate) fn compile(
    raw: Raw,
    symbols: &BTreeMap<String, Symbol>,
) -> Result<SqlInstruction, Diagnostic> {
    let at = raw.tokens.first().map_or(raw.at, |t| t.at);
    let mut resource_span = None;
    let kind = if keyword(&raw, 0, "DECLARE") {
        let name = name(&raw, 1)?;
        resource_span = Some(raw.tokens[1].at);
        let mut i = 2;
        if keyword(&raw, i, "NO") {
            require(&raw, i + 1, "SCROLL")?;
            i += 2;
        }
        require(&raw, i, "CURSOR")?;
        i += 1;
        if keyword(&raw, i, "WITHOUT") {
            require(&raw, i + 1, "HOLD")?;
            i += 2;
        }
        require(&raw, i, "FOR")?;
        i += 1;
        require(&raw, i, "SELECT")?;
        let offset = raw.tokens[i].start;
        let query = Raw {
            text: raw.text[offset..].into(),
            at: raw.tokens[i].at,
            tokens: raw.tokens[i..]
                .iter()
                .map(|t| Token {
                    start: t.start - offset,
                    end: t.end - offset,
                    ..t.clone()
                })
                .collect(),
        };
        I::DeclareCursor {
            name,
            query: parse::compile(query, symbols, true)?,
        }
    } else if keyword(&raw, 0, "OPEN") || keyword(&raw, 0, "CLOSE") {
        let name = name(&raw, 1)?;
        resource_span = Some(raw.tokens[1].at);
        end(&raw, 2)?;
        if keyword(&raw, 0, "OPEN") {
            I::OpenCursor { name }
        } else {
            I::CloseCursor { name }
        }
    } else if keyword(&raw, 0, "FETCH") {
        let mut i = 1;
        if keyword(&raw, i, "NEXT") {
            i += 1;
        }
        if keyword(&raw, i, "FROM") {
            i += 1;
        }
        let name = name(&raw, i)?;
        resource_span = Some(raw.tokens[i].at);
        require(&raw, i + 1, "INTO")?;
        I::FetchCursor {
            name,
            output: output(&raw, symbols, i + 2)?,
        }
    } else if keyword(&raw, 0, "BEGIN")
        || keyword(&raw, 0, "START")
        || keyword(&raw, 0, "COMMIT")
        || keyword(&raw, 0, "ROLLBACK")
    {
        let op = if keyword(&raw, 0, "COMMIT") {
            T::Commit
        } else if keyword(&raw, 0, "ROLLBACK") {
            T::Rollback
        } else {
            T::Begin
        };
        let mut i = 1;
        if keyword(&raw, 0, "START") {
            require(&raw, 1, "TRANSACTION")?;
            i = 2;
        } else if keyword(&raw, i, "WORK") || keyword(&raw, i, "TRANSACTION") {
            i += 1;
        }
        end(&raw, i)?;
        I::Transaction(op)
    } else {
        I::Statement(parse::compile(raw, symbols, false)?)
    };
    Ok(SqlInstruction {
        kind,
        at,
        resource_span,
    })
}
pub(crate) fn validate(program: &Program) -> Result<(), Diagnostic> {
    let mut names = BTreeSet::new();
    for instruction in super::instructions(program) {
        match instruction.kind() {
            I::DeclareCursor { name, .. } => {
                if !names.insert(name) {
                    return Err(fail(
                        instruction.at,
                        format!("Duplicate cursor declaration {name}"),
                    ));
                }
                if names.len() > 64 {
                    return Err(fail(
                        instruction.at,
                        "At most 64 cursor declarations per program",
                    ));
                }
            }
            I::OpenCursor { name } | I::FetchCursor { name, .. } | I::CloseCursor { name }
                if !names.contains(name) =>
            {
                return Err(fail(
                    instruction.at,
                    format!("Cursor {name} must be declared before use"),
                ));
            }
            _ => (),
        }
    }
    Ok(())
}
