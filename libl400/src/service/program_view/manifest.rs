//! Bounded constructor records, not live dependency resolution or signing proof.
use super::invalid;
use crate::compiler;
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
};

type Fields<'a> = BTreeMap<&'a str, &'a str>;
pub(super) struct Record {
    pub toolchain: String,
    pub version: String,
    pub instrumented: bool,
    pub sources: Vec<Vec<Option<String>>>,
    pub modules: Vec<Vec<Option<String>>>,
}
fn required<'a>(fields: &mut Fields<'a>, key: &str) -> io::Result<&'a str> {
    fields
        .remove(key)
        .ok_or_else(|| invalid("Incomplete program constructor record"))
}
fn number(text: &str, maximum: u64) -> io::Result<u64> {
    let value = text
        .parse::<u64>()
        .map_err(|_| invalid("Invalid constructor count/size"))?;
    if value > maximum || text != value.to_string() {
        return Err(invalid("Invalid constructor count/size"));
    }
    Ok(value)
}
fn digest(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn identity(text: &str) -> bool {
    !text.is_empty() && text.len() <= 128 && text.bytes().all(|b| b.is_ascii_graphic() && b != b'=')
}
fn qualifier(text: &str) -> bool {
    text.split_once('/').is_some_and(|(library, name)| {
        [library, name]
            .into_iter()
            .all(|n| crate::object::validate_object_name(n).is_ok())
    })
}
fn source(text: &str) -> bool {
    text.split_once('(').is_some_and(|(file, member)| {
        qualifier(file)
            && member
                .strip_suffix(')')
                .is_some_and(|n| crate::object::validate_object_name(n).is_ok())
    })
}
fn row(values: impl IntoIterator<Item = String>) -> Vec<Option<String>> {
    values.into_iter().map(Some).collect()
}

fn auxiliary_input(fields: &mut Fields<'_>, prefix: &str, schema: &str) -> io::Result<()> {
    if required(fields, &format!("{prefix}_schema"))? != schema
        || !source(required(fields, &format!("{prefix}_source"))?)
        || !identity(required(fields, &format!("{prefix}_file_id"))?)
        || !digest(required(fields, &format!("{prefix}_source_sha256"))?)
        || !digest(required(fields, &format!("{prefix}_config_sha256"))?)
    {
        return Err(invalid("Invalid program configuration provenance"));
    }
    Ok(())
}

pub(super) fn parse(text: &str, actual_size: u64, actual_sha: &str) -> io::Result<Record> {
    if text.len() > 8192 {
        return Err(invalid("Program constructor exceeds 8192 bytes"));
    }
    let mut fields = Fields::new();
    for line in text.lines() {
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| invalid("Malformed program constructor"))?;
        if fields.insert(key, value).is_some() {
            return Err(invalid("Duplicate constructor field"));
        }
    }
    let version = required(&mut fields, "manifest_version")?;
    let toolchain = required(&mut fields, "toolchain")?;
    let tool_version = required(&mut fields, "toolchain_version")?;
    if version != "1"
        || !matches!(toolchain, "c400c" | "clc" | "cob400c" | "rpg400c")
        || tool_version.is_empty()
        || tool_version.len() > 64
        || !tool_version.bytes().all(|b| b.is_ascii_graphic())
    {
        return Err(invalid("Unsupported program constructor"));
    }
    if number(
        required(&mut fields, "size")?,
        super::super::compile::MAX_PROGRAM,
    )? != actual_size
        || required(&mut fields, "checksum")? != actual_sha
    {
        return Err(invalid("Program constructor size/checksum mismatch"));
    }
    required(&mut fields, "source")?; // Never expose an opaque standalone compiler path.
    let mut sources = Vec::new();
    if let Some(version) = fields.remove("inputs_version") {
        if version != "1" {
            return Err(invalid("Unsupported captured source version"));
        }
        let count = number(required(&mut fields, "input_count")?, 9)?;
        if count == 0 {
            return Err(invalid("Captured sources require a main input"));
        }
        for index in 0..count {
            let reference = required(&mut fields, &format!("input_{index}_source"))?;
            let id = required(&mut fields, &format!("input_{index}_file_id"))?;
            let sha = required(&mut fields, &format!("input_{index}_sha256"))?;
            if !source(reference) || !identity(id) || !digest(sha) {
                return Err(invalid("Invalid captured source record"));
            }
            sources.push(row([
                index.to_string(),
                reference.into(),
                id.into(),
                sha.into(),
            ]));
        }
    }
    let report = fields.contains_key("program_prtf_schema");
    let mut instrumented = false;
    if toolchain == "rpg400c" {
        if sources.len() != 1
            || fields.contains_key("binding_version")
            || required(&mut fields, "rpg_entry_schema")? != "L400RPGARGV1"
            || !digest(required(&mut fields, "rpg_entry_sha256")?)
        {
            return Err(invalid("Invalid native RPG entry descriptor"));
        }
        match required(&mut fields, "rpg_source_format")? {
            "free" | "column" if !report => {
                if let Some(version) = fields.remove("rpg_debug_schema") {
                    if version != l400_rpg_frontend::native::inspection::PROTOCOL {
                        return Err(invalid("Unknown RPG inspection schema"));
                    }
                    instrumented = true;
                }
            }
            "free" => (),
            "records" if !report => auxiliary_input(&mut fields, "rpg_records", "RPGREC1")?,
            _ => return Err(invalid("Unsupported RPG constructor profile")),
        }
    }
    if report {
        if sources.len() != 1
            || fields.contains_key("binding_version")
            || fields.contains_key("program_sql_profile")
        {
            return Err(invalid("Invalid program report constructor"));
        }
        let schema = match toolchain {
            "rpg400c" => "PRTFPGM2",
            "c400c" | "cob400c" => "PRTFPGM1",
            _ => return Err(invalid("Unsupported report toolchain")),
        };
        auxiliary_input(&mut fields, "program_prtf", schema)?;
    }
    match (
        fields.remove("program_sql_profile"),
        fields.remove("program_sql_prefix"),
    ) {
        (None, None) => (),
        (Some("COBSQL2"), Some(prefix))
            if toolchain == "cob400c"
                && sources.len() == 1
                && !fields.contains_key("binding_version") =>
        {
            compiler::cobol_sql::validate_prefix(prefix).map_err(invalid)?;
        }
        _ => {
            return Err(invalid(
                "Incomplete/unsupported COBSQL2 program source record",
            ));
        }
    }
    let mut modules = Vec::new();
    let mut references = BTreeSet::new();
    let mut identities = BTreeSet::new();
    let mut total = 0;
    if let Some(version) = fields.remove("binding_version") {
        if version != "1" || required(&mut fields, "binding_mode")? != "static" {
            return Err(invalid("Unsupported program binding"));
        }
        let count = number(
            required(&mut fields, "module_count")?,
            compiler::MAX_NATIVE_MODULES as u64,
        )?;
        if count == 0 {
            return Err(invalid("Static binding requires modules"));
        }
        for index in 0..count {
            let reference = fields.remove(format!("module_{index}_object").as_str());
            let id = fields.remove(format!("module_{index}_id").as_str());
            let scope = match (reference, id) {
                (Some(reference), Some(id)) if qualifier(reference) && identity(id) => {
                    "CATALOG_CAPTURED"
                }
                (None, None) => "RAW_CAPTURED",
                _ => return Err(invalid("Incomplete captured module identity")),
            };
            if let (Some(reference), Some(id)) = (reference, id)
                && (!references.insert(reference) || !identities.insert(id))
            {
                return Err(invalid("Duplicate captured module identity/reference"));
            }
            let size = number(
                required(&mut fields, &format!("module_{index}_size"))?,
                compiler::MAX_NATIVE_MODULE as u64,
            )?;
            total += size;
            let sha = required(&mut fields, &format!("module_{index}_sha256"))?;
            if !digest(sha) || size < 64 || total > compiler::MAX_MODULE_INPUT_BYTES as u64 {
                return Err(invalid("Invalid captured module bounds/hash"));
            }
            let mut values = row([
                index.to_string(),
                scope.into(),
                reference.unwrap_or("").into(),
                id.unwrap_or("").into(),
                size.to_string(),
                sha.into(),
            ]);
            let abi = fields.remove(format!("module_{index}_abi").as_str());
            if let Some(abi) = abi {
                let entry = fields.remove(format!("module_{index}_entry").as_str());
                let descriptor =
                    required(&mut fields, &format!("module_{index}_descriptor_sha256"))?;
                let supported = match abi {
                    compiler::CL_MODULE_ABI => {
                        entry.is_some_and(|e| compiler::cl_module_entry(e).is_ok())
                    }
                    compiler::COBOL_MODULE_ABI => toolchain == "cob400c" && entry.is_none(),
                    _ => false,
                };
                if !supported || !digest(descriptor) || scope != "CATALOG_CAPTURED" {
                    return Err(invalid("Unsupported captured native module descriptor"));
                }
                values.extend([
                    Some(abi.into()),
                    entry.map(str::to_string),
                    Some(descriptor.into()),
                ]);
            } else {
                values.extend([None, None, None]);
            }
            modules.push(values);
        }
    }
    if !fields.is_empty() {
        return Err(invalid("Unknown or incomplete constructor fields"));
    }
    Ok(Record {
        toolchain: toolchain.into(),
        version: tool_version.into(),
        instrumented,
        sources,
        modules,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn base() -> String {
        format!(
            "manifest_version=1\ntoolchain=c400c\ntoolchain_version=0.2.0\nsize=64\nchecksum={}\nsource=/private/not-exposed.c\n",
            "a".repeat(64)
        )
    }
    #[test]
    fn rpg_and_report_programs_require_the_exact_captured_profile() {
        let sha = "a".repeat(64);
        let program = format!(
            "{}inputs_version=1\ninput_count=1\ninput_0_source=L/S(M)\ninput_0_file_id=id\ninput_0_sha256={sha}\n",
            base()
        );
        let rpg = format!(
            "{}rpg_entry_schema=L400RPGARGV1\nrpg_entry_sha256={sha}\nrpg_source_format=free\n",
            program.replace("c400c", "rpg400c")
        );
        let report = format!(
            "program_prtf_schema=PRTFPGM2\nprogram_prtf_source=L/S(R)\nprogram_prtf_file_id=id\nprogram_prtf_source_sha256={sha}\nprogram_prtf_config_sha256={sha}\n"
        );
        let records = report
            .replace("program_prtf", "rpg_records")
            .replace("PRTFPGM2", "RPGREC1");
        let column = rpg.replace("=free", "=column");
        let io = rpg.replace("=free", "=records");
        let c_report = report.replace("PRTFPGM2", "PRTFPGM1");
        let debug = "rpg_debug_schema=L400RPGDBG1\n";
        assert!(!parse(&rpg, 64, &sha).unwrap().instrumented);
        for ordinary in [&rpg, &column] {
            assert!(
                parse(&format!("{ordinary}{debug}"), 64, &sha)
                    .unwrap()
                    .instrumented
            );
        }
        for valid in [
            rpg.clone(),
            column.clone(),
            format!("{rpg}{report}"),
            format!("{io}{records}"),
            format!("{program}{c_report}"),
            format!("{}{c_report}", program.replace("c400c", "cob400c")),
        ] {
            let parsed = parse(&valid, 64, &sha).unwrap();
            assert_eq!(parsed.sources.len(), 1);
        }
        for invalid in [
            format!("{rpg}{debug}{report}"),
            format!("{io}{records}{debug}"),
            format!("{rpg}rpg_debug_schema=L400RPGDBG2\n"),
            format!("{program}{debug}"),
            program.replace("c400c", "rpg400c"),
            rpg.replace("rpg400c", "c400c"),
            rpg.replace("L400RPGARGV1", "L400RPGARGV2"),
            rpg.replace("rpg_entry_sha256=", "rpg_entry_sha256=x"),
            rpg.replace("=free", "=fixed"),
            format!("{column}{report}"),
            format!("{rpg}{c_report}"),
            format!("{program}{report}"),
            format!("{rpg}{records}"),
            format!("{io}{records}{report}"),
            io,
            format!("{rpg}{}", report.replace("L/S(R)", "L/S(../R)")),
            format!(
                "{rpg}{}",
                report.replace("config_sha256=", "config_sha256=bad")
            ),
        ] {
            assert!(parse(&invalid, 64, &sha).is_err(), "{invalid}");
        }
    }
    #[test]
    fn legacy_raw_and_catalog_captured_rows_preserve_order_and_scope() {
        let legacy = parse(&base(), 64, &"a".repeat(64)).unwrap();
        assert!(legacy.modules.is_empty() && legacy.sources.is_empty());
        let raw = format!(
            "{}binding_version=1\nbinding_mode=static\nmodule_count=2\nmodule_0_size=64\nmodule_0_sha256={}\nmodule_1_size=65\nmodule_1_sha256={}\n",
            base(),
            "b".repeat(64),
            "c".repeat(64)
        );
        let parsed = parse(&raw, 64, &"a".repeat(64)).unwrap();
        assert_eq!(parsed.modules[0][1].as_deref(), Some("RAW_CAPTURED"));
        assert_eq!(parsed.modules[1][4].as_deref(), Some("65"));
        let catalog = raw
            + &format!(
                "module_1_object=L/M\nmodule_1_id=module-id\nmodule_1_abi=l400-cl-text-v1\nmodule_1_entry=L400CL_TEST\nmodule_1_descriptor_sha256={}\n",
                "d".repeat(64)
            );
        let parsed = parse(&catalog, 64, &"a".repeat(64)).unwrap();
        assert_eq!(parsed.modules[1][1].as_deref(), Some("CATALOG_CAPTURED"));
        assert_eq!(parsed.modules[1][7].as_deref(), Some("L400CL_TEST"));
    }
    #[test]
    fn captured_cobol_descriptor_has_no_invented_entry_and_requires_cobol_program() {
        let text = format!(
            "{}binding_version=1\nbinding_mode=static\nmodule_count=1\nmodule_0_size=64\nmodule_0_sha256={}\nmodule_0_object=L/M\nmodule_0_id=id\nmodule_0_abi=gnucobol-native\nmodule_0_descriptor_sha256={}\n",
            base().replace("toolchain=c400c", "toolchain=cob400c"),
            "b".repeat(64),
            "c".repeat(64)
        );
        let record = parse(&text, 64, &"a".repeat(64)).unwrap();
        assert_eq!(record.modules[0][6].as_deref(), Some("gnucobol-native"));
        assert_eq!(record.modules[0][7], None);
        assert!(
            parse(
                &(text.clone() + "module_0_entry=INVENTED\n"),
                64,
                &"a".repeat(64)
            )
            .is_err()
        );
        assert!(
            parse(
                &text.replace("toolchain=cob400c", "toolchain=c400c"),
                64,
                &"a".repeat(64)
            )
            .is_err()
        );
        assert!(
            parse(
                &text.replace("module_0_object=L/M\nmodule_0_id=id\n", ""),
                64,
                &"a".repeat(64)
            )
            .is_err()
        );
    }
    #[test]
    fn invalid_ambiguous_incomplete_and_oversized_records_never_become_empty_bindings() {
        let sha = "a".repeat(64);
        for suffix in [
            "checksum=wrong\n",
            "input_count=1\n",
            "inputs_version=2\ninput_count=1\n",
            "binding_version=1\nbinding_mode=static\nmodule_count=0\n",
            "binding_version=1\nbinding_mode=static\nmodule_count=9\n",
            "module_0_object=../SECRET\n",
            "unknown=secret\n",
        ] {
            assert!(parse(&(base() + suffix), 64, &sha).is_err(), "{suffix}");
        }
        assert!(parse(&base(), 65, &sha).is_err());
        assert!(parse(&base(), 64, &"b".repeat(64)).is_err());
        assert!(parse(&"x".repeat(8193), 64, &sha).is_err());
    }
}

#[cfg(test)]
mod sql_program_tests {
    use super::*;
    fn fixture() -> String {
        format!(
            "manifest_version=1\ntoolchain=cob400c\ntoolchain_version=0.2.0\nsize=64\nchecksum={}\nsource=L/S(M)\ninputs_version=1\ninput_count=1\ninput_0_source=L/S(M)\ninput_0_file_id=id\ninput_0_sha256={}\nprogram_sql_profile=COBSQL2\nprogram_sql_prefix=CPROD\n",
            "a".repeat(64),
            "b".repeat(64)
        )
    }
    #[test]
    fn cobsql2_program_requires_complete_source_bound_profile_record() {
        let s = fixture();
        assert!(parse(&s, 64, &"a".repeat(64)).is_ok());
        for (a, b) in [
            ("program_sql_prefix=CPROD\n", ""),
            ("program_sql_profile=COBSQL2\n", ""),
            ("COBSQL2", "COBSQL1"),
            ("toolchain=cob400c", "toolchain=c400c"),
            ("CPROD", "L400"),
            ("input_count=1", "input_count=0"),
        ] {
            assert!(
                parse(&s.replacen(a, b, 1), 64, &"a".repeat(64)).is_err(),
                "{a}"
            );
        }
    }
}
