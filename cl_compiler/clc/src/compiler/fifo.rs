//! Explicit encoded FIFO projection; CL variables remain character/numeric text.
use super::*;
use std::collections::BTreeMap;

pub(super) fn projection(command: &crate::ast::Command) -> bool {
    command.name == "RCVDTAQ"
        && named_param(command, "KEYHEX").is_none()
        && named_param(command, "KEYVAR").is_none()
        && (named_param(command, "HEXVAR").is_some() || named_param(command, "LENVAR").is_some())
}
fn literal(value: &Value) -> Option<String> {
    (!matches!(value, Value::Variable(_) | Value::List(_))).then(|| value_to_string(value))
}
fn targets(command: &crate::ast::Command) -> Result<(String, String), String> {
    let invalid = "RCVDTAQ HEXVAR/LENVAR require distinct outputs, RCVFMT(*HEX), literal WAIT(0..30), and unique FIFO keywords";
    let (Some(Value::Variable(hex)), Some(Value::Variable(length))) = (
        named_param(command, "HEXVAR"),
        named_param(command, "LENVAR"),
    ) else {
        return Err(invalid.into());
    };
    let hex = sanitize_c_identifier(hex);
    let length = sanitize_c_identifier(length);
    let mut seen = BTreeSet::new();
    let valid = command.parameters.iter().all(|p| {
        let Parameter::Named(key,value) = p else {return false};
        seen.insert(key.as_str()) && ["DTAQ","LIB","OBJID","RCVFMT","WAIT","MAXLEN","HEXVAR","LENVAR"].contains(&key.as_str())
            && (matches!(key.as_str(),"HEXVAR"|"LENVAR") || !matches!(value,Value::Variable(v) if [hex.as_str(),length.as_str()].contains(&sanitize_c_identifier(v).as_str())))
            && !matches!(value,Value::List(_))
    }) && seen.contains("DTAQ") && hex != length
        && named_param(command,"RCVFMT").and_then(literal).as_deref() == Some("*HEX")
        && named_param(command,"WAIT").is_none_or(|v| literal(v).and_then(|s|s.parse::<i32>().ok()).is_some_and(|n|(0..=30).contains(&n)));
    if !valid {
        return Err(invalid.into());
    }
    Ok((hex, length))
}
fn declaration<'a>(
    ast: &'a crate::ast::Program,
    target: &str,
) -> Result<&'a crate::ast::Command, String> {
    let declarations: Vec<_> = ast.commands.iter().filter(|c| c.name=="DCL" && matches!(named_param(c,"VAR"),Some(Value::Variable(v)) if sanitize_c_identifier(v)==target)).collect();
    if declarations.len() != 1
        || ast
            .parameters
            .iter()
            .any(|v| sanitize_c_identifier(v) == target)
    {
        return Err(format!(
            "FIFO output &{target} requires one local DCL, not a program parameter"
        ));
    }
    Ok(declarations[0])
}
pub(super) fn destinations(ast: &crate::ast::Program) -> Result<BTreeMap<String, usize>, String> {
    let mut result = BTreeMap::new();
    for command in ast.commands.iter().filter(|c| projection(c)) {
        let (hex, length) = targets(command)?;
        let hd = declaration(ast, &hex)?;
        let ld = declaration(ast, &length)?;
        if named_param(hd, "TYPE").and_then(literal).as_deref() != Some("*CHAR")
            || named_param(ld, "TYPE").and_then(literal).as_deref() != Some("*DEC")
        {
            return Err("FIFO HEXVAR requires *CHAR; LENVAR requires *DEC numeric text".into());
        }
        let capacity = named_param(hd, "LEN")
            .and_then(literal)
            .and_then(|n| n.parse::<usize>().ok())
            .filter(|n| (1..=2000).contains(n))
            .ok_or("HEXVAR requires literal DCL LEN(1..2000)")?;
        if named_param(ld, "LEN")
            .and_then(literal)
            .and_then(|n| n.parse::<usize>().ok())
            .is_none_or(|n| !(4..=18).contains(&n))
        {
            return Err("LENVAR requires literal integer DCL LEN(4..18); no decimal places".into());
        }
        if let Some(max) = named_param(command, "MAXLEN")
            && literal(max)
                .and_then(|n| n.parse::<usize>().ok())
                .is_none_or(|n| n > capacity / 2)
        {
            return Err("MAXLEN must be a literal 0..floor(HEXVAR length/2); no truncation".into());
        }
        result.insert(hex, capacity);
    }
    Ok(result)
}

