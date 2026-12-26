use crate::{Diagnostic, Span, fail};
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Kind {
    Word(String),
    Colon,
    Comma,
    Dot,
    Left,
    Right,
    Other,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Token {
    pub kind: Kind,
    pub start: usize,
    pub end: usize,
    pub at: Span,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Raw {
    pub text: String,
    pub tokens: Vec<Token>,
    pub at: Span,
}
pub(crate) fn advance(mut at: Span, text: &str) -> Span {
    for b in text.bytes() {
        if b == b'\n' {
            at.line += 1;
            at.column = 1;
        } else {
            at.column += 1;
        }
    }
    at
}
/// Scan one SQL statement, ending only at a semicolon outside quotes/comments.
pub(crate) fn scan(source: &str, at: Span) -> Result<(Raw, usize), Diagnostic> {
    scan_terminated(source, at, false)
}
pub(crate) fn scan_cobol(source: &str, at: Span) -> Result<(Raw, usize), Diagnostic> {
    scan_terminated(source, at, true)
}
fn scan_terminated(source: &str, at: Span, cobol: bool) -> Result<(Raw, usize), Diagnostic> {
    if let Some(bad) = source
        .bytes()
        .position(|b| !b.is_ascii() || (b < 32 && !b.is_ascii_whitespace()))
    {
        return Err(fail(
            advance(at, &source[..bad]),
            "Embedded SQL requires ASCII source without control bytes",
        ));
    }
    let bytes = source.as_bytes();
    let mut i = 0;
    let mut here = at;
    let mut tokens = vec![];
    // Comments separate SQL tokens just like whitespace. Track that boundary
    // rather than inspecting the final byte of a skipped block comment.
    let mut separated = true;
    while i < bytes.len() {
        let start = i;
        let pos = here;
        let b = bytes[i];
        let end_exec = cobol
            && source
                .get(i..i + 8)
                .is_some_and(|s| s.eq_ignore_ascii_case("END-EXEC"))
            && separated
            && !bytes
                .get(i + 8)
                .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'-' || *b == b'_');
        if cobol && b == b';' {
            return Err(fail(
                pos,
                "COBOL SQL uses END-EXEC; multiple SQL statements/semicolons are unsupported",
            ));
        }
        if end_exec || (!cobol && b == b';') {
            return Ok((
                Raw {
                    text: source[..i].into(),
                    tokens,
                    at,
                },
                i + if end_exec { 8 } else { 1 },
            ));
        }
        if b.is_ascii_whitespace() {
            i += 1;
            here = advance(here, &source[start..i]);
            separated = true;
            continue;
        }
        if source[i..].starts_with("--") {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            here = advance(here, &source[start..i]);
            separated = true;
            continue;
        }
        if source[i..].starts_with("/*") {
            i += 2;
            let mut depth = 1;
            while i < bytes.len() && depth > 0 {
                if source[i..].starts_with("/*") {
                    depth += 1;
                    i += 2;
                    if depth > 32 {
                        return Err(fail(pos, "SQL comment nesting exceeds 32"));
                    }
                } else if source[i..].starts_with("*/") {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            if depth != 0 {
                return Err(fail(pos, "Unterminated SQL comment"));
            }
            here = advance(here, &source[start..i]);
            separated = true;
            continue;
        }
        let escape = (b == b'E' || b == b'e') && bytes.get(i + 1) == Some(&b'\'');
        if (b == b'U' || b == b'u')
            && bytes.get(i + 1) == Some(&b'&')
            && matches!(bytes.get(i + 2), Some(b'\'' | b'"'))
        {
            return Err(fail(
                pos,
                "Unicode SQL quote prefixes are outside this ASCII profile",
            ));
        }
        let kind = if b == b'\'' || b == b'"' || escape {
            if escape {
                i += 1;
            }
            let quote = bytes[i];
            i += 1;
            let mut closed = false;
            while i < bytes.len() {
                if escape && bytes[i] == b'\\' {
                    i += 1;
                    if i < bytes.len() {
                        i += 1;
                    }
                    continue;
                }
                if bytes[i] == quote {
                    i += 1;
                    if bytes.get(i) == Some(&quote) {
                        i += 1;
                    } else {
                        closed = true;
                        break;
                    }
                } else {
                    i += 1;
                }
            }
            if !closed {
                return Err(fail(pos, "Unterminated SQL quote"));
            }
            Kind::Other
        } else if b == b'$' {
            if bytes.get(i + 1).is_some_and(u8::is_ascii_digit) {
                return Err(fail(pos, "Use host variables, not raw $n parameters"));
            }
            let mut end = i + 1;
            if bytes
                .get(end)
                .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_')
            {
                end += 1;
                while bytes
                    .get(end)
                    .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
                {
                    end += 1;
                }
            }
            if bytes.get(end) != Some(&b'$') {
                return Err(fail(pos, "Unsupported SQL dollar token"));
            }
            let delimiter = &source[i..=end];
            let content = end + 1;
            let close = source[content..]
                .find(delimiter)
                .ok_or_else(|| fail(pos, "Unterminated SQL dollar quote"))?;
            i = content + close + delimiter.len();
            Kind::Other
        } else if b.is_ascii_alphabetic() || b == b'_' {
            i += 1;
            while bytes
                .get(i)
                .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'$')
            {
                i += 1;
            }
            Kind::Word(source[start..i].to_ascii_uppercase())
        } else if source[i..].starts_with("::") {
            i += 2;
            Kind::Other
        } else {
            i += 1;
            match b {
                b':' => Kind::Colon,
                b',' => Kind::Comma,
                b'.' => Kind::Dot,
                b'(' => Kind::Left,
                b')' => Kind::Right,
                _ => Kind::Other,
            }
        };
        tokens.push(Token {
            kind,
            start,
            end: i,
            at: pos,
        });
        if tokens.len() > 8192 {
            return Err(fail(pos, "SQL statement exceeds 8192 tokens"));
        }
        here = advance(here, &source[start..i]);
        separated = false;
    }
    Err(fail(
        here,
        if cobol {
            "EXEC SQL requires END-EXEC"
        } else {
            "EXEC SQL requires a terminating semicolon"
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cobol_terminator_consumes_exact_comment_separated_statement() {
        let source = "select 1/* outer END-EXEC /* nested */ tail */EnD-ExEc. next";
        let (raw, used) = scan_cobol(source, Span { line: 3, column: 9 }).unwrap();
        assert_eq!(raw.text, "select 1/* outer END-EXEC /* nested */ tail */");
        assert_eq!(&source[used..], ". next");
        assert_eq!(raw.tokens.len(), 2);
        assert_eq!(raw.tokens[0].at, Span { line: 3, column: 9 });
        assert_eq!(
            raw.tokens[1].at,
            Span {
                line: 3,
                column: 16
            }
        );
        let (raw, used) = scan_cobol(
            "select 1-- END-EXEC
END-EXEC",
            Span::START,
        )
        .unwrap();
        assert_eq!(
            raw.text,
            "select 1-- END-EXEC
"
        );
        assert_eq!(used, "select 1-- END-EXEC\nEND-EXEC".len());
    }

    #[test]
    fn cobol_terminator_is_not_a_substring_or_quoted_comment_content() {
        for source in [
            "select 1END-EXEC",
            "select 1 END-EXECUTE",
            "select 1 END-EXEC_1",
            "select 1 END-EXEC-NO",
            "select 'END-EXEC'",
            "select 1/*END-EXEC*/",
            "select 1-- END-EXEC",
        ] {
            assert!(scan_cobol(source, Span::START).is_err(), "{source}");
        }
        let (raw, used) = scan("select 1/* ; */; tail", Span::START).unwrap();
        assert_eq!(raw.text, "select 1/* ; */");
        assert_eq!(&"select 1/* ; */; tail"[used..], " tail");
    }
}
