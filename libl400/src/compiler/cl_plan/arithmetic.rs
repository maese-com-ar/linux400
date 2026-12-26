//! Exact known integer +, -, * only, with checked signed-32 intermediates.
//! Wider/fractional arithmetic and runtime conversion errors remain unsupported.
use crate::cl;

fn checked(value: Option<i64>) -> Result<i64, String> {
    value
        .filter(|v| i32::try_from(*v).is_ok())
        .ok_or_else(|| "CLJOB1 arithmetic intermediate must fit signed INT4".into())
}

fn charge(remaining: &mut usize) -> Result<(), String> {
    *remaining = remaining
        .checked_sub(1)
        .ok_or("CLJOB1 VALUE exceeds 256 units")?;
    Ok(())
}

struct Parser<'a, 'b, F> {
    tokens: &'a [String],
    at: usize,
    depth: usize,
    remaining: &'b mut usize,
    resolve: &'b F,
}

impl<F: Fn(&str) -> Result<i64, String>> Parser<'_, '_, F> {
    fn take(&mut self, operator: &str) -> bool {
        if self.tokens.get(self.at).is_some_and(|v| v == operator) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    fn expression(&mut self) -> Result<i64, String> {
        let mut left = self.term()?;
        loop {
            let add = self.take("+");
            if !add && !self.take("-") {
                return Ok(left);
            }
            charge(self.remaining)?;
            let right = self.term()?;
            left = checked(if add {
                left.checked_add(right)
            } else {
                left.checked_sub(right)
            })?;
        }
    }

    fn term(&mut self) -> Result<i64, String> {
        let mut left = self.unary(self.depth)?;
        while self.take("*") {
            charge(self.remaining)?;
            let right = self.unary(self.depth)?;
            left = checked(left.checked_mul(right))?;
        }
        Ok(left)
    }

    fn unary(&mut self, depth: usize) -> Result<i64, String> {
        if depth > 32 {
            return Err("CLJOB1 VALUE exceeds 32 group/unary levels".into());
        }
        if self.take("+") {
            charge(self.remaining)?;
            return self.unary(depth + 1);
        }
        if self.take("-") {
            charge(self.remaining)?;
            return checked(self.unary(depth + 1)?.checked_neg());
        }
        let token = self
            .tokens
            .get(self.at)
            .ok_or("CLJOB1 VALUE is incomplete")?;
        self.at += 1;
        charge(self.remaining)?;
        if let Some(raw) = token.strip_prefix('(').and_then(|v| v.strip_suffix(')')) {
            parse_at(raw, depth + 1, self.remaining, self.resolve)
        } else {
            checked(Some((self.resolve)(token)?))
        }
    }
}

fn parse_at<F: Fn(&str) -> Result<i64, String>>(
    raw: &str,
    depth: usize,
    remaining: &mut usize,
    resolve: &F,
) -> Result<i64, String> {
    let tokens = cl::tokenize(raw).map_err(|e| e.to_string())?;
    let mut parser = Parser {
        tokens: &tokens,
        at: 0,
        depth,
        remaining,
        resolve,
    };
    let value = parser.expression()?;
    if parser.at != tokens.len() {
        return Err("Unsupported or unexpected CLJOB1 VALUE operator/token".into());
    }
    Ok(value)
}

pub(super) fn evaluate<F: Fn(&str) -> Result<i64, String>>(
    raw: &str,
    resolve: F,
) -> Result<i64, String> {
    parse_at(raw, 0, &mut 256, &resolve)
}