#[cfg(any(not(feature = "llvm-backend"), test))]
pub(super) fn call(command: &crate::ast::Command) -> String {
    let Ok((hex, length)) = targets(command) else {
        return "l400_set_status_cpf(\"CPF0006\");".into();
    };
    let max = named_param(command, "MAXLEN")
        .and_then(literal)
        .and_then(|n| n.parse::<usize>().ok())
        .map(|n| escape_c_string(&n.to_string()))
        .unwrap_or_else(|| "fifo_limit".into());
    let mut keys = Vec::new();
    let mut values = Vec::new();
    for parameter in &command.parameters {
        if let Parameter::Named(key, value) = parameter
            && !["HEXVAR", "LENVAR", "MAXLEN"].contains(&key.as_str())
        {
            keys.push(escape_c_string(key));
            values.push(value_to_c_expr(value));
        }
    }
    keys.push("\"MAXLEN\"".into());
    values.push(max);
    format!(
        r#"{{
        memset(var_{hex},' ',sizeof(var_{hex})-1); var_{hex}[sizeof(var_{hex})-1]=0;
        snprintf(var_{length},sizeof(var_{length}),"-1");
        char fifo_limit[16]; snprintf(fifo_limit,sizeof(fifo_limit),"%zu",(sizeof(var_{hex})-1)/2);
        if(!l400_runtime_configured()) {{ l400_set_status_cpf("CPF9898"); }} else {{
            const char *fifo_values[]={{{values}}};
            l400_command_keywords_silent("RCVDTAQ",{count},(const char*[]){{{keys}}},fifo_values);
            if(l400_last_cpf_code()==0) {{
                unsigned int fifo_used=0; char fifo_hex[sizeof(var_{hex})],fifo_length[16],fifo_max[16];
                int fifo_valid=l400_result_cstring(0,0,4,(unsigned char*)fifo_hex,sizeof(fifo_hex),&fifo_used)==0
                    && l400_result_cstring(0,0,3,(unsigned char*)fifo_length,sizeof(fifo_length),&fifo_used)==0
                    && l400_result_cstring(0,0,5,(unsigned char*)fifo_max,sizeof(fifo_max),&fifo_used)==0;
                if(fifo_valid) {{
                    fifo_valid=*fifo_length && strspn(fifo_length,"0123456789")==strlen(fifo_length)
                        && strcmp(fifo_max,fifo_values[{max_index}])==0;
                    if(fifo_valid) {{
                        unsigned long fifo_size=strtoul(fifo_length,NULL,10);
                        unsigned long fifo_cap=strtoul(fifo_max,NULL,10);
                        fifo_valid=fifo_size<=fifo_cap && fifo_size<=(sizeof(var_{hex})-1)/2
                            && strlen(fifo_hex)==2*fifo_size
                            && strspn(fifo_hex,"0123456789abcdefABCDEF")==strlen(fifo_hex);
                        if(fifo_valid) {{
                            memcpy(var_{hex},fifo_hex,2*fifo_size);
                            snprintf(var_{length},sizeof(var_{length}),"%lu",fifo_size);
                        }}
                    }}
                }}
                if(!fifo_valid) {{ l400_set_status_cpf("CPF0006"); }}
            }}
        }}
    }}"#,
        values = values.join(","),
        count = keys.len(),
        keys = keys.join(","),
        max_index = keys.len() - 1
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn source(call: &str) -> String {
        format!(
            "PGM\nDCL VAR(&HEX) TYPE(*CHAR) LEN(2000)\nDCL VAR(&N) TYPE(*DEC) LEN(5)\n{call}\nENDPGM"
        )
    }
    #[test]
    fn destinations_are_bounded_and_receipt_is_validated_before_assignment() {
        let ast = parse_file(&source(
            "RCVDTAQ DTAQ(QGPL/Q) RCVFMT(*HEX) HEXVAR(&HEX) LENVAR(&N)",
        ))
        .unwrap();
        assert_eq!(destinations(&ast).unwrap()["HEX"], 2000);
        let code = generate_c_backend("fifo.clp", &ast);
        assert!(code.contains("char var_HEX[2001]"));
        assert!(code.contains("fifo_limit"));
        assert!(code.contains("CPF9898"));
        assert!(code.contains("strlen(fifo_hex)==2*fifo_size"));
        assert_eq!(
            code.matches("l400_command_keywords_silent(\"RCVDTAQ\"")
                .count(),
            1
        );
        assert!(code.contains("\"-1\""));
    }
    #[test]
    fn binary_wait_is_literal_bounded_and_forwarded_without_replay() {
        for wait in ["0", "1", "30"] {
            let ast = parse_file(&source(&format!(
                "RCVDTAQ DTAQ(QGPL/Q) RCVFMT(*HEX) HEXVAR(&HEX) LENVAR(&N) WAIT({wait})"
            )))
            .unwrap();
            assert!(destinations(&ast).is_ok());
            let generated = generate_c_backend("wait.clp", &ast);
            assert_eq!(
                generated
                    .matches("l400_command_keywords_silent(\"RCVDTAQ\"")
                    .count(),
                1
            );
        }
        for wait in ["-1", "31", "&N", "*NOMAX"] {
            let ast = parse_file(&source(&format!(
                "RCVDTAQ DTAQ(QGPL/Q) RCVFMT(*HEX) HEXVAR(&HEX) LENVAR(&N) WAIT({wait})"
            )))
            .unwrap();
            assert!(destinations(&ast).is_err());
        }
    }
    #[test]
    fn invalid_projection_never_compiles() {
        for call in [
            "RCVDTAQ DTAQ(QGPL/Q) RCVFMT(*HEX) HEXVAR(&HEX)",
            "RCVDTAQ DTAQ(QGPL/Q) RCVFMT(*HEX) HEXVAR(&HEX) LENVAR(&HEX)",
            "RCVDTAQ DTAQ(&HEX) RCVFMT(*HEX) HEXVAR(&HEX) LENVAR(&N)",
            "RCVDTAQ DTAQ(QGPL/Q) RCVFMT(*HEX) HEXVAR(&HEX) LENVAR(&N) MAXLEN(1001)",
            "RCVDTAQ DTAQ(QGPL/Q) RCVFMT(*HEX) HEXVAR(&HEX) LENVAR(&N) MAXLEN(&N)",
            "RCVDTAQ DTAQ(QGPL/Q) RCVFMT(*HEX) HEXVAR(&HEX) LENVAR(&N) WAIT(31)",
            "RCVDTAQ DTAQ(QGPL/Q) RCVFMT(*HEX) HEXVAR(&HEX) LENVAR(&N) PEEK(*NO)",
            "RCVDTAQ DTAQ(QGPL/Q) HEXVAR(&HEX) LENVAR(&N)",
            "RCVDTAQ DTAQ(QGPL/Q) RCVFMT(*HEX) HEXVAR(&HEX) LENVAR(&N) HEXVAR(&HEX)",
        ] {
            if let Ok(ast) = parse_file(&source(call)) {
                assert!(destinations(&ast).is_err(), "{call}");
            }
        }
        for from_to in [
            ("TYPE(*CHAR) LEN(2000)", "TYPE(*DEC) LEN(2000)"),
            ("TYPE(*DEC) LEN(5)", "TYPE(*CHAR) LEN(5)"),
            ("LEN(2000)", "LEN(2001)"),
            ("LEN(5)", "LEN(3)"),
            ("PGM\n", "PGM PARM(&HEX)\n"),
        ] {
            let text = source("RCVDTAQ DTAQ(QGPL/Q) RCVFMT(*HEX) HEXVAR(&HEX) LENVAR(&N)")
                .replace(from_to.0, from_to.1);
            match parse_file(&text) {
                Ok(ast) => assert!(destinations(&ast).is_err()),
                Err(error) => assert_eq!(error.cpf(), "CPF0006"),
            }
        }
    }
}
