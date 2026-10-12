//! Explicit UTF-8 message variables; never interpret argument text as a template.
pub(crate) const MAX_PARAMETERS: usize = 8;
pub(crate) fn validate_arguments(arguments: &[String]) -> Result<(), &'static str> {
    if arguments.is_empty() || arguments.len() > MAX_PARAMETERS {
        return Err("Use between one and eight message variables");
    }
    if arguments
        .iter()
        .any(|s| s.len() > 256 || s.chars().any(|c| c.is_control() && c != '\n' && c != '\t'))
    {
        return Err("Message variable is too long or contains unsupported characters");
    }
    Ok(())
}
pub(crate) fn validate_template(text: &str, count: usize) -> Result<(), &'static str> {
    if count == 0 {
        return Ok(());
    }
    if count > MAX_PARAMETERS {
        return Err("A message supports at most eight variables");
    }
    expand(text, count, &vec!["x".into(); count]).map(|_| ())
}
pub(crate) fn expand(
    text: &str,
    count: usize,
    arguments: &[String],
) -> Result<String, &'static str> {
    if count == 0 {
        return if arguments.is_empty() {
            Ok(text.into())
        } else {
            Err("This message does not accept variables")
        };
    }
    if count > MAX_PARAMETERS || arguments.len() != count {
        return Err("Supply every declared message variable, in order");
    }
    validate_arguments(arguments)?;
    let mut chars = text.chars().peekable();
    let mut used = [false; MAX_PARAMETERS];
    let mut output = String::new();
    while let Some(c) = chars.next() {
        match c {
            '{' if chars.peek() == Some(&'{') => {
                chars.next();
                output.push('{');
            }
            '}' if chars.peek() == Some(&'}') => {
                chars.next();
                output.push('}');
            }
            '{' => {
                let index = chars.next().filter(|c| ('1'..='8').contains(c)).ok_or(
                    "Use numbered message variables such as {1}; double braces for literal braces",
                )? as usize
                    - '1' as usize;
                if chars.next() != Some('}') || index >= count {
                    return Err("Message text refers to an undeclared variable");
                }
                used[index] = true;
                output.push_str(&arguments[index]);
            }
            '}' => {
                return Err("Double braces to include a literal brace in a message with variables");
            }
            c => output.push(c),
        }
        if output.len() > 1024 {
            return Err("Completed message is too long; shorten its text or variables");
        }
    }
    if !used[..count].iter().all(|used| *used) {
        return Err("Message text must use every declared variable");
    }
    if output.is_empty() {
        return Err("Completed message must not be empty");
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unicode_and_repeated_arguments_expand_once_with_escaped_braces() {
        assert_eq!(
            expand(
                "{{Pedido}} {1}: {2}, {1}",
                2,
                &["José".into(), "{1} '東京'".into()]
            )
            .unwrap(),
            "{Pedido} José: {1} '東京', José"
        );
        assert_eq!(
            expand("old {1} {{ text", 0, &[]).unwrap(),
            "old {1} {{ text"
        );
    }
    #[test]
    fn malformed_templates_arity_and_unused_parameters_fail() {
        for text in ["{0}", "{9}", "{01}", "{2}", "{1", "}", "static"] {
            assert!(validate_template(text, 1).is_err(), "{text}");
        }
        assert!(validate_template("{1}", 2).is_err());
        assert!(expand("{1}", 1, &[]).is_err());
        assert!(expand("literal", 0, &["extra".into()]).is_err());
    }
    #[test]
    fn byte_limits_controls_and_empty_result_fail_without_truncating() {
        assert!(expand("{1}", 1, &["é".repeat(128)]).is_ok());
        assert!(expand("{1}", 1, &["é".repeat(129)]).is_err());
        assert!(expand("{1}", 1, &["bad\0".into()]).is_err());
        assert!(expand("{1}", 1, &[String::new()]).is_err());
        assert!(expand("{1}{1}{1}{1}", 1, &["x".repeat(256)]).is_ok());
        assert!(expand("{1}{1}{1}{1}!", 1, &["x".repeat(256)]).is_err());
        assert_eq!(expand("[{1}]", 1, &[String::new()]).unwrap(), "[]");
    }
}
