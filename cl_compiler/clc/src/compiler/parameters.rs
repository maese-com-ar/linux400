//! Existing text-argument binding: supplied values survive DCL initialization.
use super::*;

#[cfg(any(not(feature = "llvm-backend"), test))]
pub(super) fn index(ast: &crate::ast::Program, variable: &str) -> usize {
    ast.parameters
        .iter()
        .position(|p| sanitize_c_identifier(p) == variable)
        .map_or(0, |position| position + 1)
}

pub(super) fn validate(ast: &crate::ast::Program) -> Result<(), String> {
    let programs: Vec<_> = ast.commands.iter().filter(|c| c.name == "PGM").collect();
    if programs.len() > 1 {
        return Err("Multiple PGM declarations have ambiguous parameter bindings".into());
    }
    if let Some(program) = programs.first() {
        if program.parameters.len() > 1
            || program
                .parameters
                .iter()
                .any(|p| !matches!(p, Parameter::Named(k, _) if k == "PARM"))
        {
            return Err("PGM accepts one optional PARM list of distinct variables".into());
        }
        if let Some(value) = named_param(program, "PARM") {
            let values = match value {
                Value::List(values) => values.as_slice(),
                _ => std::slice::from_ref(value),
            };
            if values
                .iter()
                .any(|v| !matches!(v, Value::Variable(name) if !name.is_empty()))
            {
                return Err("PGM PARM entries must be variables, without ignored literals".into());
            }
        }
    }
    let mut names = BTreeSet::new();
    for name in &ast.parameters {
        let identifier = sanitize_c_identifier(name);
        if !names.insert(identifier.clone()) {
            return Err("PGM PARM variables must have distinct storage identifiers".into());
        }
        let declarations: Vec<_> = ast.commands.iter().filter(|c| c.name == "DCL" && matches!(named_param(c,"VAR"),Some(Value::Variable(v)) if sanitize_c_identifier(v)==identifier)).collect();
        if declarations.len() > 1 {
            return Err(format!("PGM parameter &{name} has multiple declarations"));
        }
        if let Some(declaration) = declarations.first() {
            if !matches!(named_param(declaration,"VAR"),Some(Value::Variable(v)) if v.eq_ignore_ascii_case(name))
            {
                return Err(format!("PGM parameter &{name} aliases another declaration"));
            }
            let mut keys = BTreeSet::new();
            if declaration
                .parameters
                .iter()
                .any(|p| !matches!(p, Parameter::Named(k, _) if keys.insert(k)))
            {
                return Err(format!(
                    "PGM parameter &{name} requires unique declaration keywords"
                ));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compiler::assignment::tests::program;

    #[test]
    fn supplied_parameters_survive_numeric_and_explicit_initializers() {
        for (declaration, argument, expected) in [
            ("TYPE(*DEC)", "9007199254740992.03", "9007199254740992.03"),
            (
                "TYPE(*DEC) LEN(18 2) VALUE(99)",
                "-9007199254740992.03",
                "-9007199254740992.03",
            ),
            ("TYPE(*CHAR) VALUE('fallback')", "supplied", "'supplied'"),
            ("TYPE(*CHAR) VALUE('fallback')", "", "''"),
            ("TYPE(*INT) VALUE(9)", "7", "7"),
        ] {
            let source = format!(
                "PGM PARM(&A)\nDCL VAR(&A) {declaration}\nIF COND(&A *NE {expected}) THEN(SNDPGMMSG MSG('LOST_ARGUMENT') MSGTYPE(*ESCAPE))\nCHGVAR VAR(&A) VALUE(5)\nSNDPGMMSG MSG(&A)\nENDPGM\n"
            );
            let (success, text) = program(&source, &[argument]);
            assert!(
                success && !text.contains("LOST_ARGUMENT") && text.contains('5'),
                "{text}"
            );
        }
        let source = "PGM PARM(&A)\nDCL VAR(&A) TYPE(*CHAR) VALUE('fallback')\nDCL VAR(&COPY) TYPE(*CHAR) VALUE(&A)\nIF COND(&COPY *NE 'incoming') THEN(SNDPGMMSG MSG('LOST_COPY') MSGTYPE(*ESCAPE))\nENDPGM\n";
        assert!(program(source, &["incoming"]).0);
    }

    #[test]
    fn absent_defaults_and_explicit_empty_arguments_remain_distinct() {
        let source = "PGM PARM(&A &B)\nDCL VAR(&A) TYPE(*DEC)\nDCL VAR(&B) TYPE(*CHAR) VALUE('fallback')\nDCL VAR(&LOCAL) TYPE(*CHAR) VALUE('local')\nIF COND(&A *NE 0) THEN(SNDPGMMSG MSG('BAD_ZERO') MSGTYPE(*ESCAPE))\nIF COND(&B *NE 'fallback') THEN(SNDPGMMSG MSG('BAD_FALLBACK') MSGTYPE(*ESCAPE))\nIF COND(&LOCAL *NE 'local') THEN(SNDPGMMSG MSG('BAD_LOCAL') MSGTYPE(*ESCAPE))\nENDPGM\n";
        assert!(program(source, &[]).0);
        assert!(program(source, &["0"]).0);
        let source = source.replace("&B *NE 'fallback'", "&B *NE ''");
        assert!(program(&source, &["0", ""]).0);
        let (success, text) = program(&source, &["", ""]);
        assert!(
            !success && text.contains("RETURN:CPF0006") && !text.contains("BAD_ZERO"),
            "{text}"
        );
    }

    #[test]
    fn ambiguous_parameter_signatures_are_rejected() {
        for source in [
            "PGM PARM(&A &A)",
            "PGM PARM(&A-B &A_B)",
            "PGM PARM(&A 'literal' &B)",
            "PGM PARM('literal')",
            "PGM PARM(&A) PARM(&B)",
            "PGM PARM(&A)\nPGM PARM(&B)",
            "PGM PARM(&A)\nDCL VAR(&A) TYPE(*CHAR)\nDCL VAR(&A) TYPE(*DEC)",
            "PGM PARM(&A-B)\nDCL VAR(&A_B) TYPE(*CHAR)",
            "PGM PARM(&A)\nDCL VAR(&A) TYPE(*CHAR) TYPE(*DEC)",
        ] {
            match parse_file(source) {
                Ok(ast) => assert!(validate(&ast).is_err(), "{source}"),
                Err(error) => assert_eq!(error.cpf(), "CPF0006"),
            }
        }
        for source in [
            "PGM",
            "PGM PARM()",
            "PGM PARM(&A &B)\nDCL VAR(&A) TYPE(*DEC)",
        ] {
            assert!(validate(&parse_file(source).unwrap()).is_ok(), "{source}");
        }
    }
}
