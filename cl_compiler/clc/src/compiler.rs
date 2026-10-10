use crate::ast::{Parameter, Value};
use crate::parser::parse_file;
use std::collections::BTreeSet;
use std::fs;

pub struct Compiler;

fn escape_c_string(input: &str) -> String {
    format!("{input:?}")
}

fn value_to_string(value: &crate::ast::Value) -> String {
    match value {
        crate::ast::Value::StringLiteral(value)
        | crate::ast::Value::Keyword(value)
        | crate::ast::Value::Identifier(value)
        | crate::ast::Value::Variable(value) => value.clone(),
        crate::ast::Value::List(values) => values
            .iter()
            .map(value_to_string)
            .collect::<Vec<_>>()
            .join(" "),
    }
}

fn value_to_c_expr(value: &crate::ast::Value) -> String {
    match value {
        crate::ast::Value::Variable(value) => format!("var_{}", sanitize_c_identifier(value)),
        crate::ast::Value::List(values) => escape_c_string(
            &values
                .iter()
                .map(value_to_string)
                .collect::<Vec<_>>()
                .join(" "),
        ),
        _ => escape_c_string(&value_to_string(value)),
    }
}

fn value_is_numeric(value: &crate::ast::Value, numeric_variables: &BTreeSet<String>) -> bool {
    match value {
        crate::ast::Value::StringLiteral(value)
        | crate::ast::Value::Keyword(value)
        | crate::ast::Value::Identifier(value) => value.parse::<f64>().is_ok(),
        crate::ast::Value::Variable(value) => {
            numeric_variables.contains(&sanitize_c_identifier(value))
        }
        crate::ast::Value::List(_) => false,
    }
}

fn named_param<'a>(command: &'a crate::ast::Command, key: &str) -> Option<&'a crate::ast::Value> {
    for p in &command.parameters {
        if let crate::ast::Parameter::Named(k, v) = p
            && k.eq_ignore_ascii_case(key)
        {
            return Some(v);
        }
    }
    None
}

fn positional(command: &crate::ast::Command, index: usize) -> Option<String> {
    command
        .parameters
        .iter()
        .filter_map(|parameter| match parameter {
            crate::ast::Parameter::Positional(value) => Some(value_to_string(value)),
            crate::ast::Parameter::Named(_, _) => None,
        })
        .nth(index)
}

fn sanitize_c_identifier(input: &str) -> String {
    let mut output = String::new();
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            output.push(ch.to_ascii_uppercase());
        } else {
            output.push('_');
        }
    }
    if output.is_empty() {
        "VAR".to_string()
    } else {
        output
    }
}

fn first_value(command: &crate::ast::Command, key: &str, fallback: &str) -> crate::ast::Value {
    named_param(command, key)
        .cloned()
        .or_else(|| {
            command
                .parameters
                .iter()
                .find_map(|parameter| match parameter {
                    crate::ast::Parameter::Positional(value) => Some(value.clone()),
                    crate::ast::Parameter::Named(_, _) => None,
                })
        })
        .unwrap_or_else(|| crate::ast::Value::Identifier(fallback.to_string()))
}

fn generate_assignment(variable: &str, value: &crate::ast::Value) -> String {
    format!(
        "snprintf(var_{}, sizeof(var_{}), \"%s\", {});",
        sanitize_c_identifier(variable),
        sanitize_c_identifier(variable),
        value_to_c_expr(value)
    )
}

fn value_to_cl_source(value: &crate::ast::Value) -> String {
    match value {
        crate::ast::Value::StringLiteral(value) => l400::cl::quote_value(value),
        crate::ast::Value::Variable(value) => format!("&{value}"),
        crate::ast::Value::List(values) => values
            .iter()
            .map(value_to_cl_source)
            .collect::<Vec<_>>()
            .join(" "),
        _ => value_to_string(value),
    }
}

fn command_parameter_to_spec(parameter: &crate::ast::Parameter) -> String {
    match parameter {
        crate::ast::Parameter::Positional(value) => value_to_cl_source(value),
        crate::ast::Parameter::Named(key, value) => {
            format!("{}({})", key, value_to_cl_source(value))
        }
    }
}

fn command_parameter_to_equals_spec(parameter: &crate::ast::Parameter) -> String {
    match parameter {
        crate::ast::Parameter::Positional(value) => value_to_string(value),
        crate::ast::Parameter::Named(key, value) => {
            l400::cl::encode_field(key, &value_to_string(value))
        }
    }
}

fn command_to_equals_spec(command: &crate::ast::Command) -> String {
    command
        .parameters
        .iter()
        .map(command_parameter_to_equals_spec)
        .collect::<Vec<_>>()
        .join(" ")
}

