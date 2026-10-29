mod arithmetic;
#[cfg(any(not(feature = "llvm-backend"), test))]
mod assignment;
mod control_flow;
mod data_area;
mod fifo;
mod keyed;
pub(crate) mod module;
#[cfg(any(not(feature = "llvm-backend"), test))]
mod numeric;
mod parameters;
#[cfg(test)]
mod pending_priority_tests;
#[cfg(test)]
mod queue_control_tests;
#[cfg(any(not(feature = "llvm-backend"), test))]
use crate::ast::RelationalOperator;
use crate::ast::{Parameter, Value};
use crate::parser::parse_file;
use std::collections::BTreeSet;
use std::fs;

pub struct Compiler;

fn escape_c_string(input: &str) -> String {
    let mut output = String::from("\"");
    for byte in input.bytes() {
        match byte {
            b'"' => output.push_str("\\\""),
            b'\\' => output.push_str("\\\\"),
            32..=126 => output.push(char::from(byte)),
            _ => output.push_str(&format!("\\{byte:03o}")),
        }
    }
    output.push('"');
    output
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

#[cfg(any(not(feature = "llvm-backend"), test))]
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
    crate::declarations::storage_name(input)
}

#[cfg(any(not(feature = "llvm-backend"), test))]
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

#[cfg(any(not(feature = "llvm-backend"), test))]
fn generate_assignment(variable: &str, value: &crate::ast::Value) -> String {
    if matches!(value, Value::List(_)) {
        return arithmetic::assignment(variable, value);
    }
    let id = sanitize_c_identifier(variable);
    format!(
        "l400_cl_assign_typed(var_{id}, sizeof(var_{id}), {}, l400_kind_{id}, l400_width_{id}, l400_scale_{id});",
        value_to_c_expr(value)
    )
}

#[cfg(any(not(feature = "llvm-backend"), test))]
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

#[cfg(any(not(feature = "llvm-backend"), test))]
fn command_parameter_to_spec(parameter: &crate::ast::Parameter) -> String {
    match parameter {
        crate::ast::Parameter::Positional(value) => value_to_cl_source(value),
        crate::ast::Parameter::Named(key, value) => {
            format!("{}({})", key, value_to_cl_source(value))
        }
    }
}

#[cfg(any(not(feature = "llvm-backend"), test))]
fn command_parameter_to_equals_spec(parameter: &crate::ast::Parameter) -> String {
    match parameter {
        crate::ast::Parameter::Positional(value) => value_to_string(value),
        crate::ast::Parameter::Named(key, value) => {
            l400::cl::encode_field(key, &value_to_string(value))
        }
    }
}

#[cfg(any(not(feature = "llvm-backend"), test))]
fn command_to_equals_spec(command: &crate::ast::Command) -> String {
    command
        .parameters
        .iter()
        .map(command_parameter_to_equals_spec)
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(any(not(feature = "llvm-backend"), test))]
fn shell_quote_arg(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

#[cfg(any(not(feature = "llvm-backend"), test))]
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
                    &[
                        "MSGF", "MSGID", "TOMSGQ", "KEY", "KEYVAR", "ARG1", "ARG2", "ARG3", "ARG4",
                        "ARG5", "ARG6", "ARG7", "ARG8",
                    ],
                    &["MSGF", "MSGID", "TOMSGQ", "KEY"],
                    &[("KEYVAR", 0)],
                )
            }
            "SNDPGMMSG" => (
                &["MSG", "MSGTYPE", "TOMSGQ", "KEY", "KEYVAR", "SEV"],
                &["MSG", "MSGTYPE", "TOMSGQ", "KEY"],
                &[("KEYVAR", 0)],
            ),
            "RTVDTAARA" => (
                &["DTAARA", "POS", "LEN", "CLVAR"],
                &["DTAARA", "CLVAR"],
                &[("CLVAR", 4)],
            ),
            "RCVMSG" => (
                &[
                    "MSGQ", "MSGKEY", "RMV", "WAIT", "KEY", "MSGTYPE", "ATTENDED", "MSG", "RPY",
                    "STATE", "KEYVAR", "DELIVERY", "SEV",
                ],
                &["MSGQ"],
                &[
                    ("KEYVAR", 0),
                    ("STATE", 1),
                    ("MSG", 6),
                    ("RPY", 7),
                    ("DELIVERY", 9),
                ],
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
            code.push_str(&format!(
                "if(l400_kind_{0}!=4) var_{0}[0]=0; ",
                sanitize_c_identifier(var)
            ));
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
            if command.name == "RTVDTAARA" {
                code.push_str(&format!(" if(l400_last_cpf_code()==0 && l400_kind_{var}==4) {{ l400_cl_logical_area_value(var_{var},sizeof(var_{var})); }} else if(l400_last_cpf_code()==0 && l400_da_{var}_precision!=0) {{ l400_cl_decimal_area_value(var_{var},sizeof(var_{var}),l400_da_{var}_precision,l400_da_{var}_scale); }} else if(l400_last_cpf_code()==0) {{ unsigned int length=0; if(l400_result_cstring(0,0,{column},(unsigned char*)var_{var},sizeof(var_{var}),&length)!=0) {{ var_{var}[0]=0; l400_set_status_cpf(\"CPF0006\"); }} }}"));
            } else {
                code.push_str(&format!(" if(l400_last_cpf_code()==0) {{ unsigned int length=0; if(l400_result_cstring(0,0,{column},(unsigned char*)var_{var},sizeof(var_{var}),&length)!=0) {{ var_{var}[0]=0; l400_set_status_cpf(\"CPF0006\"); }} }}"));
            }
        }
    }
    if command.name == "RTVDTAARA"
        && let Some(Value::Variable(var)) = named_param(command, "CLVAR")
    {
        let var = sanitize_c_identifier(var);
        code.push_str(&format!(" if(l400_last_cpf_code()==0 && l400_da_{var}_precision==0 && l400_kind_{var}!=4) {{ size_t used=strlen(var_{var}); memset(var_{var}+used,' ',sizeof(var_{var})-1-used); var_{var}[sizeof(var_{var})-1]=0; }}"));
    }
    code.push_str(" }");
    code
}

