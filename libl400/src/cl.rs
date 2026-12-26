//! CL invocation syntax shared by the console, dispatcher and compiler.
//!
//! Values retain their original spelling until the consumer requests decoding.
//! This is important for nested commands and case-sensitive character literals.

use std::collections::BTreeMap;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyntaxError {
    pub offset: usize,
    pub message: String,
}

impl SyntaxError {
    fn new(offset: usize, message: impl Into<String>) -> Self {
        Self {
            offset,
            message: message.into(),
        }
    }
}

impl fmt::Display for SyntaxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CPF0006 byte={}: {}", self.offset, self.message)
    }
}

impl std::error::Error for SyntaxError {}

/// Split at unquoted whitespace outside parentheses. Offsets are UTF-8 bytes.
pub fn tokenize(input: &str) -> Result<Vec<String>, SyntaxError> {
    let mut tokens = Vec::new();
    let mut start = None;
    let mut opens = Vec::new();
    let mut quote = None;
    let mut chars = input.char_indices().peekable();
    while let Some((offset, ch)) = chars.next() {
        if ch == '\0' {
            return Err(SyntaxError::new(offset, "NUL is not allowed"));
        }
        if let Some((delimiter, _)) = quote {
            if ch == delimiter {
                if chars.peek().is_some_and(|(_, next)| *next == delimiter) {
                    chars.next();
                } else {
                    quote = None;
                }
            }
            continue;
        }
        match ch {
            '\'' | '"' => {
                start.get_or_insert(offset);
                quote = Some((ch, offset));
            }
            '(' => {
                start.get_or_insert(offset);
                opens.push(offset);
            }
            ')' => {
                if opens.pop().is_none() {
                    return Err(SyntaxError::new(offset, "unmatched closing parenthesis"));
                }
            }
            ch if ch.is_whitespace() && opens.is_empty() => {
                if let Some(begin) = start.take() {
                    tokens.push(input[begin..offset].to_string());
                }
            }
            _ => {
                start.get_or_insert(offset);
            }
        }
    }
    if let Some((_, offset)) = quote {
        return Err(SyntaxError::new(offset, "unterminated character literal"));
    }
    if let Some(offset) = opens.first() {
        return Err(SyntaxError::new(*offset, "unclosed parameter"));
    }
    if let Some(begin) = start {
        tokens.push(input[begin..].to_string());
    }
    Ok(tokens)
}

fn is_keyword(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, b'_' | b'@' | b'#' | b'$'))
        && !value.as_bytes()[0].is_ascii_digit()
}

/// Extract a whole keyword argument, accepting CL and the legacy `KEY=value` ABI.
pub fn named_argument(token: &str) -> Result<Option<(String, String)>, SyntaxError> {
    let token = token.trim();
    if token.starts_with(['\'', '"']) {
        tokenize(token)?;
        return Ok(None);
    }
    let Some(offset) = token.find(['(', '=']) else {
        tokenize(token)?;
        return Ok(None);
    };
    let key = &token[..offset];
    if !is_keyword(key) {
        return Err(SyntaxError::new(0, "invalid parameter keyword"));
    }
    if token.as_bytes()[offset] == b'=' {
        let value = token[offset + 1..].trim();
        tokenize(value)?;
        return Ok(Some((key.to_ascii_uppercase(), value.to_string())));
    }
    // Scanning the wrapped value catches extra tokens after its closing ')'.
    let wrapped = &token[offset..];
    let tokens = tokenize(wrapped)?;
    if tokens.len() != 1 || !wrapped.ends_with(')') {
        return Err(SyntaxError::new(offset, "invalid parameter value"));
    }
    let mut depth = 0usize;
    let mut quote = None;
    let mut chars = wrapped.char_indices().peekable();
    while let Some((index, ch)) = chars.next() {
        if let Some(delimiter) = quote {
            if ch == delimiter {
                if chars.peek().is_some_and(|(_, next)| *next == delimiter) {
                    chars.next();
                } else {
                    quote = None;
                }
            }
            continue;
        }
        match ch {
            '\'' | '"' => quote = Some(ch),
            '(' => depth += 1,
            ')' => {
                depth -= 1; // Balanced by tokenize above.
                if depth == 0 && index + 1 != wrapped.len() {
                    return Err(SyntaxError::new(offset + index + 1, "text after parameter"));
                }
            }
            _ => {}
        }
    }
    Ok(Some((
        key.to_ascii_uppercase(),
        wrapped[1..wrapped.len() - 1].trim().to_string(),
    )))
}

