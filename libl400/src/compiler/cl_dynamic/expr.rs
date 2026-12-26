use super::{ExecuteError, Fault, Frame, Width, group, name, tokens};
use std::collections::BTreeMap;
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Integer,
    Logical,
}
#[derive(Clone, Copy)]
enum Operator {
    Add,
    Sub,
    Mul,
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
    And,
    Or,
}
impl Operator {
    fn parse(raw: &str) -> Option<(Self, u8)> {
        Some(match raw.to_ascii_uppercase().as_str() {
            "*OR" => (Self::Or, 1),
            "*AND" => (Self::And, 2),
            "*EQ" | "EQ" | "=" => (Self::Eq, 4),
            "*NE" | "NE" | "<>" => (Self::Ne, 4),
            "*LT" | "LT" | "<" => (Self::Lt, 4),
            "*GT" | "GT" | ">" => (Self::Gt, 4),
            "*LE" | "LE" | "<=" => (Self::Le, 4),
            "*GE" | "GE" | ">=" => (Self::Ge, 4),
            "+" => (Self::Add, 5),
            "-" => (Self::Sub, 5),
            "*" => (Self::Mul, 6),
            _ => return None,
        })
    }
}
#[derive(Clone, Copy)]
enum Unary {
    Plus,
    Minus,
    Not,
}
enum Node {
    Integer(i64),
    Variable(String),
    Unary(Unary, Box<Expr>),
    Binary(Operator, Box<Expr>, Box<Expr>),
}
pub(super) struct Expr {
    node: Node,
    kind: Kind,
}
pub(super) enum Value {
    Integer(i64),
    Logical(bool),
}
impl Value {
    pub(super) fn integer(self) -> Result<i64, Fault> {
        if let Self::Integer(v) = self {
            Ok(v)
        } else {
            Err(Fault::TypeMismatch)
        }
    }
    pub(super) fn logical(self) -> Result<bool, Fault> {
        if let Self::Logical(v) = self {
            Ok(v)
        } else {
            Err(Fault::TypeMismatch)
        }
    }
}
fn checked(value: Option<i64>) -> Result<Value, Fault> {
    value
        .filter(|v| i32::try_from(*v).is_ok())
        .map(Value::Integer)
        .ok_or(Fault::Overflow)
}
fn charge(remaining: &mut usize) -> Result<(), Fault> {
    *remaining = remaining.checked_sub(1).ok_or(Fault::Capacity)?;
    Ok(())
}
struct Parser<'a, 'b> {
    values: &'a [String],
    at: usize,
    depth: usize,
    left: &'b mut usize,
    symbols: &'a BTreeMap<String, Width>,
    target: Option<Width>,
}
impl Parser<'_, '_> {
    fn expression(&mut self, min: u8) -> Result<Expr, Fault> {
        let mut left = self.atom()?;
        while let Some((operator, precedence)) =
            self.values.get(self.at).and_then(|v| Operator::parse(v))
        {
            if precedence < min {
                break;
            }
            if self.target.is_none()
                && matches!(operator, Operator::Add | Operator::Sub | Operator::Mul)
            {
                return Err(Fault::Unsupported);
            }
            self.at += 1;
            charge(self.left)?;
            let right = self.expression(precedence + 1)?;
            let kind = match operator {
                Operator::And | Operator::Or => {
                    if left.kind != Kind::Logical || right.kind != Kind::Logical {
                        return Err(Fault::TypeMismatch);
                    }
                    Kind::Logical
                }
                Operator::Add | Operator::Sub | Operator::Mul => {
                    if left.kind != Kind::Integer || right.kind != Kind::Integer {
                        return Err(Fault::TypeMismatch);
                    }
                    Kind::Integer
                }
                _ => {
                    if left.kind != Kind::Integer || right.kind != Kind::Integer {
                        return Err(Fault::TypeMismatch);
                    }
                    Kind::Logical
                }
            };
            left = Expr {
                node: Node::Binary(operator, Box::new(left), Box::new(right)),
                kind,
            };
        }
        Ok(left)
    }
    fn atom(&mut self) -> Result<Expr, Fault> {
        if self.depth > 32 {
            return Err(Fault::Depth);
        }
        let raw = self.values.get(self.at).ok_or(Fault::Unsupported)?;
        self.at += 1;
        charge(self.left)?;
        let unary = match raw.to_ascii_uppercase().as_str() {
            "+" => Some((Unary::Plus, 7, Kind::Integer)),
            "-" => Some((Unary::Minus, 7, Kind::Integer)),
            "*NOT" => Some((Unary::Not, 3, Kind::Logical)),
            _ => None,
        };
        if let Some((operator, precedence, kind)) = unary {
            if self.target.is_none() && !matches!(operator, Unary::Not) {
                return Err(Fault::Unsupported);
            }
            self.depth += 1;
            let inner = self.expression(precedence);
            self.depth -= 1;
            let inner = inner?;
            if inner.kind != kind {
                return Err(Fault::TypeMismatch);
            }
            return Ok(Expr {
                node: Node::Unary(operator, Box::new(inner)),
                kind,
            });
        }
        if raw.starts_with('(') {
            return parse_at(
                group(raw)?,
                self.depth + 1,
                self.left,
                self.symbols,
                self.target,
            );
        }
        if raw.starts_with('&') {
            let key = name(raw)?;
            let width = self.symbols.get(&key).ok_or(Fault::UnknownVariable)?;
            if self
                .target
                .is_some_and(|target| width.bytes() > target.bytes())
            {
                return Err(Fault::Unsupported);
            }
            Ok(Expr {
                node: Node::Variable(format!("&{key}")),
                kind: Kind::Integer,
            })
        } else {
            let value = raw.parse::<i64>().map_err(|_| Fault::Unsupported)?;
            if i32::try_from(value).is_err() {
                return Err(Fault::Overflow);
            }
            Ok(Expr {
                node: Node::Integer(value),
                kind: Kind::Integer,
            })
        }
    }
}
fn parse_at(
    raw: &str,
    depth: usize,
    left: &mut usize,
    symbols: &BTreeMap<String, Width>,
    target: Option<Width>,
) -> Result<Expr, Fault> {
    let values = tokens(raw)?;
    let mut parser = Parser {
        values: &values,
        at: 0,
        depth,
        left,
        symbols,
        target,
    };
    let value = parser.expression(1)?;
    if parser.at != values.len() {
        return Err(Fault::Unsupported);
    }
    Ok(value)
}
impl Expr {
    pub(super) fn parse(
        raw: &str,
        kind: Kind,
        symbols: &BTreeMap<String, Width>,
        target: Option<Width>,
    ) -> Result<Self, Fault> {
        let value = parse_at(raw, 0, &mut 256, symbols, target)?;
        if value.kind != kind {
            return Err(Fault::TypeMismatch);
        }
        Ok(value)
    }
    pub(super) fn evaluate<E, F: FnMut() -> Result<(), ExecuteError<E>>>(
        &self,
        frame: &Frame<'_>,
        check: &mut F,
    ) -> Result<Value, ExecuteError<E>> {
        check()?;
        let result = match &self.node {
            Node::Integer(v) => Ok(Value::Integer(*v)),
            Node::Variable(v) => frame.read(v).map(Value::Integer),
            Node::Unary(operator, inner) => {
                let value = inner.evaluate(frame, check)?;
                match operator {
                    Unary::Plus => value.integer().and_then(|v| checked(Some(v))),
                    Unary::Minus => value.integer().and_then(|v| checked(v.checked_neg())),
                    Unary::Not => value.logical().map(|v| Value::Logical(!v)),
                }
            }
            Node::Binary(operator, left, right) => {
                let left = left.evaluate(frame, check)?;
                let right = right.evaluate(frame, check)?;
                match operator {
                    Operator::And | Operator::Or => left.logical().and_then(|a| {
                        right.logical().map(|b| {
                            Value::Logical(if matches!(operator, Operator::And) {
                                a && b
                            } else {
                                a || b
                            })
                        })
                    }),
                    _ => left.integer().and_then(|a| {
                        right.integer().and_then(|b| match operator {
                            Operator::Add => checked(a.checked_add(b)),
                            Operator::Sub => checked(a.checked_sub(b)),
                            Operator::Mul => checked(a.checked_mul(b)),
                            Operator::Eq => Ok(Value::Logical(a == b)),
                            Operator::Ne => Ok(Value::Logical(a != b)),
                            Operator::Lt => Ok(Value::Logical(a < b)),
                            Operator::Gt => Ok(Value::Logical(a > b)),
                            Operator::Le => Ok(Value::Logical(a <= b)),
                            Operator::Ge => Ok(Value::Logical(a >= b)),
                            _ => Err(Fault::TypeMismatch),
                        })
                    }),
                }
            }
        };
        result.map_err(ExecuteError::Local)
    }
}
