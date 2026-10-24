use crate::{Diagnostic, Span, fail};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TokenKind {
    Word(String),
    Number(String),
    Text(String),
    Sql(crate::sql::scan::Raw),
    Mark(&'static str),
    End,
}
#[derive(Debug, Clone)]
pub(crate) struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

pub(crate) fn lex(source: &str) -> Result<Vec<Token>, Diagnostic> {
    if source.len() > 65536 {
        return Err(fail(Span::START, "Source exceeds 65536 bytes"));
    }
    let (header, body) = source.split_once('\n').unwrap_or((source, ""));
    if !header.is_ascii() {
        return Err(fail(Span::START, "Only ASCII RPG source is supported"));
    }
    if !header.trim().eq_ignore_ascii_case("**free") {
        return Err(fail(
            Span::START,
            "Expected **FREE on the first line; fixed format is unsupported",
        ));
    }
    let mut line = 2;
    let mut column = 1;
    let mut index = 0;
    let bytes = body.as_bytes();
    let mut tokens = vec![];
    while index < bytes.len() {
        let b = bytes[index];
        let span = Span { line, column };
        let start = index;
        if !b.is_ascii() {
            return Err(fail(span, "Only ASCII RPG source is supported"));
        }
        if b.is_ascii_whitespace() {
            if b == b'\n' {
                line += 1;
                column = 1;
            } else {
                column += 1;
            }
            index += 1;
            continue;
        }
        if b == b'/' && bytes.get(index + 1) == Some(&b'/') {
            while index < bytes.len() && bytes[index] != b'\n' {
                if !bytes[index].is_ascii() {
                    return Err(fail(
                        Span { line, column },
                        "Only ASCII comments are supported",
                    ));
                }
                index += 1;
                column += 1;
            }
            continue;
        }
        let kind = if b.is_ascii_alphabetic() || b == b'_' {
            index += 1;
            while index < bytes.len()
                && (bytes[index].is_ascii_alphanumeric() || bytes[index] == b'_')
            {
                index += 1;
            }
            let base = body[start..index].to_ascii_uppercase();
            if base == "EXEC" {
                let mut next = index;
                while bytes.get(next).is_some_and(u8::is_ascii_whitespace) {
                    next += 1;
                }
                if next > index
                    && body
                        .get(next..next + 3)
                        .is_some_and(|s| s.eq_ignore_ascii_case("SQL"))
                    && !bytes
                        .get(next + 3)
                        .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
                {
                    let begin = next + 3;
                    let sql_at = crate::sql::scan::advance(span, &body[start..begin]);
                    let (raw, consumed) = crate::sql::scan::scan(&body[begin..], sql_at)?;
                    index = begin + consumed;
                    let end = crate::sql::scan::advance(span, &body[start..index]);
                    line = end.line;
                    column = end.column;
                    tokens.push(Token {
                        kind: TokenKind::Sql(raw),
                        span,
                    });
                    if tokens.len() > 8192 {
                        return Err(fail(span, "Source exceeds 8192 tokens"));
                    }
                    continue;
                }
            }
            if (base == "DCL" || base == "END") && bytes.get(index) == Some(&b'-') {
                let mut end = index + 1;
                while end < bytes.len() && bytes[end].is_ascii_alphabetic() {
                    end += 1;
                }
                let candidate = body[start..end].to_ascii_uppercase();
                if matches!(
                    candidate.as_str(),
                    "DCL-F"
                        | "DCL-S"
                        | "DCL-DS"
                        | "END-DS"
                        | "DCL-PROC"
                        | "END-PROC"
                        | "DCL-PI"
                        | "END-PI"
                        | "DCL-PR"
                        | "END-PR"
                ) {
                    index = end;
                }
            }
            TokenKind::Word(body[start..index].to_ascii_uppercase())
        } else if b.is_ascii_digit() {
            index += 1;
            while bytes.get(index).is_some_and(u8::is_ascii_digit) {
                index += 1;
            }
            if bytes.get(index) == Some(&b'.')
                && bytes.get(index + 1).is_some_and(u8::is_ascii_digit)
            {
                index += 1;
                while bytes.get(index).is_some_and(u8::is_ascii_digit) {
                    index += 1;
                }
            }
            TokenKind::Number(body[start..index].into())
        } else if b == b'\'' {
            index += 1;
            let mut value = String::new();
            let mut closed = false;
            while index < bytes.len() {
                let c = bytes[index];
                if !(32..=126).contains(&c) {
                    return Err(fail(
                        span,
                        "String literals require printable ASCII on one line",
                    ));
                }
                index += 1;
                if c == b'\'' {
                    if bytes.get(index) == Some(&b'\'') {
                        index += 1;
                        value.push('\'');
                    } else {
                        closed = true;
                        break;
                    }
                } else {
                    value.push(char::from(c));
                }
                if value.len() > 4096 {
                    return Err(fail(span, "String literal exceeds 4096 characters"));
                }
            }
            if !closed {
                return Err(fail(span, "Unterminated string literal"));
            }
            TokenKind::Text(value)
        } else {
            let two = bytes.get(index + 1).map(|next| (b, *next));
            let pair = match two {
                Some((b'+', b'=')) => Some("+="),
                Some((b'-', b'=')) => Some("-="),
                Some((b'*', b'=')) => Some("*="),
                Some((b'<', b'=')) => Some("<="),
                Some((b'>', b'=')) => Some(">="),
                Some((b'<', b'>')) => Some("<>"),
                _ => None,
            };
            if let Some(mark) = pair {
                index += 2;
                TokenKind::Mark(mark)
            } else {
                index += 1;
                TokenKind::Mark(match b {
                    b';' => ";",
                    b'%' => "%",
                    b'(' => "(",
                    b')' => ")",
                    b':' => ":",
                    b'.' => ".",
                    b'+' => "+",
                    b'-' => "-",
                    b'*' => "*",
                    b'=' => "=",
                    b'<' => "<",
                    b'>' => ">",
                    _ => {
                        return Err(fail(
                            span,
                            format!("Unsupported RPG character '{}'", char::from(b)),
                        ));
                    }
                })
            }
        };
        column += index - start;
        tokens.push(Token { kind, span });
        if tokens.len() > 8192 {
            return Err(fail(span, "Source exceeds 8192 tokens"));
        }
    }
    tokens.push(Token {
        kind: TokenKind::End,
        span: Span { line, column },
    });
    Ok(tokens)
}