fn shell_quote_arg(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn command_to_shell_spec(command: &crate::ast::Command) -> String {
    command
        .parameters
        .iter()
        .map(command_parameter_to_spec)
        .map(|parameter| shell_quote_arg(&parameter))
        .collect::<Vec<_>>()
        .join(" ")
}

fn runtime_command_call(command: &crate::ast::Command) -> String {
    let mut keys = Vec::new();
    let mut values = Vec::new();
    for parameter in &command.parameters {
        match parameter {
            crate::ast::Parameter::Named(key, value) => {
                keys.push(escape_c_string(key));
                values.push(value_to_c_expr(value));
            }
            crate::ast::Parameter::Positional(_) => return "l400_set_status_cpf(\"CPF0006\"); l400_sndpgmmsg(\"Keyword parameters required by runtime service\");".into(),
        }
    }
    if keys.is_empty() {
        format!(
            "l400_command_keywords({}, 0, NULL, NULL);",
            escape_c_string(&command.name)
        )
    } else {
        format!(
            "l400_command_keywords({}, {}, (const char*[]){{{}}}, (const char*[]){{{}}});",
            escape_c_string(&command.name),
            keys.len(),
            keys.join(","),
            values.join(",")
        )
    }
}

fn inquiry_call(command: &crate::ast::Command) -> String {
    let (allowed, required, outputs): (&[&str], &[&str], &[(&str, u32)]) =
        match command.name.as_str() {
            "SNDPGMMSG"
                if named_param(command, "MSGF").is_some()
                    || named_param(command, "MSGID").is_some() =>
            {
                (
                    &["MSGF", "MSGID", "TOMSGQ", "KEY", "KEYVAR"],
                    &["MSGF", "MSGID", "TOMSGQ", "KEY"],
                    &[("KEYVAR", 0)],
                )
            }
            "SNDPGMMSG" => (
                &["MSG", "MSGTYPE", "TOMSGQ", "KEY", "KEYVAR"],
                &["MSG", "MSGTYPE", "TOMSGQ", "KEY"],
                &[("KEYVAR", 0)],
            ),
            "RTVDTAARA" => (
                &["DTAARA", "POS", "LEN", "CLVAR"],
                &["DTAARA", "CLVAR"],
                &[("CLVAR", 4)],
            ),
            "L400WAITMSG" => (
                &["MSGQ", "MSGKEY", "WAIT", "RPY", "STATE"],
                &["MSGQ", "MSGKEY", "RPY", "STATE"],
                &[("RPY", 2), ("STATE", 1)],
            ),
            _ => return runtime_command_call(command),
        };
    let mut seen = BTreeSet::new();
    let mut variables = BTreeSet::new();
    let inputs: BTreeSet<_> = command
        .parameters
        .iter()
        .filter_map(|parameter| match parameter {
            Parameter::Named(key, Value::Variable(var))
                if !outputs.iter().any(|(name, _)| *name == key) =>
            {
                Some(sanitize_c_identifier(var))
            }
            _ => None,
        })
        .collect();
    let valid = command.parameters.iter().all(|parameter| {
        let Parameter::Named(key, value) = parameter else {
            return false;
        };
        if !seen.insert(key.as_str()) || !allowed.contains(&key.as_str()) {
            return false;
        }
        if outputs.iter().any(|(name, _)| *name == key) {
            matches!(value, Value::Variable(var) if variables.insert(sanitize_c_identifier(var)))
        } else {
            true
        }
    }) && required.iter().all(|name| seen.contains(name))
        && variables.is_disjoint(&inputs);
    if !valid {
        return "l400_set_status_cpf(\"CPF0006\"); l400_sndpgmmsg(\"This inquiry form is not implemented: required keywords and distinct output variables must be supplied\");".into();
    }
    let mut forwarded = command.clone();
    forwarded.parameters.retain(
        |p| !matches!(p,Parameter::Named(key,_) if outputs.iter().any(|(name,_)|*name==key)),
    );
    let mut code = String::from("{ ");
    for (name, _) in outputs {
        if let Some(Value::Variable(var)) = named_param(command, name) {
            code.push_str(&format!("var_{}[0]=0; ", sanitize_c_identifier(var)));
        }
    }
    code.push_str(&runtime_command_call(&forwarded).replacen(
        "l400_command_keywords(",
        "l400_command_keywords_silent(",
        1,
    ));
    for (name, column) in outputs {
        if let Some(Value::Variable(var)) = named_param(command, name) {
            let var = sanitize_c_identifier(var);
            code.push_str(&format!(" if(l400_last_cpf_code()==0) {{ unsigned int length=0; if(l400_result_cstring(0,0,{column},(unsigned char*)var_{var},sizeof(var_{var}),&length)!=0) {{ var_{var}[0]=0; l400_set_status_cpf(\"CPF0006\"); }} }}"));
        }
    }
    if command.name == "RTVDTAARA"
        && let Some(Value::Variable(var)) = named_param(command, "CLVAR")
    {
        let var = sanitize_c_identifier(var);
        code.push_str(&format!(" if(l400_last_cpf_code()==0) {{ size_t used=strlen(var_{var}); memset(var_{var}+used,' ',sizeof(var_{var})-1-used); var_{var}[sizeof(var_{var})-1]=0; }}"));
    }
    code.push_str(" }");
    code
}

fn generate_command_call(command: &crate::ast::Command) -> String {
    match command.name.as_str() {
        "PGM" | "ENDPGM" => String::new(),
        "DCL" => {
            let Some(crate::ast::Value::Variable(var)) = named_param(command, "VAR") else {
                return "l400_sndpgmmsg(\"[clc] DCL requiere VAR(&NOMBRE)\");".to_string();
            };
            named_param(command, "VALUE")
                .map(|value| generate_assignment(var, value))
                .unwrap_or_else(|| {
                    if named_param(command, "TYPE")
                        .map(value_to_string)
                        .is_some_and(|value| value.contains("*DEC") || value.contains("*INT"))
                    {
                        generate_assignment(var, &crate::ast::Value::StringLiteral("0".to_string()))
                    } else {
                        format!("/* DCL &{} */", sanitize_c_identifier(var))
                    }
                })
        }
        "CHGVAR" => {
            let Some(crate::ast::Value::Variable(var)) = named_param(command, "VAR") else {
                return "l400_sndpgmmsg(\"[clc] CHGVAR requiere VAR(&NOMBRE)\");".to_string();
            };
            let value = named_param(command, "VALUE")
                .or_else(|| named_param(command, "VAL"))
                .cloned()
                .unwrap_or_else(|| crate::ast::Value::StringLiteral(String::new()));
            generate_assignment(var, &value)
        }

        "SNDPGMMSG" => {
            if named_param(command, "MSGF").is_some()
                || named_param(command, "MSGID").is_some()
                || named_param(command, "TOMSGQ").is_some()
                || matches!(named_param(command,"MSGTYPE"),Some(Value::Keyword(kind)|Value::StringLiteral(kind)) if kind.eq_ignore_ascii_case("*INQ"))
            {
                return inquiry_call(command);
            }
            if let [Parameter::Positional(message)] = command.parameters.as_slice() {
                return format!("l400_sndpgmmsg({});", value_to_c_expr(message));
            }
            let mut seen = std::collections::BTreeSet::new();
            let supported = command.parameters.iter().all(|parameter| {
                let Parameter::Named(key, value) = parameter else { return false; };
                seen.insert(key.as_str()) && match key.as_str() {
                    "MSG" => true,
                    "MSGTYPE" => matches!(value, Value::Keyword(kind) | Value::StringLiteral(kind) if kind.eq_ignore_ascii_case("*INFO")),
                    _ => false,
                }
            }) && seen.contains("MSG");
            if !supported {
                return "l400_set_status_cpf(\"CPF0006\"); l400_sndpgmmsg(\"SNDPGMMSG supports MSG and literal MSGTYPE(*INFO); inquiry/escape routing is not implemented\");".into();
            }
            let msg = first_value(command, "MSG", "SNDPGMMSG sin mensaje");
            format!("l400_sndpgmmsg({});", value_to_c_expr(&msg))
        }

        // --- Gestión de sistema ---
        "WRKSYSSTS" => "l400_wrksyssts();".to_string(),
        "WRKACTJOB" => "l400_wrkactjob();".to_string(),
        "WRKSYSVAL" => "l400_wrksysval();".to_string(),
        "DSPLOG" => "l400_dsplog();".to_string(),
        "WRKSPLF" => "l400_wrksplf();".to_string(),
        "WRKOUTQ" => "l400_wrkoutq();".to_string(),
        "DSPSPLF" => {
            let spec = command_to_equals_spec(command);
            format!("l400_dspsplf({});", escape_c_string(&spec))
        }
        "CHGSPLFA" => {
            let spec = command_to_equals_spec(command);
            format!("l400_chgsplfa({});", escape_c_string(&spec))
        }
        "DLTSPLF" => {
            let spec = command_to_equals_spec(command);
            format!("l400_dltsplf({});", escape_c_string(&spec))
        }
        "SBMJOB" => {
            let spec = format!("l400cmd SBMJOB {}", command_to_shell_spec(command));
            format!("system({});", escape_c_string(&spec))
        }
        "WRKUSRPRF" => {
            let profile = first_value(command, "USRPRF", "*ALL");
            format!("l400_wrkusrprf({});", value_to_c_expr(&profile))
        }
        "PWRDWNSYS" => {
            let opt = first_value(command, "OPTION", "*CNTRLD");
            format!("l400_pwrdwnsys({});", value_to_c_expr(&opt))
        }

        // --- Objetos y bibliotecas ---
        "WRKOBJ" => {
            let obj = first_value(command, "OBJ", "*ALL");
            format!("l400_wrkobj({});", value_to_c_expr(&obj))
        }
        "CRTLIB" => {
            let lib = first_value(command, "LIB", "NEWLIB");
            format!("l400_crtlib({});", value_to_c_expr(&lib))
        }
        "DLTLIB" => {
            let lib = first_value(command, "LIB", "NEWLIB");
            format!("l400_dltlib({});", value_to_c_expr(&lib))
        }
        "ADDLIBLE" => {
            let lib = first_value(command, "LIB", "QGPL");
            format!("l400_addlible({});", value_to_c_expr(&lib))
        }
        "CHGCURLIB" => {
            let lib = first_value(command, "CURLIB", "QGPL");
            format!("l400_chgcurlib({});", value_to_c_expr(&lib))
        }
        "RNMOBJ" => {
            let obj = first_value(command, "OBJ", "");
            let newname = first_value(command, "NEWOBJ", "RENAMED");
            format!(
                "l400_rnmobj({}, {});",
                value_to_c_expr(&obj),
                value_to_c_expr(&newname)
            )
        }

        // --- Programación ---
        "CRTPGM" => {
            let pgm = first_value(command, "PGM", "");
            format!("l400_crtpgm({});", value_to_c_expr(&pgm))
        }
        "CRTCLPGM" => {
            let pgm = first_value(command, "PGM", "");
            let srcfile = first_value(command, "SRCFILE", "QGPL/QCLSRC");
            let srcmbr = first_value(command, "SRCMBR", "MAIN");
            format!(
                "l400_crtclpgm({}, {}, {});",
                value_to_c_expr(&pgm),
                value_to_c_expr(&srcfile),
                value_to_c_expr(&srcmbr)
            )
        }
        "CALL" => {
            let pgm = first_value(command, "PGM", "");
            let arguments = match named_param(command, "PARM") {
                Some(crate::ast::Value::List(values)) => {
                    values.iter().map(value_to_c_expr).collect::<Vec<_>>()
                }
                Some(value) => vec![value_to_c_expr(value)],
                None => vec![],
            };
            format!(
                "l400_call_program({}, {}, {});",
                value_to_c_expr(&pgm),
                arguments.len(),
                if arguments.is_empty() {
                    "NULL".into()
                } else {
                    format!("(const char*[]){{{}}}", arguments.join(","))
                }
            )
        }

        // --- Navegación / sesión ---
        "GO" => {
            let target = first_value(command, "MENU", "MAIN");
            format!("l400_go({});", value_to_c_expr(&target))
        }
        "SIGNOFF" => "l400_signoff();".to_string(),

        "STRPDM" => "l400_strpdm();".to_string(),
        "STRSEU" => {
            let file = named_param(command, "FILE")
                .map(value_to_string)
                .or_else(|| positional(command, 0))
                .unwrap_or_else(|| "QGPL/QCLSRC".to_string());
            let member = named_param(command, "MBR")
                .map(value_to_string)
                .or_else(|| positional(command, 1))
                .unwrap_or_else(|| "MAIN.CLP".to_string());
            format!(
                "l400_strseu({}, {});",
                escape_c_string(&file),
                escape_c_string(&member)
            )
        }
        "STRSQL" => "l400_strsql();".to_string(),
        "WRKMBRPDM" => {
            let file = named_param(command, "FILE")
                .map(value_to_string)
                .or_else(|| positional(command, 0))
                .unwrap_or_else(|| "QGPL/QCLSRC".to_string());
            format!("l400_wrkmbrpdm({});", escape_c_string(&file))
        }

        other => format!(
            "l400_set_status_cpf(\"CPF9898\"); l400_sndpgmmsg({});",
            escape_c_string(&format!("[clc] Comando CL no soportado en v2: {other}"))
        ),
    }
}

fn valid_monitor_id(msgid: &str) -> bool {
    l400::status::is_cpf_identifier(&msgid.trim().to_ascii_uppercase())
}

fn validate_monitors(statements: &[crate::ast::Statement]) -> Result<(), String> {
    for statement in statements {
        match statement {
            crate::ast::Statement::MonMsg { msgid, .. } if !valid_monitor_id(msgid) => return Err("MONMSG requires a literal CPF plus four ASCII alphanumeric characters; malformed/non-CPF IDs are not generic monitors".into()),
            crate::ast::Statement::If { then_branch, else_branch, .. } => { validate_monitors(then_branch)?; validate_monitors(else_branch)?; },
            crate::ast::Statement::While { body, .. } => validate_monitors(body)?,
            _ => {}
        }
    }
    Ok(())
}

fn condition_to_c(
    condition: &crate::ast::Condition,
    numeric_variables: &BTreeSet<String>,
) -> String {
    let left = value_to_c_expr(&condition.left);
    let right = value_to_c_expr(&condition.right);
    let numeric_compare = value_is_numeric(&condition.left, numeric_variables)
        && value_is_numeric(&condition.right, numeric_variables);
    match condition.operator.as_str() {
        "*EQ" | "=" | "EQ" => format!("strcmp({left}, {right}) == 0"),
        "*NE" | "<>" | "NE" => format!("strcmp({left}, {right}) != 0"),
        "*GT" | ">" | "GT" if numeric_compare => {
            format!("atof({left}) > atof({right})")
        }
        "*LT" | "<" | "LT" if numeric_compare => {
            format!("atof({left}) < atof({right})")
        }
        "*GE" | ">=" | "GE" if numeric_compare => {
            format!("atof({left}) >= atof({right})")
        }
        "*LE" | "<=" | "LE" if numeric_compare => {
            format!("atof({left}) <= atof({right})")
        }
        "*GT" | ">" | "GT" => format!("strcmp({left}, {right}) > 0"),
        "*LT" | "<" | "LT" => format!("strcmp({left}, {right}) < 0"),
        "*GE" | ">=" | "GE" => format!("strcmp({left}, {right}) >= 0"),
        "*LE" | "<=" | "LE" => format!("strcmp({left}, {right}) <= 0"),
        _ => "0".to_string(),
    }
}

fn generate_execution(command: &crate::ast::Command) -> String {
    if matches!(command.name.as_str(), "L400WAITMSG" | "SNDRPY" | "DSPMSG")
        || (command.name == "RTVDTAARA" && named_param(command, "CLVAR").is_some())
    {
        return inquiry_call(command);
    }
    let direct = generate_command_call(command);
    if matches!(
        command.name.as_str(),
        "PGM" | "ENDPGM" | "DCL" | "CHGVAR" | "SNDPGMMSG" | "CALL"
    ) {
        direct
    } else {
        format!(
            "if (l400_runtime_configured()) {{ {} }} else {{ {} }}",
            runtime_command_call(command),
            direct
        )
    }
}

fn generate_statement(
    statement: &crate::ast::Statement,
    indent: usize,
    out: &mut Vec<String>,
    numeric_variables: &BTreeSet<String>,
) {
    let pad = "    ".repeat(indent);
    match statement {
        crate::ast::Statement::Command(command) => {
            let line = generate_execution(command);
            if !line.is_empty() {
                out.push(format!("{pad}if (l400_last_cpf_code() != 0) return 1;"));
                out.push(format!("{pad}l400_clear_status();"));
                out.push(format!("{pad}{line}"));
            }
        }
        crate::ast::Statement::If {
            condition,
            then_branch,
            else_branch,
        } => {
            out.push(format!(
                "{pad}if ({}) {{",
                condition_to_c(condition, numeric_variables)
            ));
            for statement in then_branch {
                generate_statement(statement, indent + 1, out, numeric_variables);
            }
            if else_branch.is_empty() {
                out.push(format!("{pad}}}"));
            } else {
                out.push(format!("{pad}}} else {{"));
                for statement in else_branch {
                    generate_statement(statement, indent + 1, out, numeric_variables);
                }
                out.push(format!("{pad}}}"));
            }
        }
        crate::ast::Statement::MonMsg { msgid, exec } => {
            if valid_monitor_id(msgid) {
                out.push(format!(
                    "{pad}if (l400_status_matches_cpf({})) {{",
                    escape_c_string(&msgid.trim().to_ascii_uppercase())
                ));
            } else {
                out.push(format!(
                    "{pad}if (0) {{ /* unsupported MONMSG ID; compile validation rejects */"
                ));
            }
            out.push(format!("{pad}    l400_clear_status();"));
            if let Some(exec) = exec {
                out.push(format!("{pad}    {}", generate_execution(exec)));
            }
            out.push(format!("{pad}}}"));
        }
        crate::ast::Statement::While {
            condition,
            body,
            until,
        } => {
            let condition = condition_to_c(condition, numeric_variables);
            let test = if *until {
                format!("!({condition})")
            } else {
                condition
            };
            out.push(format!("{pad}while ({test}) {{"));
            for statement in body {
                generate_statement(statement, indent + 1, out, numeric_variables);
            }
            out.push(format!("{pad}}}"));
        }
    }
}

fn collect_declared_variables(ast: &crate::ast::Program) -> BTreeSet<String> {
    let mut vars = ast
        .parameters
        .iter()
        .map(|value| sanitize_c_identifier(value))
        .collect::<BTreeSet<_>>();
    for command in &ast.commands {
        if command.name == "DCL"
            && let Some(crate::ast::Value::Variable(var)) = named_param(command, "VAR")
        {
            vars.insert(sanitize_c_identifier(var));
        }
    }
    vars
}

fn collect_numeric_variables(ast: &crate::ast::Program) -> BTreeSet<String> {
    let mut vars = BTreeSet::new();
    for command in &ast.commands {
        collect_numeric_variable_from_command(command, &mut vars);
    }
    for statement in &ast.statements {
        collect_numeric_variables_from_statement(statement, &mut vars);
    }
    vars
}

fn collect_numeric_variable_from_command(
    command: &crate::ast::Command,
    vars: &mut BTreeSet<String>,
) {
    if command.name == "DCL" {
        let is_numeric = named_param(command, "TYPE")
            .map(value_to_string)
            .is_some_and(|value| value.contains("*DEC") || value.contains("*INT"));
        if is_numeric && let Some(crate::ast::Value::Variable(var)) = named_param(command, "VAR") {
            vars.insert(sanitize_c_identifier(var));
        }
    }
}

fn collect_numeric_variables_from_statement(
    statement: &crate::ast::Statement,
    vars: &mut BTreeSet<String>,
) {
    match statement {
        crate::ast::Statement::Command(command) => {
            collect_numeric_variable_from_command(command, vars);
        }
        crate::ast::Statement::If {
            then_branch,
            else_branch,
            ..
        } => {
            for statement in then_branch.iter().chain(else_branch) {
                collect_numeric_variables_from_statement(statement, vars);
            }
        }
        crate::ast::Statement::MonMsg { exec, .. } => {
            if let Some(command) = exec {
                collect_numeric_variable_from_command(command, vars);
            }
        }
        crate::ast::Statement::While { body, .. } => {
            for statement in body {
                collect_numeric_variables_from_statement(statement, vars);
            }
        }
    }
}

/// Only retrieval destinations opt into fixed character capacity. Other historical
/// CL declarations retain their current representation until the full typed ABI.
fn data_area_destinations(
    ast: &crate::ast::Program,
) -> Result<std::collections::BTreeMap<String, usize>, String> {
    let mut targets = std::collections::BTreeMap::new();
    for command in &ast.commands {
        if command.name != "RTVDTAARA" || named_param(command, "CLVAR").is_none() {
            continue;
        }
        let Some(Value::Variable(target)) = named_param(command, "CLVAR") else {
            return Err("RTVDTAARA CLVAR requires a declared *CHAR variable".into());
        };
        let target = sanitize_c_identifier(target);
        let declarations: Vec<_> = ast.commands.iter().filter(|c| c.name == "DCL" && matches!(named_param(c,"VAR"),Some(Value::Variable(v)) if sanitize_c_identifier(v)==target)).collect();
        if declarations.len() != 1
            || ast
                .parameters
                .iter()
                .any(|p| sanitize_c_identifier(p) == target)
        {
            return Err(format!(
                "RTVDTAARA CLVAR &{target} requires one local DCL, not a program parameter"
            ));
        }
        let declaration = declarations[0];
        if !matches!(named_param(declaration,"TYPE"),Some(Value::Keyword(kind)|Value::StringLiteral(kind)) if kind=="*CHAR")
        {
            return Err(format!("RTVDTAARA CLVAR &{target} requires TYPE(*CHAR)"));
        }
        let length = named_param(declaration, "LEN")
            .filter(|v| !matches!(v, Value::Variable(_) | Value::List(_)))
            .map(value_to_string)
            .and_then(|v| v.parse::<usize>().ok())
            .filter(|n| (1..=2000).contains(n))
            .ok_or_else(|| {
                format!("RTVDTAARA CLVAR &{target} requires literal DCL LEN(1..2000)")
            })?;
        if inquiry_call(command).contains("This inquiry form is not implemented") {
            return Err("RTVDTAARA requires unique DTAARA/POS/LEN/CLVAR keywords and a destination distinct from inputs".into());
        }
        if let Some(value) = named_param(command, "LEN")
            && !matches!(value, Value::Variable(_))
            && value_to_string(value)
                .parse::<usize>()
                .ok()
                .is_none_or(|n| n == 0 || n > length)
        {
            return Err("RTVDTAARA selected LEN must fit CLVAR without truncation".into());
        }
        targets.insert(target, length);
    }
    Ok(targets)
}

fn generate_c_backend(source_path: &str, ast: &crate::ast::Program) -> String {
    let mut body = Vec::new();
    body.push(format!(
        "l400_sndpgmmsg(\"[clc] Ejecutando programa CL compilado desde {}\");",
        source_path.replace('"', "\\\"")
    ));

    let declared_variables = collect_declared_variables(ast);
    let numeric_variables = collect_numeric_variables(ast);
    for (index, parameter) in ast.parameters.iter().enumerate() {
        let var = sanitize_c_identifier(parameter);
        body.push(format!(
            "if (argc > {}) snprintf(var_{}, sizeof(var_{}), \"%s\", argv[{}]);",
            index + 1,
            var,
            var,
            index + 1
        ));
    }

    for statement in &ast.statements {
        generate_statement(statement, 1, &mut body, &numeric_variables);
    }

    let data_area_targets = data_area_destinations(ast).unwrap_or_default();
    let declarations = declared_variables
        .iter()
        .map(|var| {
            let capacity = data_area_targets.get(var).map_or(1024, |length| length + 1);
            format!("    char var_{var}[{capacity}] = \"\";")
        })
        .collect::<Vec<_>>()
        .join("\n");

    format!(
        "#include <stdio.h>\n\
         #include <string.h>\n\
         #include <stdlib.h>\n\
         extern void l400_sndpgmmsg(const char*);\n\
         extern unsigned int l400_last_cpf_code(void);\n\
         extern _Bool l400_status_matches_cpf(const char*);\n\
         extern void l400_clear_status(void);\n\
         extern void l400_set_status_cpf(const char*);\n\
         extern _Bool l400_runtime_configured(void);\n\
         extern unsigned int l400_result_cstring(unsigned int,unsigned int,unsigned int,unsigned char*,unsigned int,unsigned int*);\n\
         extern unsigned int l400_command_keywords_silent(const char*, size_t, const char* const*, const char* const*);\n\
         extern unsigned int l400_command_keywords(const char*, size_t, const char* const*, const char* const*);\n\
         extern void l400_wrksyssts(void);\n\
         extern void l400_wrkactjob(void);\n\
         extern void l400_wrksysval(void);\n\
         extern void l400_dsplog(void);\n\
         extern void l400_wrksplf(void);\n\
         extern void l400_wrkoutq(void);\n\
         extern void l400_dspsplf(const char*);\n\
         extern void l400_chgsplfa(const char*);\n\
         extern void l400_dltsplf(const char*);\n\
         extern void l400_wrkusrprf(const char*);\n\
         extern void l400_pwrdwnsys(const char*);\n\
         extern void l400_wrkobj(const char*);\n\
         extern void l400_crtlib(const char*);\n\
         extern void l400_dltlib(const char*);\n\
         extern void l400_addlible(const char*);\n\
         extern void l400_chgcurlib(const char*);\n\
         extern void l400_rnmobj(const char*, const char*);\n\
         extern void l400_crtpgm(const char*);\n\
         extern void l400_crtclpgm(const char*, const char*, const char*);\n\
         extern unsigned int l400_call_program(const char*, unsigned int, const char* const*);\n\
         extern void l400_go(const char*);\n\
         extern void l400_signoff(void);\n\
         extern void l400_strpdm(void);\n\
         extern void l400_strseu(const char*, const char*);\n\
         extern void l400_strsql(void);\n\
         extern void l400_wrkmbrpdm(const char*);\n\
         \n\
         int main(int argc, char** argv) {{\n{}\n    {}\n    return l400_last_cpf_code() == 0 ? 0 : 1;\n}}\n",
        declarations,
        body.join("\n    ")
    )
}

impl Compiler {
    pub fn compile(source_path: &str, output_path: &str) -> Result<(), String> {
        // 1. Leer fuente CL
        let source_code = fs::read_to_string(source_path)
            .map_err(|e| format!("Error leyendo el archivo fuente: {}", e))?;

        // 2. Parsear código CL (Pest -> AST)
        let ast =
            parse_file(&source_code).map_err(|e| format!("Error de Análisis Sintáctico: {}", e))?;

        data_area_destinations(&ast)?;

        println!(
            "AST procesado exitosamente: {} comandos",
            ast.commands.len()
        );

        validate_monitors(&ast.statements)?;

        // 3. Generar código objeto
        #[cfg(feature = "llvm-backend")]
        {
            if ast.commands.iter().any(|command|matches!(command.name.as_str(),"L400WAITMSG"|"SNDRPY"|"DSPMSG"|"MONMSG") || (command.name=="RTVDTAARA" && named_param(command,"CLVAR").is_some()) || (command.name=="SNDPGMMSG" && (named_param(command,"MSGF").is_some() || named_param(command,"MSGID").is_some() || named_param(command,"TOMSGQ").is_some() || matches!(named_param(command,"MSGTYPE"),Some(Value::Keyword(kind)|Value::StringLiteral(kind)) if kind.eq_ignore_ascii_case("*INQ"))))) {
                return Err("Authenticated messages and MONMSG require the C backend; LLVM lowering is not implemented".into());
            }
            use crate::codegen::CodeGenerator;
            use inkwell::context::Context;
            let context = Context::create();
            let codegen = CodeGenerator::new(&context, "cl_module");
            codegen.generate_program(&ast)?;
            codegen.emit_object_file(output_path)?;
        }

        #[cfg(not(feature = "llvm-backend"))]
        {
            // Sin backend LLVM: emitir código C nativo
            println!(">> Emitiendo código nativo vía backend C.");
            use std::io::Write;
            let c_code = generate_c_backend(source_path, &ast);
            let c_file = format!("{}.tmp.c", output_path);
            let mut f = fs::File::create(&c_file)
                .map_err(|e| format!("Error creando archivo C temporal: {}", e))?;
            f.write_all(c_code.as_bytes())
                .map_err(|e| format!("Error escribiendo archivo C: {}", e))?;

            let c_compiler = if std::process::Command::new("clang")
                .arg("--version")
                .output()
                .is_ok()
            {
                "clang"
            } else {
                "cc"
            };

            let status = std::process::Command::new(c_compiler)
                .arg(&c_file)
                .arg("-c")
                .arg("-o")
                .arg(output_path)
                .status()
                .map_err(|e| format!("Error ejecutando {}: {}", c_compiler, e))?;

            let _ = fs::remove_file(&c_file);

            if !status.success() {
                return Err(format!("{c_compiler} falló al compilar el backend C"));
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::{Command, Condition, Parameter, Program, Statement, Value};

    fn program_from_commands(commands: Vec<Command>) -> Program {
        Program {
            statements: commands.iter().cloned().map(Statement::Command).collect(),
            commands,
            parameters: Vec::new(),
        }
    }

    #[test]
    fn sndpgmmsg_rejects_inquiry_escape_and_parameters_instead_of_ignoring_them() {
        let message = Parameter::Named("MSG".into(), Value::StringLiteral("Continue?".into()));
        for extra in [
            Parameter::Named("MSGTYPE".into(), Value::Keyword("*INQ".into())),
            Parameter::Named("MSGTYPE".into(), Value::Keyword("*ESCAPE".into())),
            Parameter::Named("MSGTYPE".into(), Value::Variable("KIND".into())),
            Parameter::Named("TOMSGQ".into(), Value::StringLiteral("QSYS/QSYSOPR".into())),
            message.clone(),
            Parameter::Positional(Value::StringLiteral("extra".into())),
        ] {
            let code = generate_command_call(&Command {
                name: "SNDPGMMSG".into(),
                parameters: vec![message.clone(), extra],
            });
            assert!(code.contains("CPF0006"));
            assert!(!code.contains("l400_sndpgmmsg(\"Continue?\")"));
        }
    }
    #[test]
    fn sndpgmmsg_plain_and_literal_info_preserve_output() {
        let message = Parameter::Named("MSG".into(), Value::StringLiteral("Information".into()));
        for parameters in [
            vec![message.clone()],
            vec![Parameter::Positional(Value::StringLiteral(
                "Information".into(),
            ))],
            vec![
                message,
                Parameter::Named("MSGTYPE".into(), Value::Keyword("*INFO".into())),
            ],
        ] {
            let code = generate_command_call(&Command {
                name: "SNDPGMMSG".into(),
                parameters,
            });
            assert_eq!(code, "l400_sndpgmmsg(\"Information\");");
        }
    }
    #[test]
    fn generate_c_backend_emits_sndpgmmsg_output() {
        let program = program_from_commands(vec![
            Command {
                name: "PGM".to_string(),
                parameters: vec![],
            },
            Command {
                name: "SNDPGMMSG".to_string(),
                parameters: vec![Parameter::Positional(Value::StringLiteral(
                    "Hola desde CL".to_string(),
                ))],
            },
            Command {
                name: "ENDPGM".to_string(),
                parameters: vec![],
            },
        ]);

        let code = generate_c_backend("demo.clp", &program);
        assert!(code.contains("Hola desde CL"));
        assert!(code.contains("Ejecutando programa CL"));
        assert!(code.contains("l400_sndpgmmsg"));
    }

    #[test]
    fn generate_c_backend_marks_unsupported_commands() {
        let program = program_from_commands(vec![Command {
            name: "DLTOBJ".to_string(),
            parameters: vec![],
        }]);

        let code = generate_c_backend("demo.clp", &program);
        assert!(code.contains("no soportado en v2: DLTOBJ"));
    }

    #[test]
    fn generate_crtlib_call() {
        let program = program_from_commands(vec![Command {
            name: "CRTLIB".to_string(),
            parameters: vec![Parameter::Named(
                "LIB".to_string(),
                Value::Identifier("MYLIB".to_string()),
            )],
        }]);
        let code = generate_c_backend("demo.clp", &program);
        assert!(code.contains("l400_crtlib"));
        assert!(code.contains("MYLIB"));
    }

    #[test]
    fn generate_wrkactjob_call() {
        let program = program_from_commands(vec![Command {
            name: "WRKACTJOB".to_string(),
            parameters: vec![],
        }]);
        let code = generate_c_backend("demo.clp", &program);
        assert!(code.contains("l400_wrkactjob()"));
    }

    #[test]
    fn generate_signoff_call() {
        let program = program_from_commands(vec![Command {
            name: "SIGNOFF".to_string(),
            parameters: vec![],
        }]);
        let code = generate_c_backend("demo.clp", &program);
        assert!(code.contains("l400_signoff()"));
    }

    #[test]
    fn interactive_commands_emit_real_calls() {
        let program = program_from_commands(vec![
            Command {
                name: "STRPDM".to_string(),
                parameters: vec![],
            },
            Command {
                name: "STRSEU".to_string(),
                parameters: vec![
                    Parameter::Named(
                        "FILE".to_string(),
                        Value::Identifier("QGPL/QCLSRC".to_string()),
                    ),
                    Parameter::Named(
                        "MBR".to_string(),
                        Value::Identifier("HELLO.CLP".to_string()),
                    ),
                ],
            },
            Command {
                name: "STRSQL".to_string(),
                parameters: vec![],
            },
            Command {
                name: "WRKMBRPDM".to_string(),
                parameters: vec![Parameter::Named(
                    "FILE".to_string(),
                    Value::Identifier("QGPL/QCLSRC".to_string()),
                )],
            },
        ]);
        let code = generate_c_backend("demo.clp", &program);
        assert!(code.contains("l400_strpdm();"));
        assert!(code.contains("l400_strseu(\"QGPL/QCLSRC\", \"HELLO.CLP\");"));
        assert!(code.contains("l400_strsql();"));
        assert!(code.contains("l400_wrkmbrpdm(\"QGPL/QCLSRC\");"));
    }

    #[test]
    fn monitor_validation_never_converts_unsupported_ids_to_wildcards() {
        for id in ["CPF0000", "CPF2204", "CPF12AB", "cpf12ab"] {
            assert!(
                validate_monitors(&[Statement::MonMsg {
                    msgid: id.into(),
                    exec: None
                }])
                .is_ok()
            );
        }
        for id in ["APP0001", "BOGUS", "CPF12", "CPF@@@@", "*ALL", ""] {
            let bad = Statement::MonMsg {
                msgid: id.into(),
                exec: None,
            };
            assert!(validate_monitors(std::slice::from_ref(&bad)).is_err());
            assert!(
                validate_monitors(&[Statement::While {
                    condition: Condition {
                        left: Value::StringLiteral("1".into()),
                        operator: "*EQ".into(),
                        right: Value::StringLiteral("1".into())
                    },
                    body: vec![bad],
                    until: false
                }])
                .is_err()
            );
        }
        let program = Program {
            commands: vec![],
            statements: vec![Statement::MonMsg {
                msgid: "CPF12AB".into(),
                exec: None,
            }],
            parameters: vec![],
        };
        let code = generate_c_backend("monitor.clp", &program);
        assert!(code.contains("l400_status_matches_cpf(\"CPF12AB\")"));
        assert!(!code.contains("l400_last_cpf_code() == 1"));
        assert!(!code.contains("if (l400_last_cpf_code() != 0) {"));
    }
    #[test]
    fn monmsg_checks_runtime_cpf_status() {
        let program = Program {
            commands: Vec::new(),
            statements: vec![
                Statement::Command(Command {
                    name: "CALL".to_string(),
                    parameters: vec![Parameter::Named(
                        "PGM".to_string(),
                        Value::Identifier("QGPL/MISSING".to_string()),
                    )],
                }),
                Statement::MonMsg {
                    msgid: "CPF2204".to_string(),
                    exec: Some(Command {
                        name: "SNDPGMMSG".to_string(),
                        parameters: vec![Parameter::Named(
                            "MSG".to_string(),
                            Value::StringLiteral("caught".to_string()),
                        )],
                    }),
                },
            ],
            parameters: Vec::new(),
        };
        let code = generate_c_backend("demo.clp", &program);

        assert!(code.contains("l400_status_matches_cpf(\"CPF2204\")"));
        assert!(code.contains("l400_clear_status();"));
        assert!(code.contains("caught"));
    }

    #[test]
    fn control_flow_variables_and_toolchain_emit_c() {
        let program = Program {
            commands: Vec::new(),
            parameters: vec!["TARGET".to_string()],
            statements: vec![
                Statement::Command(Command {
                    name: "DCL".to_string(),
                    parameters: vec![
                        Parameter::Named("VAR".to_string(), Value::Variable("TARGET".to_string())),
                        Parameter::Named(
                            "VALUE".to_string(),
                            Value::StringLiteral("DEMO".to_string()),
                        ),
                    ],
                }),
                Statement::If {
                    condition: Condition {
                        left: Value::Variable("TARGET".to_string()),
                        operator: "*EQ".to_string(),
                        right: Value::StringLiteral("DEMO".to_string()),
                    },
                    then_branch: vec![Statement::Command(Command {
                        name: "CALL".to_string(),
                        parameters: vec![Parameter::Named(
                            "PGM".to_string(),
                            Value::Identifier("QGPL/HELLO".to_string()),
                        )],
                    })],
                    else_branch: vec![Statement::Command(Command {
                        name: "CRTCLPGM".to_string(),
                        parameters: vec![
                            Parameter::Named(
                                "PGM".to_string(),
                                Value::Identifier("QGPL/HELLO".to_string()),
                            ),
                            Parameter::Named(
                                "SRCFILE".to_string(),
                                Value::Identifier("QGPL/QCLSRC".to_string()),
                            ),
                            Parameter::Named(
                                "SRCMBR".to_string(),
                                Value::Identifier("HELLO.CLP".to_string()),
                            ),
                        ],
                    })],
                },
            ],
        };

        let code = generate_c_backend("demo.clp", &program);
        assert!(code.contains("char var_TARGET"));
        assert!(code.contains("strcmp(var_TARGET, \"DEMO\") == 0"));
        assert!(code.contains("l400_call_program(\"QGPL/HELLO\", 0, NULL);"));
        assert!(code.contains("l400_crtclpgm(\"QGPL/HELLO\", \"QGPL/QCLSRC\", \"HELLO.CLP\");"));
    }

    #[test]
    fn numeric_loops_and_spool_commands_emit_c() {
        let program = Program {
            commands: Vec::new(),
            parameters: Vec::new(),
            statements: vec![
                Statement::Command(Command {
                    name: "DCL".to_string(),
                    parameters: vec![
                        Parameter::Named("VAR".to_string(), Value::Variable("COUNT".to_string())),
                        Parameter::Named("TYPE".to_string(), Value::Keyword("*DEC".to_string())),
                    ],
                }),
                Statement::While {
                    condition: Condition {
                        left: Value::Variable("COUNT".to_string()),
                        operator: "*LT".to_string(),
                        right: Value::Identifier("3".to_string()),
                    },
                    body: vec![Statement::Command(Command {
                        name: "SNDPGMMSG".to_string(),
                        parameters: vec![Parameter::Named(
                            "MSG".to_string(),
                            Value::StringLiteral("loop".to_string()),
                        )],
                    })],
                    until: false,
                },
                Statement::Command(Command {
                    name: "WRKSPLF".to_string(),
                    parameters: vec![],
                }),
                Statement::Command(Command {
                    name: "DSPSPLF".to_string(),
                    parameters: vec![Parameter::Named(
                        "FILE".to_string(),
                        Value::Identifier("LAST".to_string()),
                    )],
                }),
                Statement::Command(Command {
                    name: "SBMJOB".to_string(),
                    parameters: vec![Parameter::Named(
                        "CMD".to_string(),
                        Value::Identifier("WRKSYSSTS".to_string()),
                    )],
                }),
            ],
        };

        let code = generate_c_backend("demo.clp", &program);
        assert!(code.contains("snprintf(var_COUNT"));
        assert!(code.contains("while (atof(var_COUNT) < atof(\"3\"))"));
        assert!(code.contains("l400_wrksplf();"));
        assert!(code.contains("l400_dspsplf(\"FILE='LAST'\");"));
        assert!(code.contains("system(\"l400cmd SBMJOB 'CMD(WRKSYSSTS)'\");"));
    }

    #[test]
    fn sbmjob_specs_are_quoted_for_shell_system_calls() {
        let program = Program {
            commands: Vec::new(),
            parameters: Vec::new(),
            statements: vec![Statement::Command(Command {
                name: "SBMJOB".to_string(),
                parameters: vec![Parameter::Named(
                    "CMD".to_string(),
                    Value::StringLiteral("CALL PGM(HELLO)".to_string()),
                )],
            })],
        };

        let code = generate_c_backend("demo.clp", &program);
        assert!(code.contains("system(\"l400cmd SBMJOB"));
        let Statement::Command(command) = &program.statements[0] else {
            unreachable!()
        };
        let output = std::process::Command::new("sh")
            .args([
                "-c",
                &format!("printf '%s\\n' {}", command_to_shell_spec(command)),
            ])
            .output()
            .unwrap();
        assert!(output.status.success());
        assert_eq!(
            String::from_utf8(output.stdout).unwrap(),
            "CMD('CALL PGM(HELLO)')\n"
        );
    }

    #[test]
    fn character_variable_relational_conditions_use_string_compare() {
        let program = Program {
            commands: Vec::new(),
            parameters: Vec::new(),
            statements: vec![
                Statement::Command(Command {
                    name: "DCL".to_string(),
                    parameters: vec![
                        Parameter::Named("VAR".to_string(), Value::Variable("STATUS".to_string())),
                        Parameter::Named("TYPE".to_string(), Value::Keyword("*CHAR".to_string())),
                    ],
                }),
                Statement::If {
                    condition: Condition {
                        left: Value::Variable("STATUS".to_string()),
                        operator: "*GT".to_string(),
                        right: Value::StringLiteral("A".to_string()),
                    },
                    then_branch: vec![Statement::Command(Command {
                        name: "SNDPGMMSG".to_string(),
                        parameters: vec![Parameter::Named(
                            "MSG".to_string(),
                            Value::StringLiteral("text".to_string()),
                        )],
                    })],
                    else_branch: Vec::new(),
                },
            ],
        };

        let code = generate_c_backend("demo.clp", &program);
        assert!(code.contains("strcmp(var_STATUS, \"A\") > 0"));
        assert!(!code.contains("atof(var_STATUS)"));
    }
    #[test]
    fn message_file_form_requires_exclusive_authenticated_transport() {
        let command = Command {
            name: "SNDPGMMSG".into(),
            parameters: vec![
                Parameter::Named("MSGF".into(), Value::StringLiteral("QGPL/DEFS".into())),
                Parameter::Named("MSGID".into(), Value::StringLiteral("APP0001".into())),
                Parameter::Named("TOMSGQ".into(), Value::StringLiteral("QSYS/FIXMSG".into())),
                Parameter::Named("KEY".into(), Value::StringLiteral("catalog-key".into())),
                Parameter::Named("KEYVAR".into(), Value::Variable("NUMBER".into())),
            ],
        };
        let code = generate_execution(&command);
        assert!(code.contains("l400_command_keywords_silent"));
        assert!(code.contains("l400_result_cstring"));
        assert!(!code.contains("l400_runtime_configured"));
        for missing in ["MSGF", "MSGID", "TOMSGQ", "KEY"] {
            let mut invalid = command.clone();
            invalid
                .parameters
                .retain(|p| !matches!(p,Parameter::Named(name,_) if name==missing));
            assert!(generate_execution(&invalid).contains("CPF0006"));
        }
        let mut mixed = command;
        mixed.parameters.push(Parameter::Named(
            "MSG".into(),
            Value::StringLiteral("override".into()),
        ));
        assert!(generate_execution(&mixed).contains("CPF0006"));
    }
    #[test]
    fn explicit_informational_and_diagnostic_queues_require_authenticated_transport() {
        for kind in ["*INFO", "*DIAG"] {
            let command = Command {
                name: "SNDPGMMSG".into(),
                parameters: vec![
                    Parameter::Named("MSGTYPE".into(), Value::Keyword(kind.into())),
                    Parameter::Named("MSG".into(), Value::StringLiteral("Notice".into())),
                    Parameter::Named("TOMSGQ".into(), Value::StringLiteral("QSYS/FIXMSG".into())),
                    Parameter::Named("KEY".into(), Value::StringLiteral("notice-key".into())),
                ],
            };
            let code = generate_execution(&command);
            assert!(code.contains("l400_command_keywords_silent"));
            assert!(code.contains(kind));
            assert!(!code.contains("l400_runtime_configured"));
            assert!(!code.contains("l400_sndpgmmsg(\"Notice\")"));
            let mut invalid = command;
            invalid
                .parameters
                .retain(|p| !matches!(p, Parameter::Named(name, _) if name == "KEY"));
            assert!(generate_execution(&invalid).contains("CPF0006"));
        }
    }
    #[test]
    fn compiled_inquiry_routes_dynamic_values_and_retrieves_key_without_forwarding_output() {
        let command = Command {
            name: "SNDPGMMSG".into(),
            parameters: vec![
                Parameter::Named("MSGTYPE".into(), Value::Keyword("*INQ".into())),
                Parameter::Named("MSG".into(), Value::Variable("TEXT".into())),
                Parameter::Named("TOMSGQ".into(), Value::Variable("QUEUE".into())),
                Parameter::Named("KEY".into(), Value::Variable("TOKEN".into())),
                Parameter::Named("KEYVAR".into(), Value::Variable("NUMBER".into())),
            ],
        };
        let code = generate_execution(&command);
        assert!(code.contains("l400_command_keywords_silent"));
        assert!(code.contains("var_TEXT"));
        assert!(!code.contains("\"KEYVAR\""));
        assert!(code.contains("l400_result_cstring(0,0,0"));
        assert!(code.contains("var_NUMBER[0]=0"));
        assert!(!code.contains("l400_runtime_configured"));
    }
    #[test]
    fn compiled_wait_retrieves_reply_state_and_rejects_aliased_outputs() {
        let mut command = Command {
            name: "L400WAITMSG".into(),
            parameters: vec![
                Parameter::Named("MSGQ".into(), Value::StringLiteral("QSYS/FIXMSG".into())),
                Parameter::Named("MSGKEY".into(), Value::Variable("NUMBER".into())),
                Parameter::Named("RPY".into(), Value::Variable("REPLY".into())),
                Parameter::Named("STATE".into(), Value::Variable("STATE".into())),
            ],
        };
        let code = generate_execution(&command);
        assert!(code.contains("l400_result_cstring(0,0,2"));
        assert!(code.contains("l400_result_cstring(0,0,1"));
        assert!(!code.contains("\"RPY\""));
        assert!(!code.contains("l400_runtime_configured"));
        command.parameters[3] = Parameter::Named("STATE".into(), Value::Variable("REPLY".into()));
        assert!(generate_execution(&command).contains("CPF0006"));
        assert!(!generate_execution(&command).contains("l400_command_keywords"));
        command.parameters[3] = Parameter::Named("STATE".into(), Value::Variable("STATE".into()));
        command.parameters[2] = Parameter::Named("RPY".into(), Value::Variable("NUMBER".into()));
        assert!(generate_execution(&command).contains("CPF0006"));
        assert!(!generate_execution(&command).contains("l400_command_keywords"));
    }
    #[test]
    fn data_area_retrieval_preserves_declared_capacity_and_runtime_only_route() {
        let ast = parse_file("PGM\nDCL VAR(&DATA) TYPE(*CHAR) LEN(2000)\nRTVDTAARA DTAARA(QGPL/AREA) POS(2) LEN(1999) CLVAR(&DATA)\nENDPGM\n").unwrap();
        assert_eq!(data_area_destinations(&ast).unwrap()["DATA"], 2000);
        let code = generate_c_backend("data.clp", &ast);
        assert!(code.contains("char var_DATA[2001]"));
        assert!(code.contains("l400_result_cstring(0,0,4"));
        assert!(code.contains("memset(var_DATA+used,' ',sizeof(var_DATA)-1-used)"));
        assert!(!code.contains("\"CLVAR\""));
        assert!(!code.contains("l400_runtime_configured()"));
    }

    #[test]
    fn data_area_destinations_reject_ambiguity_types_aliases_and_overflow() {
        for source in [
            "DCL VAR(&V) TYPE(*CHAR) LEN(4)\nRTVDTAARA DTAARA(QGPL/A) CLVAR('V')",
            "RTVDTAARA DTAARA(QGPL/A) CLVAR(&V)",
            "DCL VAR(&V) TYPE(*DEC) LEN(4)\nRTVDTAARA DTAARA(QGPL/A) CLVAR(&V)",
            "DCL VAR(&V) TYPE(*CHAR)\nRTVDTAARA DTAARA(QGPL/A) CLVAR(&V)",
            "DCL VAR(&V) TYPE(*CHAR) LEN(2001)\nRTVDTAARA DTAARA(QGPL/A) CLVAR(&V)",
            "DCL VAR(&V) TYPE(*CHAR) LEN(0)\nRTVDTAARA DTAARA(QGPL/A) CLVAR(&V)",
            "DCL VAR(&V) TYPE(*CHAR) LEN(&N)\nRTVDTAARA DTAARA(QGPL/A) CLVAR(&V)",
            "DCL VAR(&V) TYPE(*CHAR) LEN(4)\nRTVDTAARA DTAARA(&V) CLVAR(&V)",
            "DCL VAR(&V) TYPE(*CHAR) LEN(4)\nRTVDTAARA DTAARA(QGPL/A) LEN(5) CLVAR(&V)",
            "DCL VAR(&V) TYPE(*CHAR) LEN(4)\nRTVDTAARA DTAARA(QGPL/A) USER(ROOT) CLVAR(&V)",
            "DCL VAR(&V) TYPE(*CHAR) LEN(4)\nDCL VAR(&V) TYPE(*CHAR) LEN(4)\nRTVDTAARA DTAARA(QGPL/A) CLVAR(&V)",
            "DCL VAR(&V) TYPE(*CHAR) LEN(4)\nRTVDTAARA DTAARA(QGPL/A) CLVAR(&V) CLVAR(&V)",
        ] {
            match parse_file(&format!("PGM\n{source}\nENDPGM\n")) {
                Ok(ast) => assert!(data_area_destinations(&ast).is_err(), "{source}"),
                Err(error) => {
                    assert!(source.contains("CLVAR(&V) CLVAR(&V)"));
                    assert!(error.to_string().contains("duplicate parameter CLVAR"));
                }
            }
        }
        let ast = parse_file("PGM PARM(&V)\nDCL VAR(&V) TYPE(*CHAR) LEN(4)\nRTVDTAARA DTAARA(QGPL/A) CLVAR(&V)\nENDPGM\n").unwrap();
        assert!(data_area_destinations(&ast).is_err());
    }

    #[test]
    fn nested_data_area_retrieval_and_dynamic_range_are_validated() {
        let ast = parse_file("PGM\nDCL VAR(&V) TYPE(*CHAR) LEN(8)\nDCL VAR(&N) TYPE(*DEC) VALUE(3)\nIF COND(&N *EQ 3) THEN(RTVDTAARA DTAARA(QGPL/A) LEN(&N) CLVAR(&V))\nMONMSG MSGID(CPF0001) EXEC(RTVDTAARA DTAARA(QGPL/A) LEN(2) CLVAR(&V))\nENDPGM\n").unwrap();
        assert_eq!(data_area_destinations(&ast).unwrap()["V"], 8);
        let code = generate_c_backend("nested.clp", &ast);
        assert_eq!(code.matches("l400_result_cstring(0,0,4").count(), 2);
        assert!(code.contains("var_N"));
        // Retrieval without CLVAR retains the structured command contract.
        let ast = parse_file("PGM\nRTVDTAARA DTAARA(QGPL/A)\nENDPGM\n").unwrap();
        assert!(data_area_destinations(&ast).unwrap().is_empty());
    }
}
