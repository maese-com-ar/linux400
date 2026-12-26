//! Traditional D and C fields feed the same typed AST as column-free statements.
//! Offsets below are zero based. Every diagnostic and token uses one-based columns.
use super::{Diagnostic, Span, Token, TokenKind, fail, fragment};

fn at(line: usize, column: usize) -> Span {
    Span { line, column }
}

fn token(line: usize, column: usize, kind: TokenKind) -> Token {
    Token {
        kind,
        span: at(line, column),
    }
}

fn blank(text: &str, line: usize, column: usize) -> Result<(), Diagnostic> {
    if let Some(i) = text.bytes().position(|b| b != b' ') {
        Err(fail(
            at(line, column + i),
            "Unsupported field, indicator or extender in fixed form",
        ))
    } else {
        Ok(())
    }
}

fn digits(text: &str, line: usize, column: usize) -> Result<Token, Diagnostic> {
    let number = text.trim_start();
    if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
        return Err(fail(
            at(line, column),
            "Expected right-aligned decimal digits",
        ));
    }
    Ok(token(
        line,
        column + text.len() - number.len(),
        TokenKind::Number(number.to_string()),
    ))
}

// The free lexer accepts comments. A traditional factor or keyword area cannot
// use one to discard an otherwise invalid suffix. Quoted slashes are data.
fn field(text: &str, line: usize, start: usize) -> Result<Vec<Token>, Diagnostic> {
    let mut quoted = false;
    for (i, b) in text.bytes().enumerate() {
        if b == b'\'' {
            quoted = !quoted;
        }
        if !quoted && text[i..].starts_with("//") {
            return Err(fail(
                at(line, start + i),
                "Unexpected comment inside a fixed field",
            ));
        }
    }
    let result = fragment(text, line, start - 1)?;
    if let Some(extra) = result.iter().find(|t| t.kind == TokenKind::Mark(";")) {
        return Err(fail(extra.span, "One statement per fixed record"));
    }
    Ok(result)
}

pub(super) fn definition(row: &str, line: usize) -> Result<Vec<Token>, Diagnostic> {
    use TokenKind::{Mark, Word};
    // The enclosing lexer already rejected non-ASCII and nonblank overflow.
    let row = format!("{row:<80}");
    if !row[23..25].eq_ignore_ascii_case("S ") {
        return Err(fail(
            at(line, 6),
            "Fixed D requires a standalone S definition in column 24",
        ));
    }
    blank(&row[21..23], line, 22)?;
    blank(&row[25..32], line, 26)?;
    blank(&row[42..43], line, 43)?;
    let names = field(&row[6..21], line, 7)?;
    if names.len() != 1 || !matches!(names[0].kind, Word(_)) {
        return Err(fail(at(line, 7), "Expected a single standalone field name"));
    }
    let len = &row[32..39];
    let scale = &row[40..42];
    let tag = match row.as_bytes()[39].to_ascii_uppercase() {
        b' ' if scale.trim().is_empty() => b'A',
        b' ' => b'P',
        kind => kind,
    };
    let mut output = vec![token(line, 6, Word("DCL-S".into()))];
    output.extend(names);
    match tag {
        b'N' => {
            if !matches!(len.trim_start(), "" | "1") {
                return Err(fail(at(line, 33), "An indicator has length one"));
            }
            blank(scale, line, 41)?;
            output.push(token(line, 40, Word("IND".into())));
        }
        b'A' | b'P' | b'I' => {
            let name = match tag {
                b'A' => "CHAR",
                b'P' => "PACKED",
                _ => "INT",
            };
            output.push(token(line, 40, Word(name.to_owned())));
            output.push(token(line, 33, Mark("(")));
            output.push(digits(len, line, 33)?);
            match tag {
                b'P' => {
                    output.push(token(line, 41, Mark(":")));
                    output.push(digits(scale, line, 41)?);
                }
                b'I' if !matches!(scale, " 0" | "00") => {
                    return Err(fail(
                        at(line, 41),
                        "Integer fields require zero decimal positions",
                    ));
                }
                b'A' => blank(scale, line, 41)?,
                _ => {}
            }
            output.push(token(line, 43, Mark(")")));
        }
        _ => {
            return Err(fail(
                at(line, 40),
                "Supported fixed D types are A, P, I and N",
            ));
        }
    }
    let keywords = field(&row[43..], line, 44)?;
    if let Some(first) = keywords.first()
        && !matches!(&first.kind, Word(name) if name == "INZ")
    {
        return Err(fail(
            first.span,
            "Fixed standalone fields support INZ with a literal",
        ));
    }
    output.extend(keywords);
    Ok(output)
}

fn operand(text: &str, line: usize, start: usize, target: bool) -> Result<Vec<Token>, Diagnostic> {
    use TokenKind::{Mark, Number, Text, Word};
    if text.starts_with(' ') {
        return Err(fail(
            at(line, start),
            "Expected a left-aligned fixed operand",
        ));
    }
    if !target
        && matches!(
            text.trim_end().to_ascii_uppercase().as_str(),
            "*ZERO" | "*ZEROS"
        )
    {
        return Ok(vec![token(line, start, Number("0".into()))]);
    }
    let tokens = field(text, line, start)?;
    let kinds: Vec<_> = tokens.iter().map(|t| &t.kind).collect();
    let valid = match kinds.as_slice() {
        [Word(_)] | [Word(_), Mark("."), Word(_)] => true,
        [Number(_) | Text(_)] | [Mark("+" | "-"), Number(_)] => !target,
        [Mark("*"), Word(word)] => !target && matches!(word.as_str(), "ON" | "OFF"),
        _ => false,
    };
    if !valid {
        return Err(fail(at(line, start), "Expected one fixed-form operand"));
    }
    Ok(tokens)
}

fn comparison(op: &str) -> Option<(&'static str, &'static str)> {
    for prefix in ["IF", "DOW", "DOU"] {
        if let Some(suffix) = op.strip_prefix(prefix) {
            let mark = match suffix {
                "EQ" => "=",
                "NE" => "<>",
                "LT" => "<",
                "LE" => "<=",
                "GT" => ">",
                "GE" => ">=",
                _ => return None,
            };
            return Some((prefix, mark));
        }
    }
    None
}

pub(super) fn calculation(
    row: &str,
    line: usize,
    op: &str,
) -> Result<Option<Vec<Token>>, Diagnostic> {
    use TokenKind::{Mark, Word};
    let mark = |symbol| token(line, 26, Mark(symbol));
    let row = format!("{row:<80}");
    let first = &row[11..25];
    let mut result;
    if let Some((block, operator)) = comparison(op) {
        blank(&row[49..], line, 50)?;
        result = vec![token(line, 26, Word(block.to_owned()))];
        result.extend(operand(first, line, 12, false)?);
        result.push(mark(operator));
    } else {
        let (operator, compound) = match op {
            "ADD" | "Z-ADD" => ("+", "+="),
            "SUB" | "Z-SUB" => ("-", "-="),
            "MULT" => ("*", "*="),
            _ => return Ok(None),
        };
        blank(&row[63..], line, 64)?;
        result = operand(&row[49..63], line, 50, true)?;
        if op.starts_with("Z-") {
            blank(first, line, 12)?;
            // Unary sign also forces the existing numeric type check.
            result.extend([mark("="), mark(operator)]);
        } else if first.trim().is_empty() {
            result.push(mark(compound));
        } else {
            result.push(mark("="));
            result.extend(operand(first, line, 12, false)?);
            result.push(mark(operator));
        }
    }
    result.extend(operand(&row[35..49], line, 36, false)?);
    Ok(Some(result))
}
