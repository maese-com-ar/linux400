//! Assignment arithmetic grammar. Command tokenization remains shared with CL.
use crate::ast::Value;

#[derive(Debug, Clone)]
pub enum Expression {
    Leaf(Value),
    Unary(char, Box<Expression>),
    Binary(char, Box<Expression>, Box<Expression>),
}

fn operator(value: &Value) -> Option<char> {
    match value {
        Value::Identifier(v) | Value::Keyword(v) if ["+", "-", "*", "/"].contains(&v.as_str()) => {
            v.chars().next()
        }
        _ => None,
    }
}

struct Parser<'a> {
    values: &'a [Value],
    at: usize,
    depth: usize,
}
impl Parser<'_> {
    fn binary(&mut self, product: bool) -> Result<Expression, String> {
        let mut expression = if product {
            self.unary(self.depth)?
        } else {
            self.binary(true)?
        };
        while let Some(op) = self.values.get(self.at).and_then(operator) {
            if (product && !['*', '/'].contains(&op)) || (!product && !['+', '-'].contains(&op)) {
                break;
            }
            self.at += 1;
            let right = if product {
                self.unary(self.depth)?
            } else {
                self.binary(true)?
            };
            expression = Expression::Binary(op, Box::new(expression), Box::new(right));
        }
        Ok(expression)
    }
    fn unary(&mut self, depth: usize) -> Result<Expression, String> {
        if depth > 32 {
            return Err("VALUE exceeds 32 group/unary levels".into());
        }
        let Some(value) = self.values.get(self.at) else {
            return Err("VALUE arithmetic requires an operand".into());
        };
        self.at += 1;
        if let Some(op) = operator(value) {
            if ['+', '-'].contains(&op) {
                return Ok(Expression::Unary(op, Box::new(self.unary(depth + 1)?)));
            }
            return Err("VALUE arithmetic requires an operand before * or /".into());
        }
        match value {
            Value::List(values) => parse_at(values, depth + 1),
            Value::Keyword(_) => Err("Unsupported keyword in VALUE arithmetic".into()),
            Value::Identifier(v) if v.contains(['(', ')']) => {
                Err("Functions are not implemented in VALUE arithmetic".into())
            }
            _ => Ok(Expression::Leaf(value.clone())),
        }
    }
}
fn parse_at(values: &[Value], depth: usize) -> Result<Expression, String> {
    let mut parser = Parser {
        values,
        at: 0,
        depth,
    };
    let expression = parser.binary(false)?;
    if parser.at != values.len() {
        return Err("Unsupported VALUE arithmetic operator or extra operand".into());
    }
    Ok(expression)
}
pub fn parse(value: &Value) -> Result<Expression, String> {
    match value {
        Value::List(values) => parse_at(values, 0),
        value => Ok(Expression::Leaf(value.clone())),
    }
}

#[cfg(test)]
mod tests {
    use crate::parser::parse_file;
    #[test]
    fn arithmetic_groups_limits_symbols_and_operators_are_located_before_generation() {
        for expression in [
            "1 ** 2",
            "1 +",
            "(1 + 2) 3",
            "1 / * 2",
            "(MAX(1)) + 2",
            "(&MISSING + 1)",
            "*NOT 1",
            "1 *AND 2",
        ] {
            let error = parse_file(&format!(
                "PGM\nDCL VAR(&A) TYPE(*DEC) VALUE(0)\nCHGVAR VAR(&A) VALUE({expression})\nENDPGM\n"
            ))
            .unwrap_err();
            assert_eq!((error.cpf(), error.line()), ("CPF0006", Some(3)), "{error}");
        }
        for (expression, valid) in [
            (format!("{}1{}", "(".repeat(32), ")".repeat(32)), true),
            (format!("{}1{}", "(".repeat(33), ")".repeat(33)), false),
            (format!("{}1", "- ".repeat(32)), true),
            (format!("{}1", "- ".repeat(33)), false),
            (vec!["1"; 128].join(" + "), true),
            (vec!["1"; 129].join(" + "), false),
        ] {
            assert_eq!(
                parse_file(&format!(
                    "PGM\nDCL VAR(&A) TYPE(*DEC) VALUE({expression})\nENDPGM\n"
                ))
                .is_ok(),
                valid,
                "{expression}"
            );
        }
    }
}