pub fn keyword_value(tokens: &[String], key: &str) -> Option<String> {
    tokens.iter().find_map(|token| {
        let (candidate, value) = named_argument(token).ok()??;
        candidate.eq_ignore_ascii_case(key).then_some(value)
    })
}

pub fn validate_arguments(tokens: &[String]) -> Result<(), SyntaxError> {
    let mut seen = std::collections::BTreeSet::new();
    for token in tokens {
        if let Some((key, _)) = named_argument(token)?
            && !seen.insert(key.clone())
        {
            return Err(SyntaxError::new(0, format!("duplicate parameter {key}")));
        }
    }
    Ok(())
}

/// STRSQL accepts a raw SQL statement or one STMT keyword. Never treat SQL
/// operators or function calls in the raw form as additional CL fields.
pub fn sql_statement(raw: &str) -> Result<String, SyntaxError> {
    let input = raw.trim();
    if !input.get(..5).is_some_and(|prefix| {
        prefix.eq_ignore_ascii_case("STMT(") || prefix.eq_ignore_ascii_case("STMT=")
    }) {
        return Ok(raw.to_owned());
    }
    if tokenize(input)?.len() != 1 {
        return Err(SyntaxError::new(
            0,
            "STRSQL accepts only one STMT parameter",
        ));
    }
    let (_, sql) =
        named_argument(input)?.ok_or_else(|| SyntaxError::new(0, "Expected STMT(statement)"))?;
    let sql = decode_value(&sql);
    if sql.trim().is_empty() {
        return Err(SyntaxError::new(0, "STMT must contain an SQL statement"));
    }
    Ok(sql)
}

/// Remove one enclosing literal and decode doubled quote delimiters.
pub fn decode_value(raw: &str) -> String {
    let raw = raw.trim();
    if raw.len() >= 2 {
        let delimiter = raw.as_bytes()[0];
        if matches!(delimiter, b'\'' | b'"') && raw.as_bytes().last() == Some(&delimiter) {
            // Only a single literal may lose its delimiters (not `'a' 'b'`).
            let mut chars = raw.char_indices().skip(1).peekable();
            while let Some((offset, ch)) = chars.next() {
                if ch == char::from(delimiter) {
                    if chars.peek().is_some_and(|(_, next)| *next == ch) {
                        chars.next();
                    } else if offset == raw.len() - 1 {
                        let doubled = format!("{ch}{ch}");
                        return raw[1..offset].replace(&doubled, &ch.to_string());
                    } else {
                        break;
                    }
                }
            }
        }
    }
    raw.to_string()
}

