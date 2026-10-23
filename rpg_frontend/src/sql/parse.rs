use super::{
    Host, HostType, Mode, QueryPart, SqlPlan,
    scan::{Kind, Raw, Token},
};
use crate::{Diagnostic, Span, Symbol, Type, fail, normalize};
use std::collections::{BTreeMap, BTreeSet};
pub(super) fn word(t: &Token, name: &str) -> bool {
    matches!(&t.kind,Kind::Word(w) if w==name)
}
fn parse_name(tokens: &[Token], at: usize) -> Result<(String, usize), Diagnostic> {
    let token = tokens.get(at).ok_or_else(|| {
        fail(
            tokens.last().map_or(Span::START, |t| t.at),
            "Expected host variable name",
        )
    })?;
    let Kind::Word(value) = &token.kind else {
        return Err(fail(token.at, "Expected host variable name"));
    };
    let mut value = value.clone();
    let mut end = at + 1;
    if tokens
        .get(end)
        .is_some_and(|t| t.kind == Kind::Dot && t.start == token.end)
    {
        let field = tokens
            .get(end + 1)
            .ok_or_else(|| fail(token.at, "Expected qualified host field"))?;
        let Kind::Word(part) = &field.kind else {
            return Err(fail(field.at, "Expected qualified host field"));
        };
        if field.start != tokens[end].end {
            return Err(fail(field.at, "No spaces inside a qualified host name"));
        }
        value.push('.');
        value.push_str(part);
        end += 2;
    }
    if let Some(dot) = tokens.get(end).filter(|t| t.kind == Kind::Dot) {
        return Err(fail(
            dot.at,
            "Host qualification requires contiguous DS.field, at most one level",
        ));
    }
    let value = normalize(&value).ok_or_else(|| fail(token.at, "Invalid RPG host name"))?;
    Ok((value, end))
}
pub(super) fn host(
    raw: &Raw,
    at: usize,
    symbols: &BTreeMap<String, Symbol>,
) -> Result<(Host, usize), Diagnostic> {
    let tokens = &raw.tokens;
    let colon = &tokens[at];
    if !tokens.get(at + 1).is_some_and(|t| t.start == colon.end) {
        return Err(fail(colon.at, "Host name must immediately follow ':'"));
    }
    let (name, mut end) = parse_name(tokens, at + 1)?;
    let symbol = symbols
        .get(&name)
        .ok_or_else(|| fail(colon.at, format!("Unknown host variable {name}")))?;
    let explicit = tokens.get(end).is_some_and(|t| word(t, "INDICATOR"));
    if explicit {
        end += 1;
    }
    let mut indicator_span = None;
    let indicator = if tokens.get(end).is_some_and(|t| t.kind == Kind::Colon) {
        let marker = &tokens[end];
        if !tokens.get(end + 1).is_some_and(|t| t.start == marker.end) {
            return Err(fail(marker.at, "Indicator name must follow ':'"));
        }
        indicator_span = Some(tokens[end + 1].at);
        let (indicator, next) = parse_name(tokens, end + 1)?;
        end = next;
        let s = symbols
            .get(&indicator)
            .ok_or_else(|| fail(marker.at, "Unknown NULL indicator"))?;
        if s.kind != Type::Integer16 {
            return Err(fail(
                marker.at,
                "SQL NULL indicator requires signed INT(5), not IND",
            ));
        }
        if indicator == name {
            return Err(fail(
                marker.at,
                "Host and NULL indicator must be different variables",
            ));
        }
        Some(indicator)
    } else {
        if explicit {
            return Err(fail(colon.at, "INDICATOR requires :variable"));
        }
        None
    };
    Ok((
        Host {
            name,
            kind: HostType::of(symbol.kind),
            indicator,
            at: colon.at,
            native: symbol.kind,
            scope: None,
            indicator_scope: None,
            name_span: tokens[at + 1].at,
            indicator_span,
        },
        end,
    ))
}
pub(super) fn compile(
    raw: Raw,
    symbols: &BTreeMap<String, Symbol>,
    cursor: bool,
) -> Result<SqlPlan, Diagnostic> {
    let tokens = &raw.tokens;
    let first = tokens
        .first()
        .ok_or_else(|| fail(raw.at, "Empty EXEC SQL statement"))?;
    let mode = match &first.kind {
        Kind::Word(s) if s == "SELECT" => {
            if cursor {
                Mode::CursorSelect
            } else {
                Mode::SelectInto
            }
        }
        Kind::Word(s) if s == "INSERT" => Mode::Insert,
        Kind::Word(s) if s == "UPDATE" => Mode::Update,
        Kind::Word(s) if s == "DELETE" => Mode::Delete,
        _ => {
            return Err(fail(
                first.at,
                "SQL data profile supports SELECT INTO/INSERT/UPDATE/DELETE",
            ));
        }
    };
    if mode == Mode::CursorSelect && tokens.len() < 2 {
        return Err(fail(first.at, "Cursor SELECT list is missing"));
    }
    let mut depth = 0;
    let mut into = None;
    let mut i = 0;
    while i < tokens.len() {
        let t = &tokens[i];
        if t.kind == Kind::Colon {
            let (_, next) = host(&raw, i, symbols)?;
            i = next;
            continue;
        }
        match t.kind {
            Kind::Left => {
                depth += 1;
                if depth > 64 {
                    return Err(fail(t.at, "SQL parentheses exceed depth 64"));
                }
            }
            Kind::Right => {
                if depth == 0 {
                    return Err(fail(t.at, "Unmatched SQL ')'"));
                }
                depth -= 1;
            }
            _ => {}
        }
        if depth == 0 && word(t, "INTO") && mode == Mode::CursorSelect {
            return Err(fail(
                t.at,
                "DECLARE query has no INTO; put host targets in FETCH",
            ));
        }
        if depth == 0 && word(t, "INTO") && mode == Mode::SelectInto && into.replace(i).is_some() {
            return Err(fail(t.at, "Multiple top-level INTO clauses"));
        }
        if depth == 0 && word(t, "RETURNING") && mode != Mode::SelectInto {
            return Err(fail(t.at, "DML RETURNING is outside this binding profile"));
        }
        i += 1;
    }
    if depth != 0 {
        return Err(fail(first.at, "Unclosed SQL parentheses"));
    }
    let mut targets = vec![];
    let mut removed = None;
    if mode == Mode::SelectInto {
        let into =
            into.ok_or_else(|| fail(first.at, "SELECT requires an INTO host target list"))?;
        if into <= 1 {
            return Err(fail(tokens[into].at, "SELECT list is missing"));
        }
        let mut i = into + 1;
        let mut writes = BTreeSet::new();
        loop {
            let token = tokens
                .get(i)
                .ok_or_else(|| fail(tokens[into].at, "INTO requires :host targets"))?;
            if token.kind != Kind::Colon {
                return Err(fail(token.at, "INTO requires :host targets"));
            }
            let (target, next) = host(&raw, i, symbols)?;
            for name in std::iter::once(&target.name).chain(target.indicator.iter()) {
                if !writes.insert(name.clone()) {
                    return Err(fail(target.at, "INTO targets/indicators must not alias"));
                }
            }
            targets.push(target);
            i = next;
            if targets.len() > 256 {
                return Err(fail(token.at, "Too many INTO targets"));
            }
            if tokens.get(i).is_some_and(|t| t.kind == Kind::Comma) {
                i += 1;
                continue;
            }
            break;
        }
        if let Some(t) = tokens.get(i)
            && ![
                "FROM",
                "WHERE",
                "GROUP",
                "HAVING",
                "ORDER",
                "LIMIT",
                "OFFSET",
                "FETCH",
                "FOR",
                "UNION",
                "INTERSECT",
                "EXCEPT",
            ]
            .iter()
            .any(|w| word(t, w))
        {
            return Err(fail(t.at, "Unexpected token after INTO targets"));
        }
        removed = Some((tokens[into].start, tokens[i - 1].end));
    }
    let mut query = String::new();
    let mut parts = vec![];
    let mut copied = 0;
    let mut i = 0;
    let mut parameters = vec![];
    while i < tokens.len() {
        let t = &tokens[i];
        if let Some((begin, end)) = removed
            && t.start == begin
        {
            query.push_str(&raw.text[copied..begin]);
            query.push(' ');
            parts.push(QueryPart::Text(format!("{} ", &raw.text[copied..begin])));
            copied = end;
            while i < tokens.len() && tokens[i].start < end {
                i += 1;
            }
            continue;
        }
        if t.kind == Kind::Colon {
            let (value, end) = host(&raw, i, symbols)?;
            query.push_str(&raw.text[copied..t.start]);
            parts.push(QueryPart::Text(raw.text[copied..t.start].into()));
            parts.push(QueryPart::Parameter(parameters.len()));
            parameters.push(value);
            if parameters.len() > 256 {
                return Err(fail(t.at, "SQL statement exceeds 256 parameters"));
            }
            query.push_str(
                &parameters
                    .last()
                    .expect("parameter pushed")
                    .kind
                    .cast(parameters.len()),
            );
            copied = tokens[end - 1].end;
            i = end;
        } else {
            i += 1;
        }
    }
    query.push_str(&raw.text[copied..]);
    parts.push(QueryPart::Text(raw.text[copied..].into()));
    if query.len() > 131072 {
        return Err(fail(first.at, "Prepared SQL exceeds 128 KiB"));
    }
    Ok(SqlPlan {
        query: query.trim().into(),
        parts,
        mode,
        parameters,
        targets,
        at: first.at,
    })
}
