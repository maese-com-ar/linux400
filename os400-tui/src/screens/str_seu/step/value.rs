//! Exact scalar operations for the pure editor debugger. Reject rounding,
//! missing declarations and overflow instead of guessing a result.
use super::Result;
use std::{cmp::Ordering, collections::BTreeMap};

pub(super) type Variables = BTreeMap<String, (Kind, Value)>;
const RANGE: &str = "number exceeds the local debugger range";
const SCALE: &str = "result requires rounding or truncation";
const LIMIT: u32 = 18;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Decimal {
    raw: i128,
    places: u32,
}
impl Decimal {
    fn scaled(self, places: u32) -> Result<i128> {
        if places >= self.places {
            self.raw
                .checked_mul(10i128.checked_pow(places - self.places).ok_or(RANGE)?)
                .ok_or_else(|| RANGE.into())
        } else {
            let divisor = 10i128.checked_pow(self.places - places).ok_or(RANGE)?;
            if self.raw % divisor != 0 {
                return Err(SCALE.into());
            }
            Ok(self.raw / divisor)
        }
    }
    fn align(self, other: Self) -> Result<(i128, i128, u32)> {
        let places = self.places.max(other.places);
        Ok((self.scaled(places)?, other.scaled(places)?, places))
    }
    fn calculate(self, op: char, other: Self, integer: bool) -> Result<Self> {
        let (a, b, places) = self.align(other)?;
        let (raw, mut places) = match op {
            '+' => (a.checked_add(b), places),
            '-' => (a.checked_sub(b), places),
            '*' => (self.raw.checked_mul(other.raw), self.places + other.places),
            '/' if b == 0 => return Err("division by zero".into()),
            '/' if integer => (a.checked_div(b), 0),
            '/' => {
                let mut amount = a;
                let mut scale = 0;
                while amount.checked_rem(b).ok_or(RANGE)? != 0 {
                    if scale == LIMIT {
                        return Err(SCALE.into());
                    }
                    amount = amount.checked_mul(10).ok_or(RANGE)?;
                    scale += 1;
                }
                (amount.checked_div(b), scale)
            }
            _ => return Err("unsupported operation".into()),
        };
        let mut raw = raw.ok_or(RANGE)?;
        if integer && (places != 0 || i32::try_from(raw).is_err()) {
            return Err("C int overflow".into());
        }
        while places > 0 && raw % 10 == 0 {
            raw /= 10;
            places -= 1;
        }
        if places > LIMIT {
            return Err(SCALE.into());
        }
        Ok(Self { raw, places })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Value {
    Number(Decimal),
    Text(String),
}
impl Value {
    pub(super) fn integer(n: i32) -> Self {
        Self::Number(Decimal {
            raw: n.into(),
            places: 0,
        })
    }
    pub(super) fn number(s: &str) -> Result<Self> {
        let absolute = s.strip_prefix(['-', '+']).unwrap_or(s);
        let (whole, fraction) = absolute.split_once('.').unwrap_or((absolute, ""));
        if whole.is_empty()
            || fraction.len() > LIMIT as usize
            || (fraction.is_empty() && s.contains('.'))
            || !whole
                .bytes()
                .chain(fraction.bytes())
                .all(|b| b.is_ascii_digit())
        {
            return Err("expected an exact numeric literal".into());
        }
        let magnitude = format!("{whole}{fraction}")
            .parse::<i128>()
            .map_err(|_| RANGE)?;
        Ok(Self::Number(Decimal {
            raw: if s.starts_with('-') {
                -magnitude
            } else {
                magnitude
            },
            places: fraction.len() as u32,
        }))
    }
    pub(super) fn text(&self) -> String {
        match self {
            Self::Text(v) => v.clone(),
            Self::Number(n) if n.places == 0 => n.raw.to_string(),
            Self::Number(n) => {
                let d = 10u128.pow(n.places);
                let raw = n.raw.unsigned_abs();
                format!(
                    "{}{}.{:0width$}",
                    if n.raw < 0 { "-" } else { "" },
                    raw / d,
                    raw % d,
                    width = n.places as usize
                )
            }
        }
    }
    fn numeric(&self) -> Result<Decimal> {
        match self {
            Self::Number(n) => Ok(*n),
            _ => Err("expected a numeric value".into()),
        }
    }
    fn compare(&self, rhs: &Self) -> Result<Ordering> {
        match (self, rhs) {
            (Self::Text(l), Self::Text(r)) => Ok(l.cmp(r)),
            _ => {
                let (a, b, _) = self.numeric()?.align(rhs.numeric()?)?;
                Ok(a.cmp(&b))
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Kind {
    Int(usize),
    Decimal {
        digits: u32,
        places: u32,
        signed: bool,
    },
    Logical,
    Text(usize),
}
impl Kind {
    pub(super) fn label(self) -> String {
        match self {
            Self::Int(bytes) => format!("INT({bytes})"),
            Self::Decimal {
                digits,
                places,
                signed,
            } => format!("{}DEC({digits},{places})", if signed { "" } else { "U" }),
            Self::Logical => "LGL".into(),
            Self::Text(capacity) => format!("CHAR({capacity})"),
        }
    }
    pub(super) fn coerce(self, value: Value) -> Result<Value> {
        if let Self::Text(n) = self {
            let text = value.text();
            if text.len() > n {
                return Err("character capacity exceeded".into());
            }
            return Ok(Value::Text(text));
        }
        let n = value.numeric()?;
        let (raw, places) = match self {
            Self::Decimal {
                digits,
                places,
                signed,
            } => {
                if !(1..=LIMIT).contains(&digits) || places > digits {
                    return Err(RANGE.into());
                }
                let raw = n.scaled(places)?;
                if !signed && raw < 0 || raw.unsigned_abs() >= 10u128.pow(digits) {
                    return Err("decimal overflow".into());
                }
                (raw, places)
            }
            Self::Logical => {
                let raw = n.scaled(0)?;
                if raw != 0 && raw != 1 {
                    return Err("expected logical 0 or 1".into());
                }
                (raw, 0)
            }
            Self::Int(bytes) => {
                let raw = n.scaled(0)?;
                let fits = match bytes {
                    2 => i16::try_from(raw).is_ok(),
                    4 => i32::try_from(raw).is_ok(),
                    8 => i64::try_from(raw).is_ok(),
                    _ => false,
                };
                if !fits {
                    return Err("signed integer overflow".into());
                }
                (raw, 0)
            }
            Self::Text(_) => return Err("expected a numeric type".into()),
        };
        Ok(Value::Number(Decimal { raw, places }))
    }
}

#[derive(Debug, Clone)]
pub(super) enum Expr {
    Literal(Value),
    Var(String),
    Binary(char, Box<Expr>, Box<Expr>),
    Truth(Box<Condition>),
}
impl Expr {
    pub(super) fn binary(op: char, l: Self, r: Self) -> Self {
        Self::Binary(op, Box::new(l), Box::new(r))
    }
    pub(super) fn zero() -> Self {
        Self::Literal(Value::integer(0))
    }
    pub(super) fn eval(&self, vars: &Variables, integer: bool) -> Result<Value> {
        match self {
            Self::Literal(v) => Ok(v.clone()),
            Self::Truth(c) => Ok(Value::integer(i32::from(c.test(vars, integer)?))),
            Self::Var(name) => vars
                .get(name)
                .map(|v| v.1.clone())
                .ok_or_else(|| format!("undefined {name}")),
            Self::Binary(op, l, r) => {
                let left = l.eval(vars, integer)?.numeric()?;
                let right = r.eval(vars, integer)?.numeric()?;
                Ok(Value::Number(left.calculate(*op, right, integer)?))
            }
        }
    }
}

#[derive(Debug, Clone)]
pub(super) enum Condition {
    Compare(Expr, clc::ast::RelationalOperator, Expr),
    And(Box<Condition>, Box<Condition>),
    Or(Box<Condition>, Box<Condition>),
    Not(Box<Condition>),
}
impl Condition {
    pub(super) fn test(&self, vars: &Variables, integer: bool) -> Result<bool> {
        use clc::ast::RelationalOperator::*;
        Ok(match self {
            Self::Compare(left, op, right) => {
                let ordering = left
                    .eval(vars, integer)?
                    .compare(&right.eval(vars, integer)?)?;
                match op {
                    Eq => ordering.is_eq(),
                    Ne => ordering.is_ne(),
                    Lt => ordering.is_lt(),
                    Le => ordering.is_le(),
                    Gt => ordering.is_gt(),
                    Ge => ordering.is_ge(),
                }
            }
            Self::And(l, r) => l.test(vars, integer)? && r.test(vars, integer)?,
            Self::Or(l, r) => l.test(vars, integer)? || r.test(vars, integer)?,
            Self::Not(c) => !c.test(vars, integer)?,
        })
    }
}
