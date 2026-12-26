//! Private generated-C arithmetic; no public numeric ABI is introduced.
use crate::ast::{Command, Parameter, Program, Statement, Value};
#[cfg(any(not(feature = "llvm-backend"), test))]
use crate::expressions::Expression;
#[cfg(any(not(feature = "llvm-backend"), test))]
pub(super) const C_SOURCE: &str = include_str!("arithmetic.c");

fn command_uses(command: &Command) -> bool {
    crate::logical_values::value(command).is_none() && matches!(command.name.as_str(),"DCL"|"CHGVAR") && command.parameters.iter().any(|parameter|matches!(parameter,Parameter::Named(key,Value::List(_)) if key=="VALUE" || key=="VAL"))
}
fn statements_use(statements: &[Statement]) -> bool {
    statements.iter().any(|statement| match statement {
        Statement::Command(command) => command_uses(command),
        Statement::If {
            then_branch,
            else_branch,
            ..
        } => statements_use(then_branch) || statements_use(else_branch),
        Statement::While { body, .. } => statements_use(body),
        Statement::MonMsg { exec, .. } => exec.as_ref().is_some_and(command_uses),
    })
}
pub(super) fn used(program: &Program) -> bool {
    program.commands.iter().any(command_uses) || statements_use(&program.statements)
}
#[cfg(any(not(feature = "llvm-backend"), test))]
fn emit(expression: &Expression, statements: &mut Vec<String>, next: &mut usize) -> String {
    let output = format!("l400_expression_{}", *next);
    *next += 1;
    let call = match expression {
        Expression::Leaf(value) => format!(
            "l400_cl_arithmetic_value({output}, sizeof({output}), {})",
            super::value_to_c_expr(value)
        ),
        Expression::Unary(op, inner) => {
            let operand = emit(inner, statements, next);
            format!("l400_cl_arithmetic({output}, sizeof({output}), \"0\", {operand}, '{op}')")
        }
        Expression::Binary(op, left, right) => {
            let left = emit(left, statements, next);
            let right = emit(right, statements, next);
            format!("l400_cl_arithmetic({output}, sizeof({output}), {left}, {right}, '{op}')")
        }
    };
    let prefix = format!("char {output}[1024]=\"\"; if(l400_last_cpf_code()==0) ");
    statements.push(format!("{prefix}{call};"));
    output
}
#[cfg(any(not(feature = "llvm-backend"), test))]
pub(super) fn assignment(variable: &str, value: &Value) -> String {
    let Ok(expression) = crate::expressions::parse(value) else {
        return "l400_set_status_cpf(\"CPF0006\");".into();
    };
    let mut statements = Vec::new();
    let mut next = 0;
    let result = emit(&expression, &mut statements, &mut next);
    let id = super::sanitize_c_identifier(variable);
    statements.push(format!("if(l400_last_cpf_code()==0) l400_cl_assign_typed(var_{id},sizeof(var_{id}),{result},l400_kind_{id},l400_width_{id},l400_scale_{id});"));
    format!("{{ {} }}", statements.join(" "))
}

#[cfg(test)]
mod tests {
    use crate::compiler::assignment::tests::program;

    #[test]
    fn expressions_evaluate_exactly_with_precedence_groups_and_unary_signs() {
        for (expression, expected) in [
            ("0.1 + 0.2", "0.3"),
            ("9007199254740992.03 + 0.01", "9007199254740992.04"),
            ("1 + 2 * 3", "7"),
            ("(1 + 2) * 3", "9"),
            ("- (1 + 2) * - 3", "9"),
            ("1 / 8", "0.125"),
            ("1.200 + 0", "1.2"),
            ("-0.00 + 0", "0"),
            ("1e400 * 1e-400", "1"),
            ("&A + 0.2", "1.4"),
        ] {
            let source = format!(
                "PGM\nDCL VAR(&A) TYPE(*DEC) VALUE(1.20)\nCHGVAR VAR(&A) VALUE({expression})\nSNDPGMMSG MSG('BEGIN')\nSNDPGMMSG MSG(&A)\nSNDPGMMSG MSG('END')\nENDPGM\n"
            );
            let (success, output) = program(&source, &[]);
            assert!(
                success && output.contains(&format!("BEGIN\n{expected}\nEND")),
                "{expression}: {output}"
            );
        }
    }

    #[test]
    fn failed_expression_and_destination_validation_preserve_text_and_monitor_once() {
        for expression in [
            "1 / 0",
            "1 / 3",
            "bad + 1",
            "1.234 + 0",
            "100 + 0",
            "1e1000000 + 0",
        ] {
            let source = format!(
                "PGM\nDCL VAR(&A) TYPE(*DEC) LEN(4 2) VALUE(1.20)\nCHGVAR VAR(&A) VALUE({expression})\nMONMSG MSGID(CPF0006) EXEC(SNDPGMMSG MSG('CAUGHT'))\nSNDPGMMSG MSG('BEGIN')\nSNDPGMMSG MSG(&A)\nSNDPGMMSG MSG('END')\nENDPGM\n"
            );
            let (success, output) = program(&source, &[]);
            assert!(
                success && output.contains("BEGIN\n1.20\nEND"),
                "{expression}: {output}"
            );
            assert_eq!(output.matches("CAUGHT").count(), 1, "{output}");
        }
    }

    #[test]
    fn supplied_parameter_skips_invalid_expression_default_and_absence_is_monitored() {
        let source = "PGM PARM(&A)\nDCL VAR(&A) TYPE(*DEC) LEN(4 2) VALUE(1 / 0)\nMONMSG MSGID(CPF0006) EXEC(SNDPGMMSG MSG('CAUGHT'))\nSNDPGMMSG MSG('BEGIN')\nSNDPGMMSG MSG(&A)\nSNDPGMMSG MSG('END')\nENDPGM\n";
        let (success, supplied) = program(source, &["1.20"]);
        assert!(
            success && supplied.contains("BEGIN\n1.20\nEND") && !supplied.contains("CAUGHT"),
            "{supplied}"
        );
        let (success, absent) = program(source, &[]);
        assert!(
            success && absent.contains("BEGIN\n\nEND") && absent.matches("CAUGHT").count() == 1,
            "{absent}"
        );
    }
}