#[cfg(any(not(feature = "llvm-backend"), test))]
fn generate_command_call(command: &crate::ast::Command) -> String {
    match command.name.as_str() {
        "PGM" | "ENDPGM" => String::new(),
        "DCL" => {
            let Some(crate::ast::Value::Variable(var)) = named_param(command, "VAR")
                .filter(|value| matches!(value,Value::Variable(name) if !name.is_empty()))
            else {
                return "l400_set_status_cpf(\"CPF0006\"); l400_sndpgmmsg(\"[clc] DCL requiere VAR(&NOMBRE)\");".to_string();
            };
            let initializer = named_param(command, "VALUE")
                .map(|value| generate_assignment(var, value))
                .unwrap_or_else(|| {
                    if named_param(command, "TYPE")
                        .map(value_to_string)
                        .is_some_and(|value| {
                            value.contains("*DEC")
                                || value.contains("*INT")
                                || value.contains("*LGL")
                        })
                    {
                        generate_assignment(var, &crate::ast::Value::StringLiteral("0".to_string()))
                    } else {
                        format!("/* DCL &{} */", sanitize_c_identifier(var))
                    }
                });
            let var = sanitize_c_identifier(var);
            format!(
                "if (l400_parameter_{var} == 0 || argc <= l400_parameter_{var}) {{ {initializer} }}"
            )
        }
        "CHGVAR" => {
            let Some(crate::ast::Value::Variable(var)) = named_param(command, "VAR")
                .filter(|value| matches!(value,Value::Variable(name) if !name.is_empty()))
            else {
                return "l400_set_status_cpf(\"CPF0006\"); l400_sndpgmmsg(\"[clc] CHGVAR requiere VAR(&NOMBRE)\");".to_string();
            };
            let value = named_param(command, "VALUE")
                .or_else(|| named_param(command, "VAL"))
                .cloned()
                .unwrap_or_else(|| crate::ast::Value::StringLiteral(String::new()));
            generate_assignment(var, &value)
        }

        "SNDPGMMSG" => {
            if matches!(named_param(command,"MSGTYPE"),Some(Value::Keyword(k)|Value::StringLiteral(k)) if k.eq_ignore_ascii_case("*ESCAPE"))
            {
                if named_param(command, "MSGF").is_some() {
                    let mut seen = BTreeSet::new();
                    let valid = command.parameters.iter().all(|p| matches!(p,
                        Parameter::Named(k, _) if ["MSGTYPE", "MSGF", "MSGID", "ARG1", "ARG2", "ARG3", "ARG4", "ARG5", "ARG6", "ARG7", "ARG8"].contains(&k.as_str()) && seen.insert(k.as_str())))
                        && seen.contains("MSGID");
                    let id = named_param(command, "MSGID")
                        .map(value_to_string)
                        .unwrap_or_default()
                        .to_ascii_uppercase();
                    let mut gap = false;
                    let ordered = (1..=8).all(|i| {
                        if named_param(command, &format!("ARG{i}")).is_some() {
                            !gap
                        } else {
                            gap = true;
                            true
                        }
                    });
                    if !valid
                        || !ordered
                        || id.len() != 7
                        || !id.starts_with("CPF")
                        || !id.as_bytes()[3..].iter().all(u8::is_ascii_digit)
                        || id == "CPF0000"
                        || matches!(named_param(command, "MSGID"), Some(Value::Variable(_)))
                    {
                        return "l400_set_status_cpf(\"CPF0006\");".into();
                    }
                    // Typed response is printed once and retains the call-local CPF.
                    return runtime_command_call(command);
                }
                let mut seen = BTreeSet::new();
                let valid = command.parameters.iter().all(|p| matches!(p, Parameter::Named(k,_) if ["MSG","MSGTYPE","MSGID"].contains(&k.as_str()) && seen.insert(k))) && seen.contains(&"MSG".to_string());
                let id = named_param(command, "MSGID")
                    .map(value_to_string)
                    .unwrap_or_else(|| "CPF9898".into())
                    .to_ascii_uppercase();
                if !valid
                    || !valid_monitor_id(&id)
                    || id == "CPF0000"
                    || matches!(named_param(command, "MSGID"), Some(Value::Variable(_)))
                {
                    return "l400_set_status_cpf(\"CPF0006\");".into();
                }
                return format!(
                    "l400_sndpgmmsg({}); l400_set_status_cpf({});",
                    value_to_c_expr(&first_value(command, "MSG", "")),
                    escape_c_string(&id)
                );
            }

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

fn numeric_condition(condition: &crate::ast::Condition, numeric: &BTreeSet<String>) -> bool {
    use crate::ast::Condition;
    match condition {
        Condition::Logical(_) => false,
        Condition::Relational { left, right, .. } => {
            value_is_numeric(left, numeric) && value_is_numeric(right, numeric)
        }
        Condition::And(left, right) | Condition::Or(left, right) => {
            numeric_condition(left, numeric) || numeric_condition(right, numeric)
        }
        Condition::Not(inner) => numeric_condition(inner, numeric),
    }
}

fn has_numeric_conditions(
    statements: &[crate::ast::Statement],
    numeric: &BTreeSet<String>,
) -> bool {
    statements.iter().any(|statement| match statement {
        crate::ast::Statement::If {
            condition,
            then_branch,
            else_branch,
        } => {
            numeric_condition(condition, numeric)
                || has_numeric_conditions(then_branch, numeric)
                || has_numeric_conditions(else_branch, numeric)
        }
        crate::ast::Statement::While {
            condition, body, ..
        } => numeric_condition(condition, numeric) || has_numeric_conditions(body, numeric),
        _ => false,
    })
}

#[cfg(any(not(feature = "llvm-backend"), test))]
fn condition_to_c(
    condition: &crate::ast::Condition,
    numeric_variables: &BTreeSet<String>,
) -> String {
    use crate::ast::Condition;
    let (left, operator, right) = match condition {
        Condition::Logical(name) => {
            return format!("l400_cl_logical_test(var_{})", sanitize_c_identifier(name));
        }
        Condition::And(left, right) => {
            return format!(
                "(({}) && l400_last_cpf_code()==0 && ({}))",
                condition_to_c(left, numeric_variables),
                condition_to_c(right, numeric_variables)
            );
        }
        Condition::Or(left, right) => {
            return format!(
                "(({}) || (l400_last_cpf_code()==0 && ({})))",
                condition_to_c(left, numeric_variables),
                condition_to_c(right, numeric_variables)
            );
        }
        Condition::Not(inner) => return format!("!({})", condition_to_c(inner, numeric_variables)),
        Condition::Relational {
            left,
            operator,
            right,
        } => (value_to_c_expr(left), operator, value_to_c_expr(right)),
    };
    let numeric_compare = numeric_condition(condition, numeric_variables);
    let (comparison, operation) = match RelationalOperator::parse(operator)
        .expect("CL relational operators are validated by the parser")
    {
        RelationalOperator::Eq => ("==", 0),
        RelationalOperator::Ne => ("!=", 1),
        RelationalOperator::Gt => (">", 2),
        RelationalOperator::Lt => ("<", 3),
        RelationalOperator::Ge => (">=", 4),
        RelationalOperator::Le => ("<=", 5),
    };
    if numeric_compare {
        format!("l400_cl_numeric_test({left}, {right}, {operation})")
    } else {
        format!("strcmp({left}, {right}) {comparison} 0")
    }
}

#[cfg(any(not(feature = "llvm-backend"), test))]
fn generate_execution(command: &crate::ast::Command) -> String {
    if command.name == "RETURN" {
        return "L400_CL_RETURN();".into();
    }
    if command.name == "LEAVE" {
        return "break;".into();
    }
    if command.name == "ITERATE" {
        return "continue;".into();
    }
    if keyed::projection(command) {
        return keyed::call(command);
    }
    if fifo::projection(command) {
        return fifo::call(command);
    }
    if matches!(
        command.name.as_str(),
        "RCVMSG" | "L400WAITMSG" | "SNDRPY" | "DSPMSG" | "L400ACKMSG" | "L400DLTMSG"
    ) || (command.name == "RTVDTAARA" && named_param(command, "CLVAR").is_some())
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

#[cfg(any(not(feature = "llvm-backend"), test))]
fn generate_typed_execution(
    command: &crate::ast::Command,
    numeric_variables: &BTreeSet<String>,
) -> String {
    if command.name == "IF" {
        let (Some(value), Some(then)) =
            (named_param(command, "COND"), named_param(command, "THEN"))
        else {
            return "l400_set_status_cpf(\"CPF0006\");".into();
        };
        let (Ok(condition), Ok(Some(child))) = (
            crate::conditions::parse(value),
            crate::parser::command_from_value(then),
        ) else {
            return "l400_set_status_cpf(\"CPF0006\");".into();
        };
        return format!(
            "{{ int l400_inline_condition=0; if(l400_last_cpf_code()==0) l400_inline_condition={}; if(l400_last_cpf_code()==0 && l400_inline_condition) {{ {} }} }}",
            condition_to_c(&condition, numeric_variables),
            generate_typed_execution(&child, numeric_variables)
        );
    }
    let Some(value) = crate::logical_values::value(command) else {
        return generate_execution(command);
    };
    let Some(Value::Variable(variable)) = named_param(command, "VAR") else {
        return "l400_set_status_cpf(\"CPF0006\");".into();
    };
    let Ok(condition) = crate::logical_values::parse(value) else {
        return "l400_set_status_cpf(\"CPF0006\");".into();
    };
    let id = sanitize_c_identifier(variable);
    let expression = condition_to_c(&condition, numeric_variables);
    let assignment = format!(
        "{{ int l400_logical_value=({expression}); if(l400_last_cpf_code()==0) l400_cl_assign_typed(var_{id},sizeof(var_{id}),l400_logical_value ? \"1\" : \"0\",l400_kind_{id},l400_width_{id},l400_scale_{id}); }}"
    );
    if command.name == "DCL" {
        format!("if(l400_parameter_{id}==0 || argc<=l400_parameter_{id}) {assignment}")
    } else {
        assignment
    }
}

#[cfg(any(not(feature = "llvm-backend"), test))]
fn generate_statement(
    statement: &crate::ast::Statement,
    indent: usize,
    out: &mut Vec<String>,
    numeric_variables: &BTreeSet<String>,
    program_monitors: &[crate::ast::Statement],
    failure_exit: &str,
) {
    let pad = "    ".repeat(indent);
    match statement {
        crate::ast::Statement::Command(command) => {
            let line = generate_typed_execution(command, numeric_variables);
            if !line.is_empty() {
                out.push(format!(
                    "{pad}if (l400_last_cpf_code() != 0) {failure_exit};"
                ));
                out.push(format!("{pad}l400_clear_status();"));
                out.push(format!("{pad}{line}"));
            }
        }
        crate::ast::Statement::If {
            condition,
            then_branch,
            else_branch,
        } => {
            let exact = numeric_condition(condition, numeric_variables);
            if exact {
                out.push(format!("{pad}{{ int l400_condition=0;"));
                out.push(format!(
                    "{pad}if (l400_last_cpf_code()==0) l400_condition={};",
                    condition_to_c(condition, numeric_variables)
                ));
                out.push(format!(
                    "{pad}if (l400_last_cpf_code()==0) {{ if (l400_condition) {{"
                ));
            } else {
                out.push(format!(
                    "{pad}if ({}) {{",
                    condition_to_c(condition, numeric_variables)
                ));
            }
            generate_statements(
                then_branch,
                indent + 1,
                out,
                numeric_variables,
                program_monitors,
                failure_exit,
            );
            if else_branch.is_empty() {
                out.push(format!("{pad}}}"));
            } else {
                out.push(format!("{pad}}} else {{"));
                generate_statements(
                    else_branch,
                    indent + 1,
                    out,
                    numeric_variables,
                    program_monitors,
                    failure_exit,
                );
                out.push(format!("{pad}}}"));
            }
            if exact {
                out.push(format!("{pad}}} }}"));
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
                out.push(format!(
                    "{pad}    {}",
                    generate_typed_execution(exec, numeric_variables)
                ));
            }
            out.push(format!("{pad}}}"));
        }
        crate::ast::Statement::While {
            condition,
            body,
            until,
        } => {
            let exact = numeric_condition(condition, numeric_variables);
            let expression = condition_to_c(condition, numeric_variables);
            if exact {
                let test = if *until {
                    "l400_condition"
                } else {
                    "!l400_condition"
                };
                out.push(format!("{pad}while (1) {{"));
                out.push(format!("{pad}    if(l400_last_cpf_code()!=0) break;"));
                out.push(format!("{pad}    int l400_condition={expression};"));
                out.push(format!(
                    "{pad}    if(l400_last_cpf_code()!=0 || {test}) break;"
                ));
            } else {
                let test = if *until {
                    format!("!({expression})")
                } else {
                    expression
                };
                out.push(format!("{pad}while ({test}) {{"));
            }
            generate_statements(
                body,
                indent + 1,
                out,
                numeric_variables,
                program_monitors,
                failure_exit,
            );
            out.push(format!("{pad}}}"));
        }
    }
}

// Command monitors are adjacent siblings. A program monitor is declared in the
// initial PGM/DCL section and applies throughout nested control flow.
#[cfg(any(not(feature = "llvm-backend"), test))]
fn generate_statements(
    statements: &[crate::ast::Statement],
    indent: usize,
    out: &mut Vec<String>,
    numeric: &BTreeSet<String>,
    program: &[crate::ast::Statement],
    failure_exit: &str,
) {
    let mut i = 0;
    let pad = "    ".repeat(indent);
    while i < statements.len() {
        let compound_monitored = matches!(
            statements[i],
            crate::ast::Statement::If { .. } | crate::ast::Statement::While { .. }
        ) && statements
            .get(i + 1)
            .is_some_and(|s| matches!(s, crate::ast::Statement::MonMsg { .. }));
        let label = format!("l400_monitor_{}_{}", indent, out.len());
        let nested_exit = format!("goto {label}");
        generate_statement(
            &statements[i],
            indent,
            out,
            numeric,
            if compound_monitored { &[] } else { program },
            if compound_monitored {
                &nested_exit
            } else {
                failure_exit
            },
        );
        if compound_monitored {
            out.push(format!("{pad}{label}:;"));
        }
        i += 1;
        // One handler only: a handler failure propagates, never falls through
        // to another monitor or repeats the original command.
        if i < statements.len() && matches!(statements[i], crate::ast::Statement::MonMsg { .. }) {
            out.push(format!("{pad}if (l400_last_cpf_code() != 0) {{"));
            let mut first = true;
            while i < statements.len() {
                let crate::ast::Statement::MonMsg { msgid, exec } = &statements[i] else {
                    break;
                };
                out.push(format!(
                    "{pad}{}if (l400_status_matches_cpf({})) {{",
                    if first { "" } else { "else " },
                    escape_c_string(&msgid.to_ascii_uppercase())
                ));
                out.push(format!("{pad}    l400_clear_status();"));
                if let Some(exec) = exec {
                    out.push(format!(
                        "{pad}    {}",
                        generate_typed_execution(exec, numeric)
                    ));
                }
                out.push(format!("{pad}}}"));
                first = false;
                i += 1;
            }
            out.push(format!("{pad}else {{"));
            generate_program_monitors(program, indent + 1, out, numeric);
            out.push(format!(
                "{pad}}}
{pad}}}"
            ));
        } else {
            generate_program_monitors(program, indent, out, numeric);
        }
        out.push(format!(
            "{pad}if (l400_last_cpf_code() != 0) {failure_exit};"
        ));
    }
}
#[cfg(any(not(feature = "llvm-backend"), test))]
fn generate_program_monitors(
    program: &[crate::ast::Statement],
    indent: usize,
    out: &mut Vec<String>,
    numeric_variables: &BTreeSet<String>,
) {
    let pad = "    ".repeat(indent);
    for (index, statement) in program.iter().enumerate() {
        let crate::ast::Statement::MonMsg { msgid, exec } = statement else {
            continue;
        };
        out.push(format!(
            "{pad}{}if (l400_status_matches_cpf({})) {{",
            if index == 0 { "" } else { "else " },
            escape_c_string(&msgid.to_ascii_uppercase())
        ));
        out.push(format!("{pad}    l400_clear_status();"));
        if let Some(exec) = exec {
            out.push(format!(
                "{pad}    {}",
                generate_typed_execution(exec, numeric_variables)
            ));
        }
        out.push(format!("{pad}}}"));
    }
}

#[cfg(test)]
mod logical_value_tests {
    use super::assignment::tests::program;

    #[test]
    fn logical_assignment_uses_exact_numeric_and_lexical_character_comparisons() {
        let source = "PGM\nDCL VAR(&A) TYPE(*DEC) LEN(20 2) VALUE(9007199254740992.03)\nDCL VAR(&B) TYPE(*DEC) LEN(20 2) VALUE(9007199254740992.02)\nDCL VAR(&C) TYPE(*CHAR) LEN(2) VALUE('10')\nDCL VAR(&D) TYPE(*CHAR) LEN(2) VALUE('2')\nDCL VAR(&F) TYPE(*LGL) VALUE(&A *GT &B *AND &C *LT &D)\nSNDPGMMSG MSG('BEGIN')\nSNDPGMMSG MSG(&F)\nSNDPGMMSG MSG('END')\nENDPGM";
        let (ok, output) = program(source, &[]);
        assert!(ok && output.contains("BEGIN\n1\nEND"), "{output}");
    }

    #[test]
    fn errors_under_not_or_preserve_old_value_and_short_circuit_skips_uninitialized_flags() {
        for (expression, expected, caught) in [
            ("*NOT &U", "1", true),
            ("*NOT &U *OR &F", "1", true),
            ("&U *OR &F", "1", true),
            ("&F *OR &U", "1", false),
            ("*NOT &F *AND &U", "0", false),
        ] {
            let source = format!(
                "PGM\nDCL VAR(&F) TYPE(*LGL) VALUE(1)\nIF COND(1 *EQ 0) THEN(DO)\nDCL VAR(&U) TYPE(*LGL)\nENDDO\nCHGVAR VAR(&F) VALUE({expression})\nMONMSG MSGID(CPF0006) EXEC(SNDPGMMSG MSG('CAUGHT'))\nSNDPGMMSG MSG('BEGIN')\nSNDPGMMSG MSG(&F)\nSNDPGMMSG MSG('END')\nENDPGM"
            );
            let (ok, output) = program(&source, &[]);
            assert!(
                ok && output.contains(&format!("BEGIN\n{expected}\nEND")),
                "{expression}: {output}"
            );
            assert_eq!(
                output.matches("CAUGHT").count(),
                usize::from(caught),
                "{output}"
            );
        }
    }

    #[test]
    fn supplied_logical_parameter_skips_default_and_self_alias_stages_before_commit() {
        let source = "PGM PARM(&F)\nDCL VAR(&F) TYPE(*LGL) VALUE(*NOT &F)\nMONMSG MSGID(CPF0006) EXEC(SNDPGMMSG MSG('CAUGHT'))\nCHGVAR VAR(&F) VAL(*NOT &F)\nSNDPGMMSG MSG('BEGIN')\nSNDPGMMSG MSG(&F)\nSNDPGMMSG MSG('END')\nENDPGM";
        let (ok, output) = program(source, &["1"]);
        assert!(
            ok && output.contains("BEGIN\n0\nEND") && !output.contains("CAUGHT"),
            "{output}"
        );
        let absent_source =
            source.replace("MONMSG MSGID(CPF0006) EXEC(SNDPGMMSG MSG('CAUGHT'))\n", "");
        let (ok, output) = program(&absent_source, &[]);
        assert!(
            !ok && !output.contains("CAUGHT") && !output.contains("BEGIN"),
            "{output}"
        );
    }

    #[test]
    fn adjacent_and_program_monitor_exec_retain_numeric_type_context() {
        for monitor in ["adjacent", "program"] {
            let declarations = "PGM\nDCL VAR(&A) TYPE(*DEC) LEN(4 2) VALUE(1.00)\nDCL VAR(&B) TYPE(*DEC) LEN(4 2) VALUE(1)\nDCL VAR(&F) TYPE(*LGL) VALUE(0)\n";
            let handler = "MONMSG MSGID(CPF0006) EXEC(CHGVAR VAR(&F) VALUE(&A *EQ &B))\n";
            let source = format!(
                "{declarations}{}CHGVAR VAR(&A) VALUE(bad)\n{}SNDPGMMSG MSG('BEGIN')\nSNDPGMMSG MSG(&F)\nSNDPGMMSG MSG('END')\nENDPGM",
                if monitor == "program" { handler } else { "" },
                if monitor == "adjacent" { handler } else { "" }
            );
            let (ok, output) = program(&source, &[]);
            assert!(
                ok && output.contains("BEGIN\n1\nEND"),
                "{monitor}: {output}"
            );
        }
    }
}

#[cfg(any(not(feature = "llvm-backend"), test))]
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

/// Receipt-specific constraints supplement the private scalar declaration specs.
/// Preserve CHAR/DEC behavior and require whole typed logical/decimal receipts.
fn data_area_destinations(
    ast: &crate::ast::Program,
) -> Result<std::collections::BTreeMap<String, usize>, String> {
    let mut targets = std::collections::BTreeMap::new();
    for command in &ast.commands {
        if command.name != "RTVDTAARA" || named_param(command, "CLVAR").is_none() {
            continue;
        }
        let Some(Value::Variable(target)) = named_param(command, "CLVAR") else {
            return Err(
                "RTVDTAARA CLVAR requires a declared local *CHAR, *DEC or *LGL variable".into(),
            );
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
        if matches!(named_param(declaration,"TYPE"),Some(Value::Keyword(kind)) if kind=="*LGL") {
            if named_param(command, "POS").is_some() || named_param(command, "LEN").is_some() {
                return Err(
                    "Logical RTVDTAARA requires the whole area; POS/LEN are not accepted".into(),
                );
            }
            if inquiry_call(command).contains("This inquiry form is not implemented") {
                return Err("Logical RTVDTAARA requires unique keywords and a destination distinct from inputs".into());
            }
            targets.insert(target, 1);
            continue;
        }
        if matches!(named_param(declaration,"TYPE"),Some(Value::Keyword(kind)|Value::StringLiteral(kind)) if kind=="*DEC")
        {
            data_area::specification(declaration)?;
            if named_param(command, "POS").is_some() || named_param(command, "LEN").is_some() {
                return Err(
                    "Decimal RTVDTAARA requires the whole area; POS/LEN are not accepted".into(),
                );
            }
            if inquiry_call(command).contains("This inquiry form is not implemented") {
                return Err(
                    "RTVDTAARA requires unique keywords and a destination distinct from inputs"
                        .into(),
                );
            }
            // Retain the historical numeric-text storage; precision constrains
            // this receipt, not every DCL/CHGVAR operation or a public ABI.
            targets.insert(target, 1023);
            continue;
        }
        if !matches!(named_param(declaration,"TYPE"),Some(Value::Keyword(kind)|Value::StringLiteral(kind)) if kind=="*CHAR")
        {
            return Err(format!(
                "RTVDTAARA CLVAR &{target} requires TYPE(*CHAR), TYPE(*LGL) or TYPE(*DEC) LEN(precision scale)"
            ));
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

#[cfg(any(not(feature = "llvm-backend"), test))]
fn generate_c_backend(source_path: &str, ast: &crate::ast::Program) -> String {
    generate_c_entry(source_path, ast, None)
}

#[cfg(any(not(feature = "llvm-backend"), test))]
fn generate_c_entry(source_path: &str, ast: &crate::ast::Program, entry: Option<&str>) -> String {
    let finish = if entry.is_some() {
        "l400_last_cpf_code"
    } else {
        "l400_finish_program"
    };
    let failure_exit = format!("return {finish}()");
    let mut body = Vec::new();
    let banner = format!(
        "l400_sndpgmmsg({});",
        escape_c_string(&format!(
            "[clc] Ejecutando programa CL compilado desde {source_path}"
        ))
    );
    if entry.is_none() {
        body.push(banner.clone());
    }

    let declared_variables = collect_declared_variables(ast);
    let numeric_variables = collect_numeric_variables(ast);
    for (index, parameter) in ast.parameters.iter().enumerate() {
        let var = sanitize_c_identifier(parameter);
        let position = index + 1;
        body.push(format!(
            "if (argc > {position} && !l400_cl_assign_typed(var_{var}, sizeof(var_{var}), argv[{position}], l400_kind_{var}, l400_width_{var}, l400_scale_{var})) {failure_exit};"
        ));
    }

    if entry.is_some() {
        body.push(banner);
    }

    let mut program_monitors = Vec::new();
    let mut executable = Vec::new();
    let mut initial = true;
    for statement in &ast.statements {
        match statement {
            crate::ast::Statement::MonMsg { .. } if initial => {
                program_monitors.push(statement.clone())
            }
            crate::ast::Statement::Command(c)
                if initial && matches!(c.name.as_str(), "PGM" | "DCL") =>
            {
                executable.push(statement.clone())
            }
            _ => {
                initial = false;
                executable.push(statement.clone());
            }
        }
    }
    generate_statements(
        &executable,
        1,
        &mut body,
        &numeric_variables,
        &program_monitors,
        &failure_exit,
    );
    generate_program_monitors(&program_monitors, 1, &mut body, &numeric_variables);

    let mut data_area_targets = data_area_destinations(ast).unwrap_or_default();
    data_area_targets.extend(fifo::destinations(ast).unwrap_or_default());
    data_area_targets.extend(keyed::destinations(ast).unwrap_or_default());
    let scalar_specs = crate::declarations::specs(ast);
    let declarations = declared_variables
        .iter()
        .map(|var| {
            let spec = scalar_specs.get(var).copied().unwrap_or(crate::declarations::Spec::Legacy);
            let capacity = data_area_targets.get(var).map_or(spec.capacity(), |length| length + 1);
            let index = parameters::index(ast, var);
            let (kind, width, scale) = spec.tags();
            format!("    char var_{var}[{capacity}] = \"\";\n    enum {{ l400_parameter_{var} = {index}, l400_kind_{var} = {kind}, l400_width_{var} = {width}, l400_scale_{var} = {scale} }};")
        })
        .collect::<Vec<_>>()
        .join("\n")
        + &data_area::metadata(ast);

    let helpers = format!(
        "{}\n{}\n{}\n{}",
        assignment::C_SOURCE,
        if has_numeric_conditions(&ast.statements, &numeric_variables)
            || ast.commands.iter().filter(|c| c.name == "IF").any(|c| {
                named_param(c, "COND")
                    .and_then(|v| crate::conditions::parse(v).ok())
                    .is_some_and(|condition| numeric_condition(&condition, &numeric_variables))
            })
            || arithmetic::used(ast)
            || crate::logical_values::used(ast)
        {
            numeric::C_SOURCE
        } else {
            ""
        },
        if data_area::metadata(ast).is_empty() {
            ""
        } else {
            data_area::C_SOURCE
        },
        if arithmetic::used(ast) {
            arithmetic::C_SOURCE
        } else {
            ""
        },
    );

    let signature = entry.map_or_else(
        || "int main(int argc, char** argv)".to_owned(),
        |name| format!("uint32_t {name}(uint32_t count, const char *const *arguments)"),
    );
    let prologue = entry
        .map(|name| module::prologue(name, ast.parameters.len()))
        .unwrap_or_default();
    let module_header = if entry.is_some() { module::HEADER } else { "" };
    format!(
        "#include <stdio.h>\n\
         #include <string.h>\n\
         #include <stdlib.h>\n\
         extern void l400_sndpgmmsg(const char*);\n\
         extern unsigned int l400_finish_program(void);\n\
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
         {module_header}\n\
         {}\n\
         #define L400_CL_RETURN() return {finish}()\n\
         {signature} {{\n{}\n    {prologue}\n    {}\n    {failure_exit};\n}}\n\
         #undef L400_CL_RETURN\n",
        helpers,
        declarations,
        body.join("\n    ")
    )
}

impl Compiler {
    pub(crate) fn prepare_source(source_path: &str) -> Result<crate::ast::Program, String> {
        // 1. Leer fuente CL
        let source_code = fs::read_to_string(source_path)
            .map_err(|e| format!("Error leyendo el archivo fuente: {}", e))?;

        // 2. Parsear código CL (Pest -> AST)
        let ast =
            parse_file(&source_code).map_err(|e| format!("Error de Análisis Sintáctico: {}", e))?;

        parameters::validate(&ast)?;
        data_area_destinations(&ast)?;
        fifo::destinations(&ast)?;
        keyed::destinations(&ast)?;

        validate_monitors(&ast.statements)?;
        Ok(ast)
    }

    pub fn compile(source_path: &str, output_path: &str) -> Result<(), String> {
        let ast = Self::prepare_source(source_path)?;
        Self::emit_prepared(source_path, &ast, output_path)
    }

    pub(crate) fn emit_prepared(
        source_path: &str,
        ast: &crate::ast::Program,
        output_path: &str,
    ) -> Result<(), String> {
        println!(
            "AST procesado exitosamente: {} comandos",
            ast.commands.len()
        );

        // 3. Generar código objeto
        #[cfg(feature = "llvm-backend")]
        {
            let _ = source_path;
            if ast
                .commands
                .iter()
                .any(|command| matches!(command.name.as_str(), "LEAVE" | "ITERATE"))
            {
                return Err(
                    "CL control transfers require the C backend; LLVM lowering is not implemented"
                        .into(),
                );
            }
            if ast.commands.iter().any(|command| {
                command.name == "IF"
                    && named_param(command, "THEN")
                        .and_then(|value| crate::parser::command_from_value(value).ok().flatten())
                        .is_some_and(|child| child.name == "IF")
            }) && crate::codegen::validate_closed_program(ast).is_err()
            {
                return Err(
                    "Nested inline IF requires the C backend; LLVM lowering is not implemented"
                        .into(),
                );
            }
            if crate::logical_values::used(ast) {
                return Err(
                    "Logical VALUE requires the C backend; LLVM lowering is not implemented".into(),
                );
            }
            if arithmetic::used(ast) {
                return Err("Assignment arithmetic requires the C backend; LLVM lowering is not implemented".into());
            }
            if crate::conditions::has_composition(&ast.statements)
                && crate::codegen::validate_closed_program(ast).is_err()
            {
                return Err("Logical condition composition requires the C backend; LLVM lowering is not implemented".into());
            }
            if crate::declarations::specs(ast).values().any(|spec| {
                !matches!(
                    spec,
                    crate::declarations::Spec::Legacy | crate::declarations::Spec::Character(_)
                )
            }) {
                return Err("Non-character scalar declaration bounds require the C backend; LLVM lowering is not implemented".into());
            }
            if has_numeric_conditions(&ast.statements, &collect_numeric_variables(ast))
                && crate::codegen::validate_closed_program(ast).is_err()
            {
                return Err("Exact numeric conditions require the C backend; LLVM lowering is not implemented".into());
            }
            if ast.commands.iter().any(|command|fifo::projection(command) || keyed::projection(command) || matches!(command.name.as_str(),"RCVMSG"|"L400WAITMSG"|"SNDRPY"|"DSPMSG"|"L400ACKMSG"|"L400DLTMSG"|"L400RTNMSG"|"CRTMSGQ"|"DLTMSGQ") || (command.name=="RTVDTAARA" && named_param(command,"CLVAR").is_some()) || (command.name=="SNDPGMMSG" && (named_param(command,"MSGF").is_some() || named_param(command,"MSGID").is_some() || named_param(command,"TOMSGQ").is_some() || matches!(named_param(command,"MSGTYPE"),Some(Value::Keyword(kind)|Value::StringLiteral(kind)) if kind.eq_ignore_ascii_case("*INQ") || kind.eq_ignore_ascii_case("*ESCAPE"))))) {
                return Err("Authenticated messages require the C backend; LLVM lowering is not implemented".into());
            }
            use crate::codegen::CodeGenerator;
            use inkwell::context::Context;
            let context = Context::create();
            let codegen = CodeGenerator::new(&context, "cl_module");
            codegen.generate_program(ast)?;
            codegen.emit_object_file(output_path)?;
        }

        #[cfg(not(feature = "llvm-backend"))]
        {
            Self::emit_c_object(source_path, ast, output_path, None)?;
        }

        Ok(())
    }

    pub(crate) fn emit_module_prepared(
        source_path: &str,
        ast: &crate::ast::Program,
        output_path: &str,
        entry: &str,
    ) -> Result<(), String> {
        module::entry_name(entry)?;
        if ast.parameters.len() > 64 {
            return Err("CL text-v1 module permits at most 64 parameters".into());
        }
        #[cfg(feature = "llvm-backend")]
        {
            let _ = (source_path, output_path);
            Err(
                "CL text-v1 modules require the C backend; LLVM module lowering is not implemented"
                    .into(),
            )
        }
        #[cfg(not(feature = "llvm-backend"))]
        {
            Self::emit_c_object(source_path, ast, output_path, Some(entry))
        }
    }

    #[cfg(not(feature = "llvm-backend"))]
    fn emit_c_object(
        source_path: &str,
        ast: &crate::ast::Program,
        output_path: &str,
        entry: Option<&str>,
    ) -> Result<(), String> {
        // Sin backend LLVM: emitir código C nativo
        println!(">> Emitiendo código nativo vía backend C.");
        use std::io::Write;
        let c_code = match entry {
            Some(name) => generate_c_entry(source_path, ast, Some(name)),
            None => generate_c_backend(source_path, ast),
        };
        let c_file = format!("{}.tmp.c", output_path);
        let mut f = fs::File::create(&c_file)
            .map_err(|e| format!("Error creando archivo C temporal: {}", e))?;
        f.write_all(c_code.as_bytes())
            .map_err(|e| format!("Error escribiendo archivo C: {}", e))?;

        let c_compiler = if std::process::Command::new("clang")
            .arg("--version")
            .output()
            .is_ok_and(|output| output.status.success())
        {
            "clang"
        } else {
            "cc"
        };

        let mut command = std::process::Command::new(c_compiler);
        command.arg(&c_file).arg("-c");
        if entry.is_some() {
            command.arg("-fPIC");
        }
        let status = command
            .arg("-o")
            .arg(output_path)
            .status()
            .map_err(|e| format!("Error ejecutando {}: {}", c_compiler, e))?;

        let _ = fs::remove_file(&c_file);

        if !status.success() {
            return Err(format!("{c_compiler} falló al compilar el backend C"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::{Command, Condition, Parameter, Program, Statement, Value};

    #[test]
    fn all_relational_aliases_keep_numeric_and_character_truth_values() {
        let mut source = "PGM\nDCL VAR(&A) TYPE(*DEC)\nDCL VAR(&B) TYPE(*DEC)\nDCL VAR(&C) TYPE(*CHAR)\nDCL VAR(&D) TYPE(*CHAR)\nDCL VAR(&FLAG) TYPE(*CHAR)\n".to_string();
        for (aliases, numeric, character) in [
            (
                ["*EQ", "EQ", "="],
                [(2, 2, true), (2, 3, false)],
                [("a", "a", true), ("a", "b", false)],
            ),
            (
                ["*NE", "NE", "<>"],
                [(2, 3, true), (2, 2, false)],
                [("a", "b", true), ("a", "a", false)],
            ),
            (
                ["*GT", "GT", ">"],
                [(3, 2, true), (2, 3, false)],
                [("2", "10", true), ("10", "2", false)],
            ),
            (
                ["*LT", "LT", "<"],
                [(2, 3, true), (3, 2, false)],
                [("10", "2", true), ("2", "10", false)],
            ),
            (
                ["*GE", "GE", ">="],
                [(2, 2, true), (1, 2, false)],
                [("a", "a", true), ("a", "b", false)],
            ),
            (
                ["*LE", "LE", "<="],
                [(2, 2, true), (3, 2, false)],
                [("a", "a", true), ("b", "a", false)],
            ),
        ] {
            for operator in aliases {
                for (a, b, expected) in numeric {
                    source.push_str(&format!("CHGVAR VAR(&A) VALUE({a})\nCHGVAR VAR(&B) VALUE({b})\nCHGVAR VAR(&FLAG) VALUE(0)\nIF COND(&A {operator} &B) THEN(CHGVAR VAR(&FLAG) VALUE(1))\nIF COND(&FLAG *NE '{value}') THEN(SNDPGMMSG MSG('BAD_NUMERIC_ALIAS') MSGTYPE(*ESCAPE))\n",value=u8::from(expected)));
                }
                for (a, b, expected) in character {
                    source.push_str(&format!("CHGVAR VAR(&C) VALUE('{a}')\nCHGVAR VAR(&D) VALUE('{b}')\nCHGVAR VAR(&FLAG) VALUE(0)\nIF COND(&C {operator} &D) THEN(CHGVAR VAR(&FLAG) VALUE(1))\nIF COND(&FLAG *NE '{value}') THEN(SNDPGMMSG MSG('BAD_CHARACTER_ALIAS') MSGTYPE(*ESCAPE))\n",value=u8::from(expected)));
                }
            }
        }
        source.push_str("ENDPGM\n");
        let (success, text) = assignment::tests::program(&source, &[]);
        assert!(success, "{text}");
    }

    fn program_from_commands(commands: Vec<Command>) -> Program {
        Program {
            statements: commands.iter().cloned().map(Statement::Command).collect(),
            commands,
            parameters: Vec::new(),
        }
    }

    #[test]
    fn escape_rejects_routing_and_invalid_id_without_output_effect() {
        for extra in [
            "TOMSGQ(QSYS/QSYSOPR)",
            "MSGF(QGPL/F)",
            "KEY(a)",
            "MSGID(CPF0000)",
            "MSGID(APP0001)",
            "MSGID(&ID)",
        ] {
            let ast = crate::parser::parse_file(&format!(
                "PGM\nDCL VAR(&ID) TYPE(*CHAR)\nSNDPGMMSG MSG('effect') MSGTYPE(*ESCAPE) {extra}\nENDPGM\n"
            ))
            .unwrap();
            let code = generate_c_backend("escape.clp", &ast);
            assert!(code.contains("CPF0006"), "{extra}");
            assert!(!code.contains("l400_sndpgmmsg(\"effect\")"), "{extra}");
        }
    }
    #[test]
    fn msgf_escape_uses_typed_runtime_and_rejects_ambiguous_shapes_before_effects() {
        let ast = crate::parser::parse_file("PGM\nDCL VAR(&A) TYPE(*CHAR) LEN(30)\nSNDPGMMSG MSGF(QGPL/DEFS) MSGID(CPF1234) MSGTYPE(*ESCAPE) ARG1(&A)\nENDPGM\n").unwrap();
        let code = generate_c_backend("msgf.clp", &ast);
        assert!(code.contains("l400_command_keywords(\"SNDPGMMSG\""));
        assert!(code.contains("\"ARG1\""));
        for extra in ["MSG(x)", "KEY(x)", "TOMSGQ(QGPL/Q)", "ARG2(gap)", "SEV(1)"] {
            let ast = crate::parser::parse_file(&format!(
                "PGM\nSNDPGMMSG MSGF(QGPL/DEFS) MSGID(CPF1234) MSGTYPE(*ESCAPE) {extra}\nENDPGM\n"
            ))
            .unwrap();
            let code = generate_c_backend("invalid.clp", &ast);
            assert!(code.contains("CPF0006"), "{extra}");
            assert!(
                !code.contains("l400_command_keywords(\"SNDPGMMSG\""),
                "{extra}"
            );
        }
        assert!(crate::parser::parse_file("PGM\nSNDPGMMSG MSGF(QGPL/DEFS) MSGID(CPF1234) MSGTYPE(*ESCAPE) MSGID(CPF1234)\nENDPGM\n").is_err());
        for id in ["CPF0000", "CPF12AB", "APP1234", "&ID"] {
            let ast = crate::parser::parse_file(&format!("PGM\nDCL VAR(&ID) TYPE(*CHAR)\nSNDPGMMSG MSGF(QGPL/DEFS) MSGID({id}) MSGTYPE(*ESCAPE)\nENDPGM\n")).unwrap();
            let code = generate_c_backend("invalid.clp", &ast);
            assert!(code.contains("CPF0006"));
            assert!(!code.contains("l400_command_keywords(\"SNDPGMMSG\""));
        }
    }
    #[test]
    fn native_escape_monitors_precedence_program_fallback_and_uncaught_stop() {
        let dir = std::env::temp_dir().join(format!(
            "l400-cl-escape-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&dir).unwrap();
        let stub = r#"#include <stdio.h>
#include <string.h>
#include <stdbool.h>
static char code[8];
void l400_sndpgmmsg(const char*s){puts(s);}
unsigned int l400_last_cpf_code(void){return code[0]?1:0;}
void l400_clear_status(void){code[0]=0;}
void l400_set_status_cpf(const char*s){snprintf(code,8,"%s",s);}
bool l400_status_matches_cpf(const char*s){return code[0]&&(!strcmp(s,"CPF0000")||!strcmp(code,s));}
unsigned int l400_finish_program(void){if(code[0]){printf("RETURN:%s\n",code);return 1;}return 0;}
"#;
        for (index, local, program, expected, success) in [
            (0, "CPF12AB", "CPF0000", "LOCAL", true),
            (1, "CPF0001", "CPF12AB", "PROGRAM", true),
            (2, "CPF0001", "CPF0002", "RETURN:CPF12AB", false),
            (3, "CPF0000", "CPF12AB", "LOCAL", true),
            (4, "CPF0001", "CPF0002", "RETURN:CPF12AB", false),
        ] {
            let src = format!(
                "PGM\nMONMSG MSGID({program}) EXEC(SNDPGMMSG MSG('PROGRAM'))\nSNDPGMMSG MSG('EFFECT') MSGTYPE(*ESCAPE) MSGID(CPF12AB)\nMONMSG MSGID({local}) EXEC(SNDPGMMSG MSG('LOCAL'))\nSNDPGMMSG MSG('AFTER')\nENDPGM\n"
            );
            let src = if index == 3 {
                src.replace("SNDPGMMSG MSG('EFFECT') MSGTYPE(*ESCAPE) MSGID(CPF12AB)","IF COND('1' *EQ '1') THEN(DO)\nSNDPGMMSG MSG('EFFECT') MSGTYPE(*ESCAPE) MSGID(CPF12AB)\nSNDPGMMSG MSG('SKIPPED')\nENDDO")
            } else if index == 4 {
                src.replace("SNDPGMMSG MSG('EFFECT') MSGTYPE(*ESCAPE) MSGID(CPF12AB)","DOWHILE COND('1' *EQ '1')\nSNDPGMMSG MSG('EFFECT') MSGTYPE(*ESCAPE) MSGID(CPF12AB)\nSNDPGMMSG MSG('SKIPPED')\nENDDO")
            } else {
                src
            };
            let ast = crate::parser::parse_file(&src).unwrap();
            let path = dir.join(format!("case{index}.c"));
            std::fs::write(
                &path,
                format!("{}\n{}", generate_c_backend("test.clp", &ast), stub),
            )
            .unwrap();
            let exe = dir.join(format!("case{index}"));
            let built = std::process::Command::new("cc")
                .args(["-Werror", "-o"])
                .arg(&exe)
                .arg(&path)
                .output()
                .unwrap();
            assert!(
                built.status.success(),
                "{}",
                String::from_utf8_lossy(&built.stderr)
            );
            let output = std::process::Command::new(&exe).output().unwrap();
            let text = String::from_utf8(output.stdout).unwrap();
            assert_eq!(output.status.success(), success, "{text}");
            assert!(text.lines().any(|l| l == expected), "{text}");
            assert_eq!(text.lines().filter(|l| *l == "EFFECT").count(), 1);
            assert_eq!(text.lines().any(|l| l == "AFTER"), success);
            assert!(!text.lines().any(|l| l == "SKIPPED"));
            if expected == "LOCAL" {
                assert!(!text.lines().any(|l| l == "PROGRAM"));
            }
            if expected == "PROGRAM" {
                assert!(!text.lines().any(|l| l == "LOCAL"));
            }
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn message_severity_is_forwarded_only_by_authenticated_inline_transport() {
        let ast=crate::parser::parse_file("PGM\nSNDPGMMSG TOMSGQ(QSYS/OPR) MSGTYPE(*INFO) KEY(severity) MSG(text) SEV(99)\nENDPGM\n").unwrap();
        let code = generate_c_backend("severity.clp", &ast);
        assert!(code.contains("l400_command_keywords_silent(\"SNDPGMMSG\""));
        assert!(code.contains("\"SEV\""));
        assert!(!code.contains("This inquiry form is not implemented"));
        for source in [
            "SNDPGMMSG MSG(text) MSGTYPE(*INFO) SEV(99)",
            "SNDPGMMSG MSG(text) MSGTYPE(*ESCAPE) SEV(99)",
            "SNDPGMMSG MSGF(QGPL/DEFS) MSGID(APP0001) TOMSGQ(QSYS/OPR) KEY(definition) SEV(99)",
        ] {
            let ast = crate::parser::parse_file(&format!("PGM\n{source}\nENDPGM\n")).unwrap();
            let command = ast.commands.iter().find(|c| c.name == "SNDPGMMSG").unwrap();
            let code = generate_execution(command);
            assert!(code.contains("CPF0006"), "{source}");
            assert!(!code.contains("l400_command_keywords_silent(\"SNDPGMMSG\""));
        }
    }
    #[test]
    fn message_administration_uses_authenticated_keyword_bridge() {
        for command in ["L400ACKMSG", "L400DLTMSG"] {
            let ast = crate::parser::parse_file(&format!(
                "PGM\n{command} MSGQ(QSYS/QSYSOPR) MSGKEY(42) KEY(operation)\nENDPGM\n"
            ))
            .unwrap();
            let code = super::generate_c_backend("message-administration.clp", &ast);
            assert!(code.contains(&format!("l400_command_keywords(\"{command}\"")));
            assert!(code.contains("\"MSGKEY\""));
            assert!(!code.contains("system("));
        }
    }
    #[test]
    fn definition_variables_compile_with_character_values_and_runtime_dispatch() {
        let ast = crate::parser::parse_file("PGM\nDCL VAR(&NAME) TYPE(*CHAR) LEN(32) VALUE('José')\nSNDPGMMSG MSGF(QGPL/DEFS) MSGID(APP0003) ARG1(&NAME) ARG2('東京 {1}') TOMSGQ(QSYS/QSYSOPR) KEY(utf8)\nENDPGM\n").unwrap();
        let code = generate_c_backend("utf8.clp", &ast);
        assert!(code.contains("ARG1"));
        assert!(code.contains("ARG2"));
        assert!(code.contains("l400_command_keywords"));
    }
    #[test]
    fn sndpgmmsg_rejects_inquiry_escape_and_parameters_instead_of_ignoring_them() {
        let message = Parameter::Named("MSG".into(), Value::StringLiteral("Continue?".into()));
        for extra in [
            Parameter::Named("MSGTYPE".into(), Value::Keyword("*INQ".into())),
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
                    condition: Condition::Relational {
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
                    condition: Condition::Relational {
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
                    condition: Condition::Relational {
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
        assert!(code.contains("l400_cl_assign_typed(var_COUNT"));
        assert!(code.contains("l400_cl_numeric_test(var_COUNT, \"3\", 3)"));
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
                    condition: Condition::Relational {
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
    fn receive_bridge_clears_distinct_outputs_and_never_uses_local_fallback() {
        let ast=crate::parser::parse_file("PGM\nDCL VAR(&TEXT) TYPE(*CHAR) LEN(128)\nDCL VAR(&STATE) TYPE(*CHAR) LEN(32)\nRCVMSG MSGQ(QSYS/FIXMSG) RMV(*NO) WAIT(0) MSG(&TEXT) STATE(&STATE)\nENDPGM\n").unwrap();
        let command = ast.commands.iter().find(|c| c.name == "RCVMSG").unwrap();
        let code = generate_execution(command);
        assert!(code.contains("l400_command_keywords_silent"));
        assert!(code.contains("var_TEXT[0]=0"));
        assert!(code.contains("var_STATE[0]=0"));
        assert!(code.contains("l400_result_cstring(0,0,6"));
        assert!(!code.contains("l400_runtime_configured"));
        let mut alias = command.clone();
        alias.parameters.push(Parameter::Named(
            "RPY".into(),
            Value::Variable("TEXT".into()),
        ));
        assert!(generate_execution(&alias).contains("CPF0006"));
    }
    #[test]
    fn filtered_receive_forwards_selection_and_rejects_output_alias() {
        let ast=crate::parser::parse_file("PGM\nDCL VAR(&TYPE) TYPE(*CHAR) LEN(32) VALUE('*INFO')\nDCL VAR(&TEXT) TYPE(*CHAR) LEN(128)\nRCVMSG MSGQ(QSYS/FIXMSG) MSGTYPE(&TYPE) ATTENDED(*NO) MSG(&TEXT)\nENDPGM\n").unwrap();
        let command = ast.commands.iter().find(|c| c.name == "RCVMSG").unwrap();
        let code = generate_execution(command);
        assert!(
            code.contains("MSGTYPE") && code.contains("ATTENDED") && code.contains("var_TEXT[0]=0")
        );
        assert!(!code.contains("This inquiry form is not implemented"));
        let mut alias = command.clone();
        alias.parameters.push(Parameter::Named(
            "RPY".into(),
            Value::Variable("TYPE".into()),
        ));
        assert!(generate_execution(&alias).contains("This inquiry form is not implemented"));
    }
    #[test]
    fn severity_receive_forwards_literal_and_variable_and_rejects_output_alias() {
        for value in ["40", "&MINIMUM"] {
            let ast=crate::parser::parse_file(&format!("PGM\nDCL VAR(&MINIMUM) TYPE(*CHAR) LEN(2) VALUE('40')\nDCL VAR(&TEXT) TYPE(*CHAR) LEN(128)\nRCVMSG MSGQ(QSYS/FIXMSG) SEV({value}) MSG(&TEXT)\nENDPGM\n")).unwrap();
            let command = ast.commands.iter().find(|c| c.name == "RCVMSG").unwrap();
            let generated = generate_execution(command);
            assert!(generated.contains("SEV") && generated.contains("var_TEXT[0]=0"));
            assert!(!generated.contains("This inquiry form is not implemented"));
            if value == "&MINIMUM" {
                let mut alias = command.clone();
                alias.parameters.push(Parameter::Named(
                    "STATE".into(),
                    Value::Variable("MINIMUM".into()),
                ));
                assert!(
                    generate_execution(&alias).contains("This inquiry form is not implemented")
                );
            }
        }
    }
    #[test]
    fn consuming_receive_delivery_output_cannot_alias_selector() {
        let ast=crate::parser::parse_file("PGM PARM(&NUMBER)\nDCL VAR(&NUMBER) TYPE(*CHAR) LEN(32)\nDCL VAR(&DELIVERY) TYPE(*CHAR) LEN(32)\nRCVMSG MSGQ(QSYS/FIXMSG) MSGKEY(&NUMBER) RMV(*YES) KEY(receipt) DELIVERY(&DELIVERY)\nENDPGM\n").unwrap();
        let command = ast.commands.iter().find(|c| c.name == "RCVMSG").unwrap();
        let code = generate_execution(command);
        assert!(code.contains("var_DELIVERY[0]=0"));
        assert!(code.contains("l400_result_cstring(0,0,9"));
        assert!(!code.contains("This inquiry form is not implemented"));
        assert!(code.contains("l400_command_keywords_silent"));
        let mut alias = command.clone();
        alias.parameters.push(Parameter::Named(
            "MSG".into(),
            Value::Variable("NUMBER".into()),
        ));
        assert!(generate_execution(&alias).contains("CPF0006"));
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
                    assert_eq!(error.cpf(), "CPF0006");
                    assert!(error.line().is_some());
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
#[test]
fn logical_short_circuit_and_not_preserve_executed_numeric_error() {
    for (condition, marker, caught) in [
        ("1 *EQ 0 *AND &N *GT 0", "FALSE_BRANCH", false),
        ("1 *EQ 1 *OR &N *GT 0", "TRUE_BRANCH", false),
        ("*NOT (1 *EQ 0 *AND &N *GT 0)", "TRUE_BRANCH", false),
        ("&N *GT 0 *OR 1 *EQ 1", "", true),
        ("*NOT (&N *GT 0)", "", true),
        ("1 *EQ 0 *OR &N *GT 0", "", true),
    ] {
        let source = format!(
            "PGM\nDCL VAR(&N) TYPE(*DEC) VALUE(bad)\nIF COND({condition}) THEN(DO)\nSNDPGMMSG MSG('TRUE_BRANCH')\nELSE\nSNDPGMMSG MSG('FALSE_BRANCH')\nENDDO\nMONMSG MSGID(CPF0006) EXEC(SNDPGMMSG MSG('CAUGHT_ONCE'))\nENDPGM\n"
        );
        let (success, output) = assignment::tests::program(&source, &[]);
        assert!(success, "{condition}: {output}");
        assert_eq!(
            output.contains("CAUGHT_ONCE"),
            caught,
            "{condition}: {output}"
        );
        if caught {
            assert!(
                !output.contains("TRUE_BRANCH") && !output.contains("FALSE_BRANCH"),
                "{output}"
            );
        } else {
            assert!(output.contains(marker), "{condition}: {output}");
        }
    }
}
