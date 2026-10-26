//! Managed COBOL construction records. No authority/signature/backend attestation.
use super::{compiler, invalid, io, object};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, PartialEq, Eq)]
pub(in crate::service::compile) struct Descriptor {
    pub manifest_sha256: String,
    pub sql_prefix: Option<String>,
    pub context2: Option<Context2>,
}
/// Construction claims only; never an execution/admission capability.
#[derive(Debug, PartialEq, Eq)]
pub(in crate::service::compile) struct Context2 {
    pub entry: String,
    pub contract_sha256: String,
    pub config_sha256: String,
}
impl Descriptor {
    pub(in crate::service::compile) fn static_program_binding(&self) -> io::Result<()> {
        if self.context2.is_some() {
            return Err(invalid(
                "COBRECSQL1 module requires reviewed Context2 caller; installed binding is not implemented",
            ));
        }
        if self.sql_prefix.is_some() {
            return Err(invalid(
                "COBSQL2 module requires an explicit ABI1 SQL context caller; ordinary program binding is not implemented",
            ));
        }
        Ok(())
    }
}
fn take<'a>(fields: &mut BTreeMap<&str, &'a str>, key: &str) -> io::Result<&'a str> {
    fields
        .remove(key)
        .ok_or_else(|| invalid("Incomplete COBOL module construction record"))
}
fn number(text: &str, maximum: usize) -> io::Result<usize> {
    let n = text.parse::<usize>().map_err(invalid)?;
    if n > maximum || text != n.to_string() {
        return Err(invalid("Invalid COBOL module count/size"));
    }
    Ok(n)
}
fn sha(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn reference(text: &str) -> bool {
    text.split_once('(')
        .and_then(|(f, m)| Some((f.split_once('/')?, m.strip_suffix(')')?)))
        .is_some_and(|((l, f), m)| {
            [l, f, m]
                .into_iter()
                .all(|n| object::validate_object_name(n).is_ok())
        })
}
pub(in crate::service::compile) fn parse(
    manifest: &str,
    actual_size: usize,
) -> io::Result<Descriptor> {
    if manifest.len() > 4096 {
        return Err(invalid("COBOL module descriptor exceeds 4096 bytes"));
    }
    let mut fields = BTreeMap::new();
    for line in manifest.lines() {
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| invalid("Malformed COBOL module descriptor"))?;
        if fields.insert(key, value).is_some() {
            return Err(invalid("Duplicate COBOL module field"));
        }
    }
    if take(&mut fields, "manifest_version")? != "1"
        || take(&mut fields, "toolchain")? != "cob400c"
        || take(&mut fields, "inputs_version")? != "1"
        || take(&mut fields, "module_origin")? != "CRTCBLMOD"
        || take(&mut fields, "module_abi")? != compiler::COBOL_MODULE_ABI
        || !matches!(take(&mut fields, "module_format")?, "*FREE" | "*FIXED")
    {
        return Err(invalid(
            "COBOL module requires CRTCBLMOD native source record",
        ));
    }
    let sql_prefix = match (
        fields.remove("module_sql_profile"),
        fields.remove("module_sql_prefix"),
    ) {
        (None, None) => None,
        (Some("COBSQL2"), Some(prefix)) => {
            compiler::cobol_sql::validate_prefix(prefix).map_err(invalid)?;
            Some(prefix.to_string())
        }
        _ => {
            return Err(invalid(
                "Incomplete/unsupported COBSQL2 module context record",
            ));
        }
    };
    let main = take(&mut fields, "source")?;
    let context2 = match fields.remove("module_context_profile") {
        None => None,
        Some("COBRECSQL1") => {
            if sql_prefix.is_some()
                || take(&mut fields, "module_context_abi")? != "2"
                || !manifest.lines().any(|l| l == "module_format=*FREE")
            {
                return Err(invalid(
                    "Context2 requires one explicit free COBRECSQL1 profile",
                ));
            }
            let entry = take(&mut fields, "module_context_entry")?;
            if entry.is_empty()
                || entry.len() > 12
                || !entry.as_bytes()[0].is_ascii_uppercase()
                || !entry
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
            {
                return Err(invalid("Invalid Context2 native entry"));
            }
            for key in [
                "module_context_program_revision",
                "module_context_program_owner_sha256",
                "module_context_config_source_sha256",
                "module_context_config_revision",
                "module_context_config_owner_sha256",
            ] {
                if !sha(take(&mut fields, key)?) {
                    return Err(invalid(
                        "Incomplete Context2 revision/ownership fingerprint",
                    ));
                }
            }
            let config = take(&mut fields, "module_context_config_source")?;
            let file_id = take(&mut fields, "module_context_config_file_id")?;
            if config == main
                || !reference(config)
                || file_id.is_empty()
                || file_id.len() > 128
                || !file_id.bytes().all(|b| b.is_ascii_graphic() && b != b'=')
            {
                return Err(invalid("Invalid Context2 configuration origin"));
            }
            let config_sha256 = take(&mut fields, "module_context_config_sha256")?;
            let contract_sha256 = take(&mut fields, "module_context_contract_sha256")?;
            if !sha(config_sha256) || !sha(contract_sha256) {
                return Err(invalid("Invalid Context2 contract/config identity"));
            }
            Some(Context2 {
                entry: entry.into(),
                config_sha256: config_sha256.into(),
                contract_sha256: contract_sha256.into(),
            })
        }
        Some(_) => return Err(invalid("Unsupported native context profile")),
    };
    let version = take(&mut fields, "toolchain_version")?;
    let size = number(take(&mut fields, "size")?, compiler::MAX_NATIVE_MODULE)?;
    if version.is_empty()
        || version.len() > 64
        || !version.bytes().all(|b| b.is_ascii_graphic())
        || size < 64
        || size != actual_size
        || !sha(take(&mut fields, "checksum")?)
    {
        return Err(invalid("Invalid COBOL module constructor"));
    }
    if sql_prefix.is_some() && manifest.lines().any(|l| l == "module_format=*FIXED") {
        return Err(invalid("COBSQL2 requires free source"));
    }
    let count = number(take(&mut fields, "input_count")?, 9)?;
    if count == 0 || ((sql_prefix.is_some() || context2.is_some()) && count != 1) {
        return Err(invalid("COBOL module requires source snapshots"));
    }
    let mut references = BTreeSet::new();
    for i in 0..count {
        let source = take(&mut fields, &format!("input_{i}_source"))?;
        let id = take(&mut fields, &format!("input_{i}_file_id"))?;
        if !reference(source)
            || !references.insert(source)
            || (i == 0 && source != main)
            || id.is_empty()
            || id.len() > 128
            || !id.bytes().all(|b| b.is_ascii_graphic() && b != b'=')
            || !sha(take(&mut fields, &format!("input_{i}_sha256"))?)
        {
            return Err(invalid("Invalid COBOL module source snapshot"));
        }
    }
    if !fields.is_empty() {
        return Err(invalid("Unknown or incomplete COBOL module fields"));
    }
    Ok(Descriptor {
        manifest_sha256: crate::spool::digest(manifest.as_bytes()),
        sql_prefix,
        context2,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn valid() -> String {
        format!(
            "manifest_version=1\ntoolchain=cob400c\ntoolchain_version=0.2.0\nsize=64\nchecksum={}\nsource=L/S(M)\ninputs_version=1\ninput_count=2\ninput_0_source=L/S(M)\ninput_0_file_id=same-file-id\ninput_0_sha256={}\ninput_1_source=L/S(COPY)\ninput_1_file_id=same-file-id\ninput_1_sha256={}\nmodule_origin=CRTCBLMOD\nmodule_abi=gnucobol-native\nmodule_format=*FREE\n",
            "a".repeat(64),
            "b".repeat(64),
            "c".repeat(64)
        )
    }
    #[test]
    fn exact_source_and_copy_records_preserve_whole_descriptor_digest() {
        let text = valid();
        assert_eq!(
            parse(&text, 64).unwrap().manifest_sha256,
            crate::spool::digest(text.as_bytes())
        );
        assert!(parse(&text.replace("*FREE", "*FIXED"), 64).is_ok());
        assert!(parse(&text, 65).is_err());
    }
    #[test]
    fn unsupported_ambiguous_and_incomplete_native_records_are_not_adopted() {
        let text = valid();
        for (from, to) in [
            ("module_origin=CRTCBLMOD", "module_origin=CLI"),
            ("module_abi=gnucobol-native", "module_abi=portable"),
            ("module_format=*FREE", "module_format=free"),
            ("input_count=2", "input_count=02"),
            ("input_count=2", "input_count=1"),
            ("input_count=2", "input_count=10"),
            ("source=L/S(M)\n", "source=L/S(OTHER)\n"),
            ("input_1_source=L/S(COPY)", "input_1_source=L/S(M)"),
            ("input_1_file_id=same-file-id", "input_1_file_id="),
            ("toolchain_version=0.2.0", "toolchain_version=bad version"),
            ("size=64", "size=63"),
        ] {
            assert!(parse(&text.replacen(from, to, 1), 64).is_err(), "{from}");
        }
        for extra in [
            "module_entry=INVENTED\n",
            "module_format=*FREE\n",
            "unknown=1\n",
        ] {
            assert!(parse(&(text.clone() + extra), 64).is_err());
        }
        assert!(parse(&"X".repeat(4097), 64).is_err());
    }
}

#[cfg(test)]
mod sql_tests {
    use super::*;
    fn valid() -> String {
        format!(
            "manifest_version=1\ntoolchain=cob400c\ntoolchain_version=0.2.0\nsize=64\nchecksum={}\nsource=L/S(M)\ninputs_version=1\ninput_count=1\ninput_0_source=L/S(M)\ninput_0_file_id=id\ninput_0_sha256={}\nmodule_origin=CRTCBLMOD\nmodule_abi=gnucobol-native\nmodule_format=*FREE\nmodule_sql_profile=COBSQL2\nmodule_sql_prefix=CSQL\n",
            "a".repeat(64),
            "b".repeat(64)
        )
    }
    #[test]
    fn sql_module_record_is_distinct_and_cannot_bind_as_plain_program() {
        let s = valid();
        let d = parse(&s, 64).unwrap();
        assert_eq!(d.sql_prefix.as_deref(), Some("CSQL"));
        assert!(d.static_program_binding().is_err());
        let ordinary = s.replace("module_sql_profile=COBSQL2\nmodule_sql_prefix=CSQL\n", "");
        assert!(
            parse(&ordinary, 64)
                .unwrap()
                .static_program_binding()
                .is_ok()
        );
    }
    #[test]
    fn sql_module_context_metadata_requires_complete_supported_pair() {
        let s = valid();
        for (a, b) in [
            ("COBSQL2", "COBSQL1"),
            ("*FREE", "*FIXED"),
            ("module_sql_prefix=CSQL\n", ""),
            ("module_sql_profile=COBSQL2\n", ""),
            ("CSQL", "L400"),
            ("input_count=1", "input_count=2"),
        ] {
            assert!(parse(&s.replacen(a, b, 1), 64).is_err(), "{a}");
        }
        assert!(parse(&(s + "module_sql_prefix=CSQL\n"), 64).is_err());
    }
}
