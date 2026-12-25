//! Bounded encoded keyed outputs. All local assignments are staged; one receive.
use super::*;
use crate::declarations::Spec;
use std::collections::BTreeMap;

pub(super) fn projection(c: &crate::ast::Command) -> bool {
    c.name == "RCVDTAQ"
        && (named_param(c, "KEYVAR").is_some()
            || (named_param(c, "KEYHEX").is_some()
                && (named_param(c, "HEXVAR").is_some() || named_param(c, "LENVAR").is_some())))
}
fn literal(v: &Value) -> Option<String> {
    (!matches!(v, Value::Variable(_) | Value::List(_))).then(|| value_to_string(v))
}
fn targets(c: &crate::ast::Command) -> Result<[String; 3], String> {
    let mut outputs = vec![];
    for key in ["HEXVAR", "KEYVAR", "LENVAR"] {
        let Some(Value::Variable(name)) = named_param(c, key) else {
            return Err(format!("CPF0006 keyed {key} requires a local variable"));
        };
        outputs.push(sanitize_c_identifier(name));
    }
    let set: BTreeSet<_> = outputs.iter().collect();
    if set.len() != 3 {
        return Err("CPF0006 keyed outputs must be distinct".into());
    }
    let mut seen = BTreeSet::new();
    for p in &c.parameters {
        let Parameter::Named(key, value) = p else {
            return Err("CPF0006 keyed projection requires keyword parameters".into());
        };
        if !seen.insert(key.as_str())
            || ![
                "DTAQ", "LIB", "OBJID", "KEYHEX", "KEYORDER", "PEEK", "RCVFMT", "WAIT", "MAXLEN",
                "HEXVAR", "KEYVAR", "LENVAR",
            ]
            .contains(&key.as_str())
            || matches!(value, Value::List(_))
        {
            return Err("CPF0006 unsupported/duplicate keyed projection parameter".into());
        }
        if !["HEXVAR", "KEYVAR", "LENVAR"].contains(&key.as_str())
            && matches!(value,Value::Variable(n) if outputs.contains(&sanitize_c_identifier(n)))
        {
            return Err("CPF0006 keyed inputs cannot alias outputs".into());
        }
    }
    if !seen.contains("DTAQ")
        || !seen.contains("KEYHEX")
        || named_param(c, "RCVFMT").and_then(literal).as_deref() != Some("*HEX")
    {
        return Err("CPF0006 keyed projection requires DTAQ, KEYHEX and RCVFMT(*HEX)".into());
    }
    if named_param(c, "WAIT").is_some_and(|v| {
        literal(v)
            .and_then(|s| s.parse::<u32>().ok())
            .is_none_or(|n| n > 30)
    }) || (seen.contains("OBJID")
        && named_param(c, "WAIT")
            .and_then(literal)
            .is_some_and(|s| s.parse::<u32>().ok() != Some(0)))
    {
        return Err("CPF0006 keyed WAIT requires literal0..30; OBJID requires WAIT0".into());
    }
    if named_param(c, "KEYORDER").is_some_and(|v| {
        !literal(v).is_some_and(|s| ["EQ", "NE", "LT", "LE", "GT", "GE"].contains(&s.as_str()))
    }) || named_param(c, "PEEK")
        .is_some_and(|v| !literal(v).is_some_and(|s| ["*YES", "*NO"].contains(&s.as_str())))
    {
        return Err("CPF0006 keyed order and PEEK require supported literals".into());
    }
    Ok(outputs.try_into().unwrap())
}
pub(super) fn destinations(ast: &crate::ast::Program) -> Result<BTreeMap<String, usize>, String> {
    let specs = crate::declarations::specs(ast);
    let mut result = BTreeMap::new();
    for c in ast.commands.iter().filter(|c| projection(c)) {
        let [hex, key, length] = targets(c)?;
        for out in [&hex, &key, &length] {
            if ast
                .parameters
                .iter()
                .any(|p| sanitize_c_identifier(p) == *out)
            {
                return Err("CPF0006 keyed outputs cannot be program parameters".into());
            }
        }
        let chars = |out: &str| match specs.get(out) {
            Some(Spec::Character(n)) if (2..=2000).contains(n) => Ok(*n),
            _ => Err(format!(
                "CPF0006 keyed &{out} requires explicit *CHAR LEN(2..2000)"
            )),
        };
        let hc = chars(&hex)?;
        let kc = chars(&key)?;
        let maximum = match named_param(c, "MAXLEN") {
            Some(v) => literal(v)
                .and_then(|s| s.parse::<usize>().ok())
                .filter(|n| *n <= hc / 2)
                .ok_or("CPF0006 keyed MAXLEN requires literal0..floor(HEXVAR length/2)")?,
            None => hc / 2,
        };
        match specs.get(&length) {
            Some(Spec::Integer(_)) => {}
            Some(Spec::Decimal(p, 0)) if *p >= maximum.to_string().len() => {}
            _ => return Err(
                "CPF0006 keyed LENVAR requires explicit *INT or *DEC LEN(p 0) capable of MAXLEN"
                    .into(),
            ),
        }
        match named_param(c, "KEYHEX").unwrap() {
            Value::Variable(v)
                if matches!(
                    specs.get(&sanitize_c_identifier(v)),
                    Some(Spec::Character(_))
                ) => {}
            Value::Variable(_) => {
                return Err("CPF0006 variable KEYHEX requires explicit bounded *CHAR".into());
            }
            v => {
                let value = literal(v).unwrap_or_default();
                if value.len() < 2
                    || value.len() > 512
                    || !value.len().is_multiple_of(2)
                    || !value.bytes().all(|b| b.is_ascii_hexdigit())
                    || value.len() > kc
                {
                    return Err(
                        "CPF0006 literal KEYHEX must fit KEYVAR and encode1..256 exact bytes"
                            .into(),
                    );
                }
            }
        }
        result.insert(hex, hc);
        result.insert(key, kc);
    }
    Ok(result)
}
#[cfg(any(not(feature = "llvm-backend"), test))]
pub(super) fn call(c: &crate::ast::Command) -> String {
    let Ok([hex, key, length]) = targets(c) else {
        return "l400_set_status_cpf(\"CPF0006\");".into();
    };
    let mut keys = vec![];
    let mut values = vec![];
    let mut key_index = 0;
    let mut id_index = None;
    for p in &c.parameters {
        if let Parameter::Named(k, v) = p
            && !["HEXVAR", "KEYVAR", "LENVAR", "MAXLEN"].contains(&k.as_str())
        {
            if k == "KEYHEX" {
                key_index = keys.len();
            }
            if k == "OBJID" {
                id_index = Some(keys.len());
            }
            keys.push(escape_c_string(k));
            values.push(value_to_c_expr(v));
        }
    }
    keys.push("\"MAXLEN\"".into());
    values.push(
        named_param(c, "MAXLEN")
            .and_then(literal)
            .and_then(|n| n.parse::<usize>().ok())
            .map(|n| escape_c_string(&n.to_string()))
            .unwrap_or_else(|| "keyed_limit".into()),
    );
    let field = |index: usize, target: &str| {
        format!(
            "(l400_result_cstring(0,0,{index},(unsigned char*){target},sizeof({target}),&keyed_used)==0 && keyed_used==strlen({target}))"
        )
    };
    let fields = [
        "keyed_queue",
        "keyed_id",
        "keyed_order",
        "keyed_echo",
        "keyed_key",
        "keyed_sequence",
        "keyed_length",
        "keyed_hex",
        "keyed_peek",
        "keyed_max",
    ]
    .iter()
    .enumerate()
    .map(|(i, v)| field(i, v))
    .collect::<Vec<_>>()
    .join(" && ");
    let order = named_param(c, "KEYORDER")
        .and_then(literal)
        .unwrap_or_else(|| "EQ".into());
    let predicate = match order.as_str() {
        "EQ" => "keyed_compare==0",
        "NE" => "keyed_compare!=0",
        "LT" => "keyed_compare<0",
        "LE" => "keyed_compare<=0",
        "GT" => "keyed_compare>0",
        _ => "keyed_compare>=0",
    };
    format!(
        r#"{{ /* L400_KEYED_PROJECTION_BEGIN */
        char keyed_limit[16]; snprintf(keyed_limit,sizeof(keyed_limit),"%zu",(sizeof(var_{hex})-1)/2);
        const char *keyed_values[]={{{values}}};
        const char *keyed_input=keyed_values[{key_index}];
        size_t keyed_search_length=strlen(keyed_input);
        char keyed_search[513];
        int keyed_valid=keyed_search_length>=2 && keyed_search_length<=512 && keyed_search_length%2==0
            && keyed_search_length<sizeof(var_{key}) && strspn(keyed_input,"0123456789abcdefABCDEF")==keyed_search_length;
        if(keyed_valid) {{
            memcpy(keyed_search,keyed_input,keyed_search_length+1);
            for(size_t i=0;i<keyed_search_length;i++) if(keyed_search[i]>='A' && keyed_search[i]<='F') keyed_search[i]+='a'-'A';
        }}
        if(!keyed_valid) {{l400_set_status_cpf("CPF0006");}}
        else if(!l400_runtime_configured()) {{l400_set_status_cpf("CPF9898");}}
        else {{
            l400_command_keywords_silent("RCVDTAQ",{count},(const char*[]){{{keys}}},keyed_values);
            if(l400_last_cpf_code()==0) {{
                unsigned int keyed_used=0;
                char keyed_queue[128],keyed_id[129],keyed_order[4],keyed_echo[513],keyed_key[sizeof(var_{key})],
                    keyed_sequence[21],keyed_length[16],keyed_hex[sizeof(var_{hex})],keyed_peek[5],keyed_max[16];
                keyed_valid={fields};
                if(keyed_valid) {{
                    const char *keyed_slash=strchr(keyed_queue,'/');
                    keyed_valid=keyed_slash && keyed_slash!=keyed_queue && keyed_slash[1] && !strchr(keyed_slash+1,'/')
                        && *keyed_id && *keyed_sequence && strlen(keyed_sequence)<=20
                        && strspn(keyed_sequence,"0123456789")==strlen(keyed_sequence)
                        && (strlen(keyed_sequence)<20 || strcmp(keyed_sequence,"18446744073709551615")<=0)
                        && strcmp(keyed_order,{order})==0 && strcmp(keyed_peek,{peek})==0
                        && strcmp(keyed_max,keyed_values[{max_index}])==0
                        && *keyed_length && keyed_length[0]!='0' && strspn(keyed_length,"0123456789")==strlen(keyed_length);
                    for(size_t i=0;keyed_queue[i];i++) if((unsigned char)keyed_queue[i]<=32 || (unsigned char)keyed_queue[i]>=127) keyed_valid=0;
                    for(size_t i=0;keyed_id[i];i++) if((unsigned char)keyed_id[i]<=32 || (unsigned char)keyed_id[i]>=127) keyed_valid=0;
                    const char *keyed_expected_id={expected_id};
                    if(keyed_expected_id && strcmp(keyed_id,keyed_expected_id)!=0) keyed_valid=0;
                    if(keyed_valid) {{
                        unsigned long keyed_size=strtoul(keyed_length,NULL,10),keyed_bound=strtoul(keyed_max,NULL,10);
                        keyed_valid=keyed_size<=keyed_bound && keyed_size<=(sizeof(var_{hex})-1)/2
                            && strlen(keyed_hex)==2*keyed_size && strlen(keyed_key)==keyed_search_length
                            && strlen(keyed_echo)==keyed_search_length;
                        char *keyed_parts[]={{keyed_hex,keyed_key,keyed_echo}};
                        for(size_t p=0;p<3;p++) {{
                            size_t n=strlen(keyed_parts[p]);
                            if(strspn(keyed_parts[p],"0123456789abcdefABCDEF")!=n) keyed_valid=0;
                            for(size_t i=0;i<n;i++) if(keyed_parts[p][i]>='A' && keyed_parts[p][i]<='F') keyed_parts[p][i]+='a'-'A';
                        }}
                        int keyed_compare=strcmp(keyed_key,keyed_search);
                        keyed_valid=keyed_valid && strcmp(keyed_echo,keyed_search)==0 && ({predicate});
                        if(keyed_valid) {{
                            memcpy(var_{hex},keyed_hex,2*keyed_size+1);
                            memcpy(var_{key},keyed_key,keyed_search_length+1);
                            snprintf(var_{length},sizeof(var_{length}),"%lu",keyed_size);
                        }}
                    }}
                }}
                if(!keyed_valid) {{l400_set_status_cpf("CPF0006");}}
            }}
        }}
    /* L400_KEYED_PROJECTION_END */ }}"#,
        values = values.join(","),
        count = keys.len(),
        keys = keys.join(","),
        max_index = keys.len() - 1,
        order = escape_c_string(&order),
        peek = escape_c_string(
            &named_param(c, "PEEK")
                .and_then(literal)
                .unwrap_or_else(|| "*NO".into())
        ),
        expected_id = id_index
            .map(|i| format!("keyed_values[{i}]"))
            .unwrap_or_else(|| "NULL".into())
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn source(counter: &str, call: &str) -> String {
        format!(
            "PGM\nDCL VAR(&H) TYPE(*CHAR) LEN(6) VALUE('oldH')\nDCL VAR(&K) TYPE(*CHAR) LEN(4) VALUE('oldK')\nDCL VAR(&N) {counter} VALUE(7)\nDCL VAR(&SEARCH) TYPE(*CHAR) LEN(512) VALUE(01)\n{call}\nENDPGM"
        )
    }
    const RECEIVE: &str =
        "RCVDTAQ DTAQ(QGPL/Q) KEYHEX(&SEARCH) RCVFMT(*HEX) HEXVAR(&H) KEYVAR(&K) LENVAR(&N)";
    #[test]
    fn typed_outputs_and_numeric_domains_are_bounded_before_codegen() {
        for counter in [
            "TYPE(*INT) LEN(2)",
            "TYPE(*INT) LEN(4)",
            "TYPE(*INT) LEN(8)",
            "TYPE(*DEC) LEN(1 0)",
            "TYPE(*DEC) LEN(63 0)",
        ] {
            let ast = parse_file(&source(counter, RECEIVE)).unwrap();
            let targets = destinations(&ast).unwrap();
            assert_eq!(targets["H"], 6);
            assert_eq!(targets["K"], 4);
            let code = generate_c_backend("keyed.clp", &ast);
            assert!(code.contains("char var_H[7]"));
            assert!(code.contains("char var_K[5]"));
            assert_eq!(
                code.matches("l400_command_keywords_silent(\"RCVDTAQ\"")
                    .count(),
                1
            );
            assert!(!code.contains("\"HEXVAR\""));
            assert!(!code.contains("\"KEYVAR\""));
            assert!(!code.contains("\"LENVAR\""));
        }
    }
    #[test]
    fn invalid_projection_types_aliases_formals_and_keywords_never_pass_validation() {
        for bad in [
            RECEIVE.replace("KEYVAR(&K)", ""),
            RECEIVE.replace("KEYVAR(&K)", "KEYVAR(&H)"),
            RECEIVE.replace("KEYHEX(&SEARCH)", "KEYHEX(&K)"),
            RECEIVE.replace("RCVFMT(*HEX)", "RCVFMT(*TEXT)"),
            format!("{RECEIVE} MAXLEN(4)"),
            format!("{RECEIVE} MAXLEN(&SEARCH)"),
            format!("{RECEIVE} WAIT(31)"),
            format!("{RECEIVE} WAIT(&N)"),
            format!("{RECEIVE} WAIT(1) OBJID(reviewed)"),
            format!("{RECEIVE} KEYORDER(BAD)"),
            format!("{RECEIVE} PEEK(&SEARCH)"),
            format!("{RECEIVE} KEYVAR(&K)"),
            RECEIVE.replace("KEYHEX(&SEARCH)", "KEYHEX(0)"),
            RECEIVE.replace("KEYHEX(&SEARCH)", "KEYHEX(010203)"),
            RECEIVE.replace("KEYHEX(&SEARCH)", "KEYHEX(&N)"),
            format!("{RECEIVE} UNKNOWN(1)"),
        ] {
            if let Ok(ast) = parse_file(&source("TYPE(*INT) LEN(2)", &bad)) {
                assert!(destinations(&ast).is_err(), "{bad}");
            }
        }
        for counter in [
            "TYPE(*CHAR) LEN(2)",
            "TYPE(*LGL)",
            "TYPE(*DEC) LEN(1 1)",
            "TYPE(*DEC) LEN(4)",
            "TYPE(*INT)",
        ] {
            if let Ok(ast) = parse_file(&source(counter, RECEIVE)) {
                assert!(destinations(&ast).is_err(), "{counter}");
            }
        }
        let input = source("TYPE(*INT) LEN(2)", RECEIVE).replace("PGM\n", "PGM PARM(&H)\n");
        assert!(destinations(&parse_file(&input).unwrap()).is_err());
    }
    #[test]
    fn all_orders_peek_and_finite_waits_keep_one_receive_and_staged_outputs() {
        for order in ["EQ", "NE", "LT", "LE", "GT", "GE"] {
            for peek in ["*YES", "*NO"] {
                let ast = parse_file(&source(
                    "TYPE(*INT) LEN(2)",
                    &format!("{RECEIVE} KEYORDER({order}) PEEK({peek}) WAIT(2) MAXLEN(3)"),
                ))
                .unwrap();
                destinations(&ast).unwrap();
                let code = generate_c_backend("keyed.clp", &ast);
                assert_eq!(
                    code.matches("l400_command_keywords_silent(\"RCVDTAQ\"")
                        .count(),
                    1
                );
                assert!(code.contains("keyed_used==strlen"));
                let committed = code.find("memcpy(var_H,keyed_hex").unwrap();
                assert!(code[..committed].contains("int keyed_compare"));
                assert!(!code.contains("memset(var_H"));
                assert!(!code.contains("snprintf(var_N,sizeof(var_N),\"-1\")"));
            }
        }
    }
}
