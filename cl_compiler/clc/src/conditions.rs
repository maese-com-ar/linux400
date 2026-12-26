//! CL condition composition using the shared command tokenizer.
use crate::ast::{Condition, RelationalOperator, Statement, Value};

const MAX_DEPTH: usize = 32;

pub fn values(raw: &str) -> Result<Vec<Value>, String> {
    crate::parser::grouped_values(raw, "COND")
}

fn logical(value: &Value, operator: &str) -> bool {
    matches!(value,Value::Keyword(token) if token==operator)
}

struct Parser<'a> {
    values: &'a [Value],
    at: usize,
    depth: usize,
}

impl Parser<'_> {
    fn take(&mut self, token: &str) -> bool {
        if self.values.get(self.at).is_some_and(|v| logical(v, token)) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    fn expression(&mut self) -> Result<Condition, String> {
        let mut condition = self.conjunction()?;
        while self.take("*OR") {
            condition = Condition::Or(Box::new(condition), Box::new(self.conjunction()?));
        }
        Ok(condition)
    }

    fn conjunction(&mut self) -> Result<Condition, String> {
        let mut condition = self.unary(self.depth)?;
        while self.take("*AND") {
            condition = Condition::And(Box::new(condition), Box::new(self.unary(self.depth)?));
        }
        Ok(condition)
    }

    fn unary(&mut self, depth: usize) -> Result<Condition, String> {
        if depth > MAX_DEPTH {
            return Err("COND exceeds 32 group/unary levels".into());
        }
        if self.take("*NOT") {
            return Ok(Condition::Not(Box::new(self.unary(depth + 1)?)));
        }
        if let Some(Value::List(values)) = self.values.get(self.at) {
            self.at += 1;
            return parse_at(values, depth + 1);
        }
        if let Some(Value::Variable(name)) = self.values.get(self.at)
            && self
                .values
                .get(self.at + 1)
                .is_none_or(|next| logical(next, "*AND") || logical(next, "*OR"))
        {
            self.at += 1;
            return Ok(Condition::Logical(name.clone()));
        }
        let Some(values) = self.values.get(self.at..self.at + 3) else {
            return Err("COND requires: left operator right, or a parenthesized condition".into());
        };
        if matches!(values[1], Value::Variable(_) | Value::List(_)) {
            return Err(
                "COND requires a literal relational operator; dynamic operators are not supported"
                    .into(),
            );
        }
        let operator = match &values[1] {
            Value::Identifier(v) | Value::Keyword(v) | Value::StringLiteral(v) => {
                v.to_ascii_uppercase()
            }
            _ => unreachable!(),
        };
        if RelationalOperator::parse(&operator).is_none() {
            return Err(format!(
                "Unsupported relational operator {operator} in COND; expected EQ/NE/GT/LT/GE/LE or their existing aliases"
            ));
        }
        if [0, 2].iter().any(|i| {
            matches!(values[*i], Value::List(_))
                || ["*NOT", "*AND", "*OR"]
                    .iter()
                    .any(|op| logical(&values[*i], op))
        }) {
            return Err("COND comparisons require simple scalar operands".into());
        }
        self.at += 3;
        Ok(Condition::Relational {
            left: values[0].clone(),
            operator,
            right: values[2].clone(),
        })
    }
}

fn parse_at(values: &[Value], depth: usize) -> Result<Condition, String> {
    let mut parser = Parser {
        values,
        at: 0,
        depth,
    };
    let condition = parser.expression()?;
    if parser.at != values.len() {
        return Err("COND has an unexpected token; use *AND/*OR between conditions".into());
    }
    Ok(condition)
}

pub fn parse(value: &Value) -> Result<Condition, String> {
    match value {
        Value::List(values) => parse_at(values, 0),
        value => parse_at(std::slice::from_ref(value), 0),
    }
}

pub fn validate_logical_types(
    condition: &Condition,
    logical: &std::collections::BTreeSet<String>,
) -> Result<(), String> {
    match condition {
        Condition::Logical(name) if !logical.contains(name) => Err(format!(
            "Bare COND operand &{name} requires an explicit TYPE(*LGL) declaration"
        )),
        Condition::And(left, right) | Condition::Or(left, right) => {
            validate_logical_types(left, logical)?;
            validate_logical_types(right, logical)
        }
        Condition::Not(inner) => validate_logical_types(inner, logical),
        _ => Ok(()),
    }
}

pub fn has_composition(statements: &[Statement]) -> bool {
    statements.iter().any(|statement| match statement {
        Statement::If {
            condition,
            then_branch,
            else_branch,
        } => {
            !matches!(condition, Condition::Relational { .. })
                || has_composition(then_branch)
                || has_composition(else_branch)
        }
        Statement::While {
            condition, body, ..
        } => !matches!(condition, Condition::Relational { .. }) || has_composition(body),
        _ => false,
    })
}

#[cfg(test)]
mod tests {
    use crate::parser::parse_file;

    fn program(condition: &str) -> String {
        format!("PGM\nIF COND({condition}) THEN(SNDPGMMSG MSG('ok'))\nENDPGM\n")
    }

    #[test]
    fn bounded_groups_unaries_and_tokens_accept_the_boundary_and_reject_excess() {
        for (condition, valid) in [
            (format!("{}1 *EQ 1{}", "(".repeat(32), ")".repeat(32)), true),
            (
                format!("{}1 *EQ 1{}", "(".repeat(33), ")".repeat(33)),
                false,
            ),
            (format!("{}1 *EQ 1", "*NOT ".repeat(32)), true),
            (format!("{}1 *EQ 1", "*NOT ".repeat(33)), false),
            (
                format!(
                    "{}{}1 *EQ 1{}",
                    "*NOT ".repeat(16),
                    "(".repeat(16),
                    ")".repeat(16)
                ),
                true,
            ),
            (
                format!(
                    "{}{}1 *EQ 1{}",
                    "*NOT ".repeat(17),
                    "(".repeat(16),
                    ")".repeat(16)
                ),
                false,
            ),
            (vec!["1 *EQ 1"; 64].join(" *AND "), true),
            (vec!["1 *EQ 1"; 65].join(" *AND "), false),
        ] {
            assert_eq!(
                parse_file(&program(&condition)).is_ok(),
                valid,
                "{condition}"
            );
        }
    }

    #[test]
    fn invalid_composition_and_nested_unknown_symbols_are_located() {
        for condition in [
            "",
            "*NOT",
            "1 *EQ 1 *AND",
            "*OR 1 *EQ 1",
            "1 *EQ *AND",
            "1 *EQ 1 *XOR 1 *EQ 1",
            "1 *EQ 1 2 *EQ 2",
            "(1 *EQ 1) *EQ 1",
            "(1 *EQ 1) *AND (&UNKNOWN *EQ 2)",
        ] {
            let error = parse_file(&program(condition)).unwrap_err();
            assert_eq!(error.cpf(), "CPF0006");
            assert_eq!(error.line(), Some(2));
        }
    }
}