pub fn quote_value(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

/// Encode an internal keyword field without allowing its value to inject fields.
pub fn encode_field(key: &str, value: &str) -> String {
    format!("{}={}", key.to_ascii_uppercase(), quote_value(value))
}

/// Read CL parameters or legacy keyword fields, preserving legacy unquoted lists.
/// A bare object specification is accepted and leaves the map empty for callers
/// with a positional API. New producers must use `encode_field` for free text.
pub fn parse_fields(input: &str) -> Result<BTreeMap<String, String>, SyntaxError> {
    let tokens = tokenize(input)?;
    let mut fields = BTreeMap::new();
    let mut current: Option<(String, String, bool)> = None;
    for token in tokens {
        if let Some((key, value)) = named_argument(&token)? {
            if let Some((key, raw, _)) = current.take()
                && fields.insert(key.clone(), decode_value(&raw)).is_some()
            {
                return Err(SyntaxError::new(0, format!("duplicate parameter {key}")));
            }
            let legacy = token
                .find('=')
                .is_some_and(|eq| token.find('(').is_none_or(|op| eq < op));
            current = Some((key, value, legacy));
        } else if let Some((_, value, legacy)) = &mut current {
            if !*legacy || value.starts_with(['\'', '"']) {
                return Err(SyntaxError::new(0, "unexpected positional value"));
            }
            value.push(' ');
            value.push_str(&token);
        }
    }
    if let Some((key, raw, _)) = current
        && fields.insert(key.clone(), decode_value(&raw)).is_some()
    {
        return Err(SyntaxError::new(0, format!("duplicate parameter {key}")));
    }
    Ok(fields)
}

/// Exactly one optional LIB selector for the source browser.
pub fn pdm_library(args: &[String]) -> Result<String, SyntaxError> {
    let value = match args {
        [] => return Ok("*ALL".into()),
        [one] => match named_argument(one)? {
            Some((key, raw)) if key == "LIB" => decode_value(&raw).to_ascii_uppercase(),
            _ => return Err(SyntaxError::new(0, "Use STRPDM LIB(name)")),
        },
        _ => return Err(SyntaxError::new(0, "STRPDM accepts only LIB")),
    };
    if !matches!(value.as_str(), "*ALL" | "*CURLIB")
        && crate::object::validate_object_name(&value).is_err()
    {
        return Err(SyntaxError::new(0, "Invalid source library"));
    }
    Ok(value)
}

/// Accept the original two positional names or named FILE and MBR. Never
/// drop a third argument or treat an unknown keyword as a member.
pub fn editor_target(args: &[String]) -> Result<(String, String), SyntaxError> {
    let bad = || SyntaxError::new(0, "Use STRSEU FILE(library/file) MBR(member)");
    let [first, second] = args else {
        return Err(bad());
    };
    let (file, member) = match (named_argument(first)?, named_argument(second)?) {
        (None, None) => (decode_value(first), decode_value(second)),
        (Some((k, v)), Some((other, val))) if k == "FILE" && other == "MBR" => {
            (decode_value(&v), decode_value(&val))
        }
        (Some((k, v)), Some((other, val))) if k == "MBR" && other == "FILE" => {
            (decode_value(&val), decode_value(&v))
        }
        _ => return Err(bad()),
    };
    let file = file.to_ascii_uppercase();
    let member = member.to_ascii_uppercase();
    let (lib, name) = file.split_once('/').unwrap_or(("*CURLIB", &file));
    if !matches!(lib, "*LIBL" | "*CURLIB") && crate::object::validate_object_name(lib).is_err()
        || crate::object::validate_object_name(name).is_err()
        || crate::object::validate_object_name(&member).is_err()
    {
        return Err(bad());
    }
    Ok((file, member))
}

/// A power request can select the operation, never authorize or execute it.
/// The console requires a separate confirmation even for CONFIRM(*YES).
pub fn power_options(args: &[String]) -> Result<(&'static str, &'static str), SyntaxError> {
    validate_arguments(args)?;
    let mut option = "*CNTRLD";
    let mut confirm = "*NO";
    for argument in args {
        let (key, raw) = named_argument(argument)?
            .ok_or_else(|| SyntaxError::new(0, "Use OPTION or CONFIRM"))?;
        match (
            key.as_str(),
            decode_value(&raw).to_ascii_uppercase().as_str(),
        ) {
            ("OPTION", "*CNTRLD") => option = "*CNTRLD",
            ("OPTION", "*RESTART") => option = "*RESTART",
            ("CONFIRM", "*YES") => confirm = "*YES",
            ("CONFIRM", "*NO") => confirm = "*NO",
            _ => {
                return Err(SyntaxError::new(
                    0,
                    "Use OPTION(*CNTRLD or *RESTART) and CONFIRM(*NO or *YES)",
                ));
            }
        }
    }
    Ok((option, confirm))
}

/// Replace block comments with whitespace, preserving byte offsets and lines.
pub fn strip_comments(source: &str) -> Result<String, SyntaxError> {
    let mut output = String::with_capacity(source.len());
    let mut quote = None;
    let mut comment = None;
    let mut chars = source.char_indices().peekable();
    while let Some((offset, ch)) = chars.next() {
        if comment.is_some() {
            if ch == '*' && chars.peek().is_some_and(|(_, next)| *next == '/') {
                chars.next();
                output.push_str("  ");
                comment = None;
            } else if ch == '\n' {
                output.push('\n');
            } else {
                output.extend(std::iter::repeat_n(' ', ch.len_utf8()));
            }
        } else if let Some(delimiter) = quote {
            output.push(ch);
            if ch == delimiter {
                if chars.peek().is_some_and(|(_, next)| *next == delimiter) {
                    chars.next();
                    output.push(ch);
                } else {
                    quote = None;
                }
            }
        } else if ch == '/' && chars.peek().is_some_and(|(_, next)| *next == '*') {
            chars.next();
            output.push_str("  ");
            comment = Some(offset);
        } else {
            output.push(ch);
            if matches!(ch, '\'' | '"') {
                quote = Some(ch);
            }
        }
    }
    if let Some(offset) = comment {
        return Err(SyntaxError::new(offset, "unterminated block comment"));
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_commands_reject_ignored_or_conflicting_fields() {
        assert_eq!(pdm_library(&[]).unwrap(), "*ALL");
        assert_eq!(pdm_library(&["LIB(work)".into()]).unwrap(), "WORK");
        assert!(pdm_library(&["LIB(work)".into(), "EXTRA".into()]).is_err());
        assert_eq!(
            editor_target(&["MBR(test.clp)".into(), "FILE(app/src)".into()]).unwrap(),
            editor_target(&["APP/SRC".into(), "TEST.CLP".into()]).unwrap()
        );
        for args in [
            ["../SRC", "TEST"],
            ["SRC", "../TEST"],
            ["MBR(M)", "MBR(M)"],
            ["FILE(A)", "OTHER(M)"],
        ] {
            assert!(editor_target(&args.map(String::from)).is_err());
        }
        assert_eq!(power_options(&[]).unwrap(), ("*CNTRLD", "*NO"));
        assert_eq!(
            power_options(&["OPTION(*restart)".into(), "CONFIRM(*YES)".into()]).unwrap(),
            ("*RESTART", "*YES")
        );
        for arg in [
            "OPTION(*IMMED)",
            "CONFIRM(YES)",
            "UNKNOWN(*YES)",
            "OPTION(*RESTART) CONFIRM(*YES)",
            "YES",
        ] {
            assert!(power_options(&[arg.into()]).is_err());
        }
        assert!(power_options(&["CONFIRM(*NO)".into(), "confirm(*yes)".into()]).is_err());
    }

    #[test]
    fn strsql_accepts_sql_or_a_single_nonempty_keyword() {
        let sql = "SELECT  coalesce('D''Ángelo', 'a  b') WHERE 1=1";
        assert_eq!(sql_statement(sql).unwrap(), sql);
        for encoded in [
            format!("STMT({sql})"),
            format!("stmt({})", quote_value(sql)),
        ] {
            assert_eq!(sql_statement(&encoded).unwrap(), sql);
        }
        for bad in [
            "STMT()",
            "STMT('')",
            "STMT(a) STMT(b)",
            "STMT(a) OPT(X)",
            "STMT(a)b",
        ] {
            assert!(sql_statement(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn nested_commands_and_escaped_literals_are_preserved() {
        let tokens = tokenize("SBMJOB CMD(SNDPGMMSG MSG('D''Angelo (á)')) JOB(DEMO)").unwrap();
        assert_eq!(tokens.len(), 3);
        assert_eq!(
            keyword_value(&tokens, "cmd").unwrap(),
            "SNDPGMMSG MSG('D''Angelo (á)')"
        );
        assert_eq!(decode_value("'D''Angelo'"), "D'Angelo");
        assert_eq!(decode_value("'a' 'b'"), "'a' 'b'");
    }

    #[test]
    fn malformed_invocations_are_rejected() {
        for value in ["OBJ(X))", "OBJ(X", "TEXT('abc)", "OBJ(X)EXTRA(Y)", "A\0B"] {
            assert!(named_argument(value).is_err(), "{value:?}");
        }
        assert!(validate_arguments(&tokenize("LIB(A) lib(B)").unwrap()).is_err());
        assert!(named_argument("éééé").unwrap().is_none());
    }

    #[test]
    fn field_round_trip_does_not_reinterpret_text_as_parameters() {
        let text = "Pedido de O'Brien LIB=OTHER CONFIRM(*YES) (á)";
        let encoded = format!(
            "{} {}",
            encode_field("LIB", "MYLIB"),
            encode_field("TEXT", text)
        );
        let fields = parse_fields(&encoded).unwrap();
        assert_eq!(fields.len(), 2);
        assert_eq!(fields["TEXT"], text);
        assert_eq!(fields["LIB"], "MYLIB");
        assert!(parse_fields("LIB=A LIB=B").is_err());
        assert_eq!(
            parse_fields("LIB=ONE TWO THREE POSITION=*LAST").unwrap()["LIB"],
            "ONE TWO THREE"
        );
        assert_eq!(
            parse_fields("TEXT('a=b') LIB(MYLIB)").unwrap()["TEXT"],
            "a=b"
        );
    }

    #[test]
    fn comments_preserve_literals_and_source_locations() {
        let source = "PGM\n/* á\ncomment */\nSNDPGMMSG MSG('/* literal */')\n";
        let clean = strip_comments(source).unwrap();
        assert_eq!(clean.len(), source.len());
        assert_eq!(clean.lines().count(), source.lines().count());
        assert!(clean.contains("'/* literal */'"));
        assert!(strip_comments("PGM /* missing end").is_err());
    }
}
