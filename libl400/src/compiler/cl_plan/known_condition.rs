//! Literal i64 relations with *NOT, *AND, *OR and explicit groups.
//! Evaluate every operand while validating, including unselected alternatives.
use super::integers::KnownInts;
use crate::cl;

fn charge(remaining: &mut usize, cost: usize) -> Result<(), String> {
    *remaining = remaining
        .checked_sub(cost)
        .ok_or("CLJOB1 COND exceeds 256 units")?;
    Ok(())
}

fn relation(tokens: &[String], values: &KnownInts) -> Result<bool, String> {
    let left = values.resolve(&tokens[0])?;
    let right = values.resolve(&tokens[2])?;
    match tokens[1].to_ascii_uppercase().as_str() {
        "*EQ" | "EQ" | "=" => Ok(left == right),
        "*NE" | "NE" | "<>" => Ok(left != right),
        "*LT" | "LT" | "<" => Ok(left < right),
        "*GT" | "GT" | ">" => Ok(left > right),
        "*LE" | "LE" | "<=" => Ok(left <= right),
        "*GE" | "GE" | ">=" => Ok(left >= right),
        _ => Err("CLJOB1 COND requires EQ/NE/LT/GT/LE/GE".into()),
    }
}

struct Parser<'a, 'b> {
    tokens: &'a [String],
    at: usize,
    depth: usize,
    remaining: &'b mut usize,
    values: &'a KnownInts,
}

impl Parser<'_, '_> {
    fn take(&mut self, operator: &str) -> bool {
        if self
            .tokens
            .get(self.at)
            .is_some_and(|v| v.eq_ignore_ascii_case(operator))
        {
            self.at += 1;
            true
        } else {
            false
        }
    }

    fn expression(&mut self) -> Result<bool, String> {
        let mut value = self.conjunction()?;
        while self.take("*OR") {
            charge(self.remaining, 1)?;
            let right = self.conjunction()?;
            value |= right;
        }
        Ok(value)
    }

    fn conjunction(&mut self) -> Result<bool, String> {
        let mut value = self.unary(self.depth)?;
        while self.take("*AND") {
            charge(self.remaining, 1)?;
            let right = self.unary(self.depth)?;
            value &= right;
        }
        Ok(value)
    }

    fn unary(&mut self, depth: usize) -> Result<bool, String> {
        if depth > 32 {
            return Err("CLJOB1 COND exceeds 32 group/unary levels".into());
        }
        if self.take("*NOT") {
            charge(self.remaining, 1)?;
            return Ok(!self.unary(depth + 1)?);
        }
        if let Some(token) = self.tokens.get(self.at)
            && let Some(raw) = token.strip_prefix('(').and_then(|v| v.strip_suffix(')'))
        {
            charge(self.remaining, 1)?;
            self.at += 1;
            return parse_at(raw, depth + 1, self.remaining, self.values);
        }
        let tokens = self
            .tokens
            .get(self.at..self.at + 3)
            .ok_or("CLJOB1 COND requires integer relation integer")?;
        charge(self.remaining, 3)?;
        self.at += 3;
        relation(tokens, self.values)
    }
}

fn parse_at(
    raw: &str,
    depth: usize,
    remaining: &mut usize,
    values: &KnownInts,
) -> Result<bool, String> {
    let tokens = cl::tokenize(raw).map_err(|e| e.to_string())?;
    let mut parser = Parser {
        tokens: &tokens,
        at: 0,
        depth,
        remaining,
        values,
    };
    let value = parser.expression()?;
    if parser.at != tokens.len() {
        return Err("CLJOB1 COND has an unexpected token".into());
    }
    Ok(value)
}

pub(super) fn parse(raw: &str, values: &KnownInts) -> Result<bool, String> {
    parse_at(raw, 0, &mut 256, values)
}
