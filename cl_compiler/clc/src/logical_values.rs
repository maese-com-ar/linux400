//! Explicit logical VALUE expressions share COND's bounded grammar.
use crate::ast::{Command, Condition, Parameter, Program, RelationalOperator, Statement, Value};

pub fn candidate(value: &Value) -> bool {
    let Value::List(values) = value else {
        return false;
    };
    values.iter().any(|v| {
        matches!(v,Value::Keyword(op) if ["*NOT","*AND","*OR"].contains(&op.as_str()))
            || candidate(v)
    }) || values.get(1).is_some_and(|v| {
        matches!(v,Value::Identifier(op)|Value::Keyword(op)|Value::StringLiteral(op) if RelationalOperator::parse(op).is_some())
    })
}
pub fn value(command: &Command) -> Option<&Value> {
    if !matches!(command.name.as_str(), "DCL" | "CHGVAR") {
        return None;
    }
    command.parameters.iter().find_map(|p| match p {
        Parameter::Named(key, value)
            if ["VALUE", "VAL"].contains(&key.as_str()) && candidate(value) =>
        {
            Some(value)
        }
        _ => None,
    })
}
pub fn parse(value: &Value) -> Result<Condition, String> {
    crate::conditions::parse(value).map_err(|e| format!("Logical VALUE: {e}"))
}
pub fn used(program: &Program) -> bool {
    fn statements_use(statements: &[Statement]) -> bool {
        statements.iter().any(|s| match s {
            Statement::Command(c) => value(c).is_some(),
            Statement::If {
                then_branch,
                else_branch,
                ..
            } => statements_use(then_branch) || statements_use(else_branch),
            Statement::While { body, .. } => statements_use(body),
            Statement::MonMsg { exec, .. } => exec.as_ref().is_some_and(|c| value(c).is_some()),
        })
    }
    program.commands.iter().any(|c| value(c).is_some()) || statements_use(&program.statements)
}

#[cfg(test)]
mod tests {
    use crate::parser::parse_file;
    #[test]
    fn logical_values_require_a_typed_logical_target_and_bare_operands() {
        let source = "PGM\nDCL VAR(&F) TYPE(*LGL) VALUE(1)\nDCL VAR(&G) TYPE(*LGL) VALUE(0)\nCHGVAR VAR(&F) VALUE(&F *AND *NOT &G)\nENDPGM\n";
        assert!(parse_file(source).is_ok());
        for changed in [
            source.replace("TYPE(*LGL) VALUE(1)", "TYPE(*CHAR) LEN(1) VALUE(1)"),
            source.replace("TYPE(*LGL) VALUE(0)", "TYPE(*INT) LEN(2) VALUE(0)"),
            source.replace("*AND", "*XOR"),
            source.replace("*NOT &G", "*NOT &MISSING"),
        ] {
            let e = parse_file(&changed).unwrap_err();
            assert_eq!((e.cpf(), e.line()), ("CPF0006", Some(4)), "{e}");
        }
        // Quoted text containing operator spellings remains ordinary text.
        assert!(
            parse_file("PGM\nDCL VAR(&A) TYPE(*CHAR) LEN(32) VALUE('x *AND y')\nENDPGM").is_ok()
        );
    }
    #[test]
    fn logical_value_depth_tokens_operators_and_scalar_arithmetic_stay_separate() {
        for (value, accepted) in [
            (format!("{}1 *EQ 1{}", "(".repeat(32), ")".repeat(32)), true),
            (
                format!("{}1 *EQ 1{}", "(".repeat(33), ")".repeat(33)),
                false,
            ),
            (format!("{}1 *EQ 1", "*NOT ".repeat(32)), true),
            (format!("{}1 *EQ 1", "*NOT ".repeat(33)), false),
            (vec!["1 *EQ 1"; 64].join(" *AND "), true),
            (vec!["1 *EQ 1"; 65].join(" *AND "), false),
            ("1 + 0".into(), true),
            ("1 *EQ".into(), false),
            ("1 *EQ 1 *OR".into(), false),
            ("(1 + 2) *EQ 3".into(), false),
        ] {
            let source = format!("PGM\nDCL VAR(&F) TYPE(*LGL) VALUE({value})\nENDPGM");
            assert_eq!(parse_file(&source).is_ok(), accepted, "{value}");
        }
    }
}
