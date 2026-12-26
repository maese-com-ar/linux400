//! Console adapters for the runtime CL syntax contract.

pub use l400::cl::keyword_value as extract_command_arg;

/// For inspection/prompt rendering only; execution must use `checked_command`.
pub fn tokenize_cl_command(command: &str) -> Vec<String> {
    l400::cl::tokenize(command).unwrap_or_default()
}

pub fn checked_command(command: &str) -> Result<Vec<String>, l400::cl::SyntaxError> {
    let tokens = l400::cl::tokenize(command)?;
    if let Some(name) = tokens.first()
        && name.eq_ignore_ascii_case("STRSQL")
        && tokens.len() > 1
    {
        // Preserve whitespace and SQL operators, including spaces inside
        // dollar-quoted text. STMT is validated at the service boundary.
        return Ok(vec![
            name.clone(),
            command.trim()[name.len()..].trim_start().to_owned(),
        ]);
    }
    l400::cl::validate_arguments(tokens.get(1..).unwrap_or_default())?;
    Ok(tokens)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simple_command_tokenizes() {
        let tokens = tokenize_cl_command("WRKOBJ");
        assert_eq!(tokens, vec!["WRKOBJ"]);
    }

    #[test]
    fn keyword_values_are_preserved() {
        let tokens = tokenize_cl_command("CHGOBJD OBJ(QGPL/DEMO) TEXT('Demo object')");
        assert_eq!(
            tokens,
            vec![
                "CHGOBJD".to_string(),
                "OBJ(QGPL/DEMO)".to_string(),
                "TEXT('Demo object')".to_string()
            ]
        );
    }

    #[test]
    fn extract_arg_finds_keyword() {
        let tokens = tokenize_cl_command("DSPOBJD OBJ(QGPL/TEST)");
        assert_eq!(
            extract_command_arg(&tokens[1..], "OBJ").as_deref(),
            Some("QGPL/TEST")
        );
    }

    #[test]
    fn extract_arg_returns_none_for_missing_key() {
        let tokens = tokenize_cl_command("WRKOBJ");
        assert_eq!(extract_command_arg(&tokens, "OBJ"), None);
    }

    #[test]
    fn nested_parens_are_preserved() {
        let tokens = tokenize_cl_command("SBMJOB CMD(CALL PGM(HELLO)) JOB(TEST)");
        assert_eq!(tokens.len(), 3);
        assert_eq!(tokens[1], "CMD(CALL PGM(HELLO))");
    }
}
