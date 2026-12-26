//! RPG-COLUMN1: explicit fixed D and C / column-limited free frontend.
//! Produces the existing typed parser's tokens with physical source coordinates.
//! Unsupported specifications/columns/operations are never discarded as code.
use crate::{
    Diagnostic, Span, fail,
    lexer::{self, Token, TokenKind},
};
mod traditional;

fn fragment(text: &str, line: usize, offset: usize) -> Result<Vec<Token>, Diagnostic> {
    let mut tokens = lexer::lex(&format!("**free\n{text}")).map_err(|mut d| {
        d.line = line + d.line.saturating_sub(2);
        d.column += offset;
        d
    })?;
    tokens.pop(); // Fragment's synthetic End, not a source token.
    for token in &mut tokens {
        token.span.line = line;
        token.span.column += offset;
        if matches!(token.kind, TokenKind::Sql(_)) {
            return Err(fail(token.span, "RPG-COLUMN1 does not support EXEC SQL"));
        }
    }
    Ok(tokens)
}
fn assignment(tokens: &[Token]) -> bool {
    if !matches!(tokens.first().map(|t| &t.kind), Some(TokenKind::Word(_))) {
        return false;
    }
    let at = if tokens
        .get(1)
        .is_some_and(|t| t.kind == TokenKind::Mark("."))
    {
        if !matches!(tokens.get(2).map(|t| &t.kind), Some(TokenKind::Word(_))) {
            return false;
        }
        3
    } else {
        1
    };
    matches!(
        tokens.get(at).map(|t| &t.kind),
        Some(TokenKind::Mark("=" | "+=" | "-=" | "*="))
    )
}
fn calculation(row: &str, line: usize) -> Result<Vec<Token>, Diagnostic> {
    if let Some(column) = row
        .as_bytes()
        .iter()
        .enumerate()
        .skip(6)
        .take(5)
        .find_map(|(n, b)| (*b != b' ').then_some(n + 1))
    {
        return Err(fail(
            Span { line, column },
            "Fixed C control levels and conditioning indicators are unsupported",
        ));
    }
    let operation = row.get(25..row.len().min(35)).unwrap_or("");
    if operation.as_bytes().first() == Some(&b' ') {
        return Err(fail(
            Span { line, column: 26 },
            "Fixed C opcode must start in column 26",
        ));
    }
    let operation = operation.trim_end().to_ascii_uppercase();
    let at = Span { line, column: 26 };
    if let Some(operands) = traditional::calculation(row, line, &operation)? {
        return Ok(operands);
    }
    let mut tokens = Vec::new();
    if let Some(column) = row
        .bytes()
        .enumerate()
        .skip(11)
        .take(14)
        .find_map(|(n, b)| (b != b' ').then_some(n + 1))
    {
        return Err(fail(
            Span { line, column },
            "This fixed operation requires an empty first factor",
        ));
    }
    let mut operands = fragment(row.get(35..).unwrap_or(""), line, 35)?;
    if let Some(token) = operands.iter().find(|t| t.kind == TokenKind::Mark(";")) {
        return Err(fail(
            token.span,
            "Fixed C takes one operation per line, without semicolons",
        ));
    }
    match operation.as_str() {
        "EVAL" => {
            if !assignment(&operands) {
                return Err(fail(
                    at,
                    "Fixed EVAL requires a typed assignment expression",
                ));
            }
        }
        "IF" | "DOW" | "DOU" => {
            if operands.is_empty() {
                return Err(fail(
                    at,
                    "Fixed conditional operation requires an expression",
                ));
            }
            tokens.push(Token {
                kind: TokenKind::Word(operation),
                span: at,
            });
        }
        "ELSE" | "ENDIF" | "ENDDO" | "LEAVE" | "ITER" | "RETURN" => {
            if !operands.is_empty() {
                return Err(fail(
                    operands[0].span,
                    "Fixed block/control operation takes no operands in RPG-COLUMN1",
                ));
            }
            tokens.push(Token {
                kind: TokenKind::Word(operation),
                span: at,
            });
        }
        _ => {
            return Err(fail(
                at,
                "Unsupported fixed C opcode/extender or continuation in RPG-COLUMN1",
            ));
        }
    }
    tokens.append(&mut operands);
    Ok(tokens)
}

pub(crate) fn lex(source: &str) -> Result<Vec<Token>, Diagnostic> {
    if source.len() > 65536 {
        return Err(fail(Span::START, "Source exceeds 65536 bytes"));
    }
    if source
        .lines()
        .next()
        .is_some_and(|s| s.trim().eq_ignore_ascii_case("**free"))
    {
        return Err(fail(
            Span::START,
            "RPG-COLUMN1 requires column source without **FREE",
        ));
    }
    let mut tokens = vec![];
    let mut end = Span::START;
    for (index, raw) in source.split('\n').enumerate() {
        let line = index + 1;
        let row = raw.strip_suffix('\r').unwrap_or(raw);
        if let Some(column) = row.bytes().position(|b| !(32..=126).contains(&b)) {
            return Err(fail(
                Span {
                    line,
                    column: column + 1,
                },
                "RPG-COLUMN1 requires printable ASCII columns; tabs/controls are unsupported",
            ));
        }
        if let Some(column) = row
            .as_bytes()
            .iter()
            .enumerate()
            .skip(80)
            .find_map(|(n, b)| (*b != b' ').then_some(n + 1))
        {
            return Err(fail(
                Span { line, column },
                "Nonblank columns after 80 are unsupported; source is not truncated",
            ));
        }
        let row = &row[..row.len().min(80)];
        end = Span {
            line,
            column: row.len() + 1,
        };
        // Sequence/comment area 1..5 has no executable meaning. Validate ASCII
        // and bounds before recognizing blank or column-7 comment records.
        if row.get(5..).unwrap_or("").trim().is_empty() || row.as_bytes().get(6) == Some(&b'*') {
            continue;
        }
        let kind = row.as_bytes().get(5).copied().unwrap_or(b' ');
        if kind == b' ' && row.as_bytes().get(6).copied().unwrap_or(b' ') == b' ' {
            tokens.extend(fragment(row.get(7..).unwrap_or(""), line, 7)?);
        } else if kind.eq_ignore_ascii_case(&b'D') {
            tokens.extend(traditional::definition(row, line)?);
            tokens.push(Token {
                kind: TokenKind::Mark(";"),
                span: end,
            });
        } else if kind.eq_ignore_ascii_case(&b'C') {
            tokens.extend(calculation(row, line)?);
            tokens.push(Token {
                kind: TokenKind::Mark(";"),
                span: end,
            });
        } else {
            return Err(fail(
                Span { line, column: 6 },
                "RPG-COLUMN1 supports standalone D, fixed C and column-limited free statements",
            ));
        }
        if tokens.len() > 8192 {
            return Err(fail(end, "Source exceeds 8192 tokens"));
        }
    }
    if tokens.is_empty() {
        return Err(fail(
            Span::START,
            "RPG-COLUMN1 requires a declaration or operation",
        ));
    }
    tokens.push(Token {
        kind: TokenKind::End,
        span: end,
    });
    Ok(tokens)
}
