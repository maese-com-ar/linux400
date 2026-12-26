//! Small expression grammar shared by the C and COBOL scalar profiles.
//! The lexer and parser consume the whole operand. All depth is bounded.
use super::*;
use clc::ast::RelationalOperator as Relation;

#[derive(PartialEq, Debug)]
pub(super) enum Token {
    Word(String),
    Number(Value),
    Symbol(char),
    Compare(Relation),
}

pub(super) fn name(s: &str, c: bool) -> bool {
    let Some(first) = s.as_bytes().first() else {
        return false;
    };
    s.len() <= 31
        && (first.is_ascii_alphabetic() || c && *first == b'_')
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == if c { b'_' } else { b'-' })
        && !s.ends_with('-')
}
fn tokens(s: &str, c: bool) -> Result<Vec<Token>> {
    let mut s = s.trim();
    let mut result = vec![];
    while let Some(first) = s.as_bytes().first() {
        if result.len() >= 80 {
            return Err("expression exceeds 80 tokens".into());
        }
        let (token, used) = if first.is_ascii_digit() {
            let length = s
                .bytes()
                .take_while(|b| b.is_ascii_digit() || !c && *b == b'.')
                .count();
            let text = &s[..length];
            let number = if c {
                if length > 1 && *first == b'0' {
                    return Err("octal integer not available".into());
                }
                Value::integer(
                    text.parse::<i32>()
                        .map_err(|_| "expected a signed 32 bit integer")?,
                )
            } else {
                Value::number(text)?
            };
            (Token::Number(number), length)
        } else if first.is_ascii_alphabetic() || c && *first == b'_' {
            let length = s
                .bytes()
                .take_while(|b| b.is_ascii_alphanumeric() || *b == if c { b'_' } else { b'-' })
                .count();
            let word = &s[..length];
            if !name(word, c) {
                return Err("invalid variable name".into());
            }
            (Token::Word(word.into()), length)
        } else if b"()+-*/".contains(first) {
            if c && (s.starts_with("++") || s.starts_with("--")) {
                return Err("side effects inside expressions are unavailable".into());
            }
            (Token::Symbol(*first as char), 1)
        } else {
            let (op, len) = match s {
                _ if s.starts_with("<=") => (Relation::Le, 2),
                _ if s.starts_with(">=") => (Relation::Ge, 2),
                _ if c && s.starts_with("==") => (Relation::Eq, 2),
                _ if c && s.starts_with("!=") => (Relation::Ne, 2),
                _ if !c && s.starts_with("<>") => (Relation::Ne, 2),
                _ if !c && s.starts_with('=') => (Relation::Eq, 1),
                _ if s.starts_with('<') => (Relation::Lt, 1),
                _ if s.starts_with('>') => (Relation::Gt, 1),
                _ => return Err("unsupported operand or operator".into()),
            };
            (Token::Compare(op), len)
        };
        result.push(token);
        s = s[used..].trim_start();
    }
    Ok(result)
}

struct Reader<'a>(&'a [Token]);
impl Reader<'_> {
    fn expression(&mut self, min: u8, depth: u8) -> Result<Expr> {
        if depth > 20 {
            return Err("expression nesting exceeds 20".into());
        }
        let Some((token, rest)) = self.0.split_first() else {
            return Err("missing operand".into());
        };
        self.0 = rest;
        let mut left = match token {
            Token::Number(n) => Expr::Literal(n.clone()),
            Token::Word(s) => Expr::Var(s.clone()),
            Token::Symbol('(') => {
                let nested = self.expression(0, depth + 1)?;
                let [Token::Symbol(')'), rest @ ..] = self.0 else {
                    return Err("missing ')'".into());
                };
                self.0 = rest;
                nested
            }
            Token::Symbol(op @ ('+' | '-')) => {
                Expr::binary(*op, Expr::zero(), self.expression(3, depth + 1)?)
            }
            _ => return Err("expected variable or number".into()),
        };
        while let [Token::Symbol(op), rest @ ..] = self.0 {
            let rank = match op {
                '+' | '-' => 1,
                '*' | '/' => 2,
                _ => break,
            };
            if rank < min {
                break;
            }
            self.0 = rest;
            left = Expr::binary(*op, left, self.expression(rank + 1, depth + 1)?);
        }
        Ok(left)
    }
    fn finish(self) -> Result<()> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err("unparsed part of expression".into())
        }
    }
}
pub(super) fn expression(s: &str, c: bool) -> Result<Expr> {
    let values = tokens(s, c)?;
    let mut reader = Reader(&values);
    let expr = reader.expression(0, 0)?;
    reader.finish()?;
    Ok(expr)
}
pub(super) fn comparison(s: &str, c: bool) -> Result<Condition> {
    let values = tokens(s, c)?;
    let mut reader = Reader(&values);
    let left = reader.expression(0, 0)?;
    let [Token::Compare(op), rest @ ..] = reader.0 else {
        return Err("use one comparison".into());
    };
    reader.0 = rest;
    let right = reader.expression(0, 0)?;
    reader.finish()?;
    Ok(Condition::Compare(left, *op, right))
}

pub(super) fn quoted(s: &str, quote: char) -> Result<Expr> {
    let Some(literal) = s.strip_prefix(quote).and_then(|s| s.strip_suffix(quote)) else {
        return Err("expected quoted text".into());
    };
    if literal.contains([quote, '\\']) {
        return Err("escaped or adjacent literals unavailable".into());
    }
    Ok(Expr::Literal(Value::Text(literal.to_string())))
}
