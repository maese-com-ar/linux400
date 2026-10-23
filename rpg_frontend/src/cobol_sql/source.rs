use crate::{
    Diagnostic, Span, fail,
    sql::scan::{self, Raw},
};
#[derive(Debug, Clone)]
pub(super) struct Token {
    pub word: String,
    pub start: usize,
    pub end: usize,
    pub at: Span,
}
#[derive(Debug, Clone)]
pub(super) struct Block {
    pub start: usize,
    pub end: usize,
    pub raw: Raw,
}
pub(super) fn scan(source: &str) -> Result<(Vec<Token>, Vec<Block>), Diagnostic> {
    if source.len() > 65536 {
        return Err(fail(Span::START, "COBOL SQL source exceeds 65536 bytes"));
    }
    if let Some(i) = source
        .bytes()
        .position(|b| !b.is_ascii() || (b < 32 && !matches!(b, b'\n' | b'\r' | b'\t')))
    {
        return Err(fail(
            scan::advance(Span::START, &source[..i]),
            "COBOL SQL profile requires ASCII source",
        ));
    }
    let b = source.as_bytes();
    let (mut i, mut at) = (0, Span::START);
    let mut tokens = vec![];
    let mut blocks = vec![];
    while i < b.len() {
        let start = i;
        let pos = at;
        if b[i].is_ascii_whitespace() {
            i += 1;
        } else if source[i..].starts_with("*>") {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
        } else if b[i] == b'\'' || b[i] == b'"' {
            let quote = b[i];
            i += 1;
            let mut closed = false;
            while i < b.len() {
                if b[i] == quote {
                    i += 1;
                    if b.get(i) == Some(&quote) {
                        i += 1;
                    } else {
                        closed = true;
                        break;
                    }
                } else {
                    if b[i] == b'\n' || b[i] == b'\r' {
                        return Err(fail(pos, "Multiline COBOL literals are unsupported"));
                    }
                    i += 1;
                }
            }
            if !closed {
                return Err(fail(pos, "Unterminated COBOL literal"));
            }
            tokens.push(Token {
                word: "<LITERAL>".into(),
                start,
                end: i,
                at: pos,
            });
        } else if b[i].is_ascii_alphanumeric() {
            i += 1;
            while b
                .get(i)
                .is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'-')
            {
                i += 1;
            }
            let word = source[start..i].to_ascii_uppercase();
            if word == "EXEC" {
                let mut sql = i;
                while b.get(sql).is_some_and(u8::is_ascii_whitespace) {
                    sql += 1;
                }
                if source
                    .get(sql..sql + 3)
                    .is_some_and(|s| s.eq_ignore_ascii_case("SQL"))
                    && !b
                        .get(sql + 3)
                        .is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'-')
                {
                    let begin = sql + 3;
                    let (raw, n) = scan::scan_cobol(
                        &source[begin..],
                        scan::advance(pos, &source[start..begin]),
                    )?;
                    i = begin + n;
                    blocks.push(Block { start, end: i, raw });
                } else {
                    return Err(fail(pos, "Only EXEC SQL is supported by this precompiler"));
                }
            } else {
                tokens.push(Token {
                    word,
                    start,
                    end: i,
                    at: pos,
                });
            }
        } else {
            i += 1;
            tokens.push(Token {
                word: source[start..i].into(),
                start,
                end: i,
                at: pos,
            });
        }
        at = scan::advance(at, &source[start..i]);
        if tokens.len() > 16384 || blocks.len() > 258 {
            return Err(fail(at, "COBOL SQL source token/statement limit exceeded"));
        }
    }
    Ok((tokens, blocks))
}
pub(super) fn sequence(tokens: &[Token], words: &[&str]) -> Option<usize> {
    tokens
        .windows(words.len())
        .position(|ts| ts.iter().zip(words).all(|(t, w)| t.word == *w))
}
