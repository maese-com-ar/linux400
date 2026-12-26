//! Existing integrated CL/DDS orchestration shared by provider adapters.
use super::{
    CatalogLookup, Error, FIRST_MEMBER, Field, FieldType, Result, Values, name,
    operations::Operations,
};
use crate::service::CommandOutput;
use std::collections::BTreeMap;

fn invalid(message: impl Into<String>) -> super::Error {
    super::Error::Invalid(message.into())
}

/// Normalize while reading JSON. Decoding directly into a map would silently
/// retain only the last value when a caller sends exactly the same key twice.
pub(crate) fn record_values(source: &str) -> Result<Values> {
    use serde::de::{Deserializer, MapAccess, Visitor};
    struct Fields;
    impl<'de> Visitor<'de> for Fields {
        type Value = Values;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("an object with unique field names and text or null values")
        }
        fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> std::result::Result<Values, M::Error> {
            let mut values = Values::new();
            while let Some((key, value)) = map.next_entry::<String, Option<String>>()? {
                let key = name(&key).map_err(serde::de::Error::custom)?;
                if values.insert(key, value).is_some() {
                    return Err(serde::de::Error::custom("Duplicate record field"));
                }
            }
            if values.is_empty() {
                return Err(serde::de::Error::custom("Missing record fields"));
            }
            Ok(values)
        }
    }
    let mut input = serde_json::Deserializer::from_str(source);
    let syntax = |error: serde_json::Error| Error::parameter(error.to_string());
    let fields = input.deserialize_map(Fields).map_err(syntax)?;
    input.end().map_err(syntax)?;
    Ok(fields)
}

fn required<'a>(fields: &'a BTreeMap<String, String>, key: &str) -> Result<&'a str> {
    fields
        .get(key)
        .map(String::as_str)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| invalid(format!("{key} is required")))
}

pub(crate) fn target(
    fields: &BTreeMap<String, String>,
    key: &str,
    library_key: &str,
    job: &(impl CatalogLookup + ?Sized),
    creating: bool,
) -> Result<(String, String)> {
    resolve_target(fields, key, library_key, job, creating)?
        .ok_or_else(|| invalid("File not found in library list"))
}

// Only a complete lookup that found no match returns None. A failed
// provider, invalid selector or unresolved context remains an error.
fn resolve_target(
    fields: &BTreeMap<String, String>,
    key: &str,
    library_key: &str,
    job: &(impl CatalogLookup + ?Sized),
    creating: bool,
) -> Result<Option<(String, String)>> {
    let spec = required(fields, key)?;
    let (selector, file) = match spec.split_once('/') {
        Some((library, file)) => (library, name(file)?),
        None => (
            fields
                .get(library_key)
                .map(String::as_str)
                .unwrap_or(if creating { "*CURLIB" } else { "*LIBL" }),
            name(spec)?,
        ),
    };
    if !matches!(selector, "*CURLIB" | "*LIBL") {
        return Ok(Some((name(selector)?, file)));
    }
    let libraries =
        crate::object::resolve_library_names(&crate::object::resolve_l400_root(), selector)
            .map_err(|e| invalid(e.to_string()))?;
    if !creating {
        for library in &libraries {
            if job.contains_file(library, &file)? {
                return Ok(Some((library.clone(), file)));
            }
        }
        return Ok(None);
    }
    Ok(Some((
        libraries
            .first()
            .cloned()
            .ok_or_else(|| invalid("Current library is unavailable"))?,
        file,
    )))
}

pub(crate) fn recovery_target(fields: &BTreeMap<String, String>) -> Result<String> {
    let (_, target) = required(fields, "TOFILE")?
        .split_once('/')
        .filter(|(lib, _)| lib.eq_ignore_ascii_case("QTEMP"))
        .ok_or_else(|| invalid("RECOVER requires an explicit TOFILE(QTEMP/name)"))?;
    if target.trim() != target {
        return Err(invalid("Invalid recovery target"));
    }
    name(target)
}

fn authorize_creation(library: &str, file: &str) -> Result<()> {
    let path = crate::object::resolve_library_path(&crate::object::resolve_l400_root(), library)
        .map_err(|e| invalid(e.to_string()))?;
    let object = crate::object::describe_object(&path).map_err(|e| invalid(e.to_string()))?;
    if object.objtype != "*LIB"
        || !crate::auth::check_authority_for_identity(
            &path,
            &crate::auth::L400Identity::from_env(),
            crate::auth::L400Authority::Change,
        )
        .map_err(|e| invalid(e.to_string()))?
    {
        return Err(invalid("Authority insufficient for target library"));
    }
    if !crate::object::database_file_target_available(&path.join(file))
        .map_err(|e| invalid(e.to_string()))?
    {
        return Err(invalid(
            "Name occupied by an incompatible filesystem object",
        ));
    }
    Ok(())
}

fn schema(spec: Option<&String>) -> Result<Vec<Field>> {
    let Some(spec) = spec else {
        return Ok(vec![
            Field {
                name: "KEY".into(),
                kind: FieldType::Char(80),
                nullable: false,
            },
            Field {
                name: "DATA".into(),
                kind: FieldType::Char(1024),
                nullable: false,
            },
        ]);
    };
    spec.split(',')
        .map(|spec| {
            let parts = spec.split(':').map(str::trim).collect::<Vec<_>>();
            let kind = match parts.as_slice() {
                [_, "CHAR", length] => {
                    FieldType::Char(length.parse().map_err(|_| invalid("Invalid CHAR length"))?)
                }
                [_, "DEC", precision, scale] => FieldType::Decimal {
                    precision: precision
                        .parse()
                        .map_err(|_| invalid("Invalid precision"))?,
                    scale: scale.parse().map_err(|_| invalid("Invalid scale"))?,
                },
                [_, "INT"] => FieldType::Int64,
                [_, "DATE"] => FieldType::Date,
                [_, "TIME"] => FieldType::Time,
                [_, "TIMESTAMP"] => FieldType::Timestamp,
                _ => {
                    return Err(invalid(
                        "FIELDS requires NAME:CHAR:length, NAME:DEC:precision:scale, NAME:INT, NAME:DATE, NAME:TIME or NAME:TIMESTAMP",
                    ));
                }
            };
            Ok(Field {
                name: name(parts[0])?,
                kind,
                nullable: false,
            })
        })
        .collect()
}

pub(crate) fn manages_authority(job: &(impl CatalogLookup + ?Sized), raw: &str) -> Result<bool> {
    let fields = crate::cl::parse_fields(raw).map_err(|e| invalid(e.to_string()))?;
    if fields
        .get("OBJTYPE")
        .is_none_or(|value| !value.eq_ignore_ascii_case("*FILE"))
    {
        return Ok(false);
    }
    let spec = required(&fields, "OBJ")?;
    let (selector, file) = match spec.split_once('/') {
        Some((library, file)) => (library, name(file)?),
        None => (
            fields.get("LIB").map(String::as_str).unwrap_or("*LIBL"),
            name(spec)?,
        ),
    };
    let libraries = if matches!(selector, "*CURLIB" | "*LIBL") {
        crate::object::resolve_library_names(&crate::object::resolve_l400_root(), selector)
            .map_err(|e| invalid(e.to_string()))?
    } else {
        vec![name(selector)?]
    };
    for library in libraries {
        if job.contains_file(&library, &file)? {
            return Ok(true);
        }
    }
    Ok(false) // Only known absence permits the legacy handler, never lookup failure.
}

pub(crate) fn execute<B: Operations + ?Sized>(
    job: &mut B,
    command: &str,
    raw: &str,
    current_library: &str,
) -> Result<CommandOutput> {
    if matches!(command, "OVRDBF" | "DLTOVR" | "DSPOVR") {
        return job.execute_overrides(command, raw);
    }
    if command == "L400RCD" {
        return job.execute_record(raw);
    }
    if command == "STRSQL" {
        return job.sql(raw, current_library);
    }
    execute_record(job, command, raw).map(|(message, tables)| CommandOutput { message, tables })
}

fn execute_record<B: Operations + ?Sized>(
    job: &mut B,
    command: &str,
    raw: &str,
) -> Result<(String, Vec<crate::service::ResultTable>)> {
    let mut fields = crate::cl::parse_fields(raw).map_err(|e| Error::parameter(e.to_string()))?;
    let allowed: &[&str] = match command {
        "CRTPF" => &[
            "FILE", "LIB", "FIELDS", "KEY", "UNIQUE", "DDS", "SRCFILE", "SRCMBR",
        ],
        "CRTLF" => &["FILE", "LIB", "SRCFILE", "SRCLIB", "KEY", "DDS", "SRCMBR"],
        "DSPFFD" => &["FILE", "LIB"],
        "L400DSPJRN" => &["FILE", "LIB", "FROMSEQ", "MAXENT", "RCVID"],
        "L400JRNRCV" => &[
            "FILE", "LIB", "OP", "RCV", "RCVID", "CONFIRM", "FROMID", "MAXENT", "TOFILE", "ATUTC",
        ],
        "DSPFD" => &["FILE", "LIB", "TYPE", "OUTPUT"],
        "DSPDBR" => &["FILE", "LIB", "MBR", "RCDFMT", "OUTPUT"],
        "WRTPFM" => &[
            "FILE", "LIB", "MBR", "VALUES", "KEY", "DATA", "RRN", "REVISION",
        ],
        "DSPPFM" => &["FILE", "LIB", "MBR", "LOCK", "DETAIL"],
        "ADDPFM" => &["FILE", "LIB", "MBR"],
        "CLRPFM" => &["FILE", "LIB", "MBR", "CONFIRM"],
        "STRCMTCTL" | "COMMIT" | "ROLLBACK" => &[],
        "GRTOBJAUT" | "RVKOBJAUT" => &["OBJ", "OBJTYPE", "USER", "GROUP", "AUT"],
        "DSPOBJAUT" => &["OBJ", "OBJTYPE"],
        "CHKOBJAUT" => &["OBJ", "OBJTYPE", "USER", "AUT"],
        _ => return Err(Error::parameter("Unsupported database command")),
    };
    if fields.keys().any(|key| !allowed.contains(&key.as_str())) {
        return Err(Error::parameter("Unsupported command parameter"));
    }
    if command == "CLRPFM"
        && fields
            .get("CONFIRM")
            .is_some_and(|v| !v.eq_ignore_ascii_case("*YES"))
    {
        return Err(Error::parameter(
            "CLRPFM cancelled. Review the member and use CONFIRM(*YES).",
        ));
    }
    match command {
        "STRCMTCTL" => {
            job.begin()?;
            return Ok(("Commitment control started".into(), Vec::new()));
        }
        "COMMIT" => {
            job.commit()?;
            return Ok(("Changes committed".into(), Vec::new()));
        }
        "ROLLBACK" => {
            job.rollback()?;
            return Ok(("Changes rolled back".into(), Vec::new()));
        }
        _ => {}
    }
    if matches!(
        command,
        "GRTOBJAUT" | "RVKOBJAUT" | "DSPOBJAUT" | "CHKOBJAUT"
    ) {
        if !required(&fields, "OBJTYPE")?.eq_ignore_ascii_case("*FILE") {
            return Err(Error::parameter(
                "Database authorities require OBJTYPE(*FILE)",
            ));
        }
        let (library, file) = target(&fields, "OBJ", "LIB", job, false)?;
        let file = job.lookup(&library, &file)?;
        if command == "DSPOBJAUT" {
            let table = job.display_authorities(&file)?;
            return Ok((table.display(), vec![table]));
        }
        let authority = authority_level(required(&fields, "AUT")?)?;
        if command == "CHKOBJAUT" {
            job.check_user_authority(&file, required(&fields, "USER")?, authority)?;
            return Ok(("Authority verified".into(), vec![]));
        }
        if command == "RVKOBJAUT" && authority != 3 {
            return Err(Error::parameter(
                "RVKOBJAUT requires AUT(*ALL) to remove the explicit entry",
            ));
        }
        job.change_authority(
            &file,
            fields.get("USER").map(String::as_str),
            fields.get("GROUP").map(String::as_str),
            (command == "GRTOBJAUT").then_some(authority),
        )?;
        return Ok(("Object authorities changed".into(), vec![]));
    }
    let (library, file) = resolve_target(
        &fields,
        "FILE",
        "LIB",
        job,
        matches!(command, "CRTPF" | "CRTLF"),
    )
    .map_err(Error::before_command)?
    .ok_or_else(|| {
        Error::EmbeddedSql(crate::embedded_sql::wire::Fault::local(
            "42P01",
            "File not found in library list",
        ))
    })?;
    if fields.contains_key("SRCMBR") || (command == "CRTPF" && fields.contains_key("SRCFILE")) {
        if fields
            .keys()
            .any(|k| !["FILE", "LIB", "SRCFILE", "SRCMBR"].contains(&k.as_str()))
        {
            return Err(Error::parameter(
                "Source compilation cannot be combined with inline definitions",
            ));
        }
        let source = crate::service::source::read(
            required(&fields, "SRCFILE").map_err(Error::before_command)?,
            required(&fields, "SRCMBR").map_err(Error::before_command)?,
        )
        .map_err(Error::before_command)?;
        fields.remove("SRCFILE");
        fields.remove("SRCMBR");
        fields.insert("DDS".into(), source);
    }
    let keys = fields
        .get("KEY")
        .map(|v| v.split(',').map(str::to_string).collect::<Vec<_>>())
        .unwrap_or_default();
    if let Some(source) = fields.get("DDS") {
        if fields
            .keys()
            .any(|k| !["FILE", "LIB", "DDS"].contains(&k.as_str()))
        {
            return Err(Error::parameter(
                "DDS cannot be combined with another field, key or source declaration",
            ));
        }
        let definition = crate::dds::parse(source).map_err(|e| Error::parameter(e.to_string()))?;
        authorize_creation(&library, &file).map_err(Error::before_command)?;
        match (command, definition.base.as_ref()) {
            ("CRTPF", None) => job.create_pf_source(
                &library,
                &file,
                definition.fields,
                definition.keys,
                definition.unique,
                Some(source),
            )?,
            ("CRTLF", Some(base)) => {
                let source_fields = BTreeMap::from([("FILE".into(), base.clone())]);
                let (base_library, base_file) = target(&source_fields, "FILE", "LIB", job, false)
                    .map_err(Error::before_command)?;
                let base = job.lookup(&base_library, &base_file)?;
                job.create_lf_source(&library, &file, &base, definition.keys, Some(source))?;
            }
            _ => {
                return Err(Error::parameter(
                    "DDS definition does not match PF/LF command",
                ));
            }
        }
        return Ok(("DDS file created".into(), vec![]));
    }
    if command == "CRTPF" {
        authorize_creation(&library, &file).map_err(Error::before_command)?;
        let unique = match fields.get("UNIQUE").map(String::as_str).unwrap_or("*NO") {
            "*YES" => true,
            "*NO" => false,
            _ => return Err(Error::parameter("UNIQUE requires *YES or *NO")),
        };
        job.create_pf(
            &library,
            &file,
            schema(fields.get("FIELDS")).map_err(Error::before_command)?,
            keys,
            unique,
        )?;
        return Ok(("Physical file created".into(), Vec::new()));
    }
    if command == "CRTLF" {
        authorize_creation(&library, &file).map_err(Error::before_command)?;
        let (source_library, source) =
            target(&fields, "SRCFILE", "SRCLIB", job, false).map_err(Error::before_command)?;
        let base = job.lookup(&source_library, &source)?;
        let keys = if keys.is_empty() {
            base.keys.clone()
        } else {
            keys
        };
        job.create_lf(&library, &file, &base, keys)?;
        return Ok(("Logical file created".into(), Vec::new()));
    }
    let definition = job.lookup(&library, &file)?;
    if command == "L400JRNRCV" {
        if fields.get("OP").is_some_and(|op| op == "RECOVER") {
            let target = recovery_target(&fields).map_err(Error::before_command)?;
            authorize_creation("QTEMP", &target).map_err(Error::before_command)?;
        }
        let output = job.journal_receivers(&definition, &fields)?;
        return Ok((output.message, output.tables));
    }
    if command == "L400DSPJRN" {
        let output = job.journal_entries(&definition, &fields)?;
        return Ok((output.message, output.tables));
    }
    if matches!(command, "DSPFD" | "DSPDBR") {
        if fields.get("OUTPUT").is_some_and(|value| value != "*") {
            return Err(Error::parameter(
                "OUTPUT supports *; print and outfile output are not implemented",
            ));
        }
        let output = if command == "DSPFD" {
            job.describe_file(&definition, &fields)?
        } else {
            job.database_relations(&definition, &fields)?
        };
        return Ok((output.message, output.tables));
    }
    if command == "DSPFFD" {
        let table = job.field_information(&definition)?;
        return Ok((table.display(), vec![table]));
    }
    let member = fields.get("MBR").map(String::as_str).unwrap_or("*FIRST");
    let member = if member.eq_ignore_ascii_case("*FIRST") {
        FIRST_MEMBER
    } else {
        member
    };
    let message = match command {
        "ADDPFM" => {
            required(&fields, "MBR").map_err(Error::before_command)?;
            job.add_member(&definition, member)?;
            Ok("Member added".into())
        }
        "CLRPFM" => Ok(format!(
            "{} record(s) removed",
            job.clear_member(&definition, member)?
        )),
        "DSPPFM" => {
            let lock = match fields.get("LOCK").map(String::as_str).unwrap_or("*NONE") {
                "*NONE" => false,
                "*UPDATE" => true,
                _ => return Err(Error::parameter("LOCK requires *NONE or *UPDATE")),
            };
            let table = match fields.get("DETAIL").map(String::as_str).unwrap_or("*DATA") {
                "*DATA" => job.read_records(&definition, member, lock)?,
                "*EDIT" => job.read_for_edit(&definition, member, lock)?,
                _ => return Err(Error::parameter("DETAIL requires *DATA or *EDIT")),
            };
            return Ok((table.display(), vec![table]));
        }
        "WRTPFM" => {
            let values: Values = if let Some(source) = fields.get("VALUES") {
                if fields.contains_key("KEY") || fields.contains_key("DATA") {
                    return Err(Error::parameter("VALUES cannot be combined with KEY/DATA"));
                }
                record_values(source)?
            } else {
                [
                    (
                        "KEY".into(),
                        Some(
                            required(&fields, "KEY")
                                .map_err(Error::before_command)?
                                .into(),
                        ),
                    ),
                    (
                        "DATA".into(),
                        Some(
                            required(&fields, "DATA")
                                .map_err(Error::before_command)?
                                .into(),
                        ),
                    ),
                ]
                .into()
            };
            let rrn = fields
                .get("RRN")
                .map(|v| {
                    v.parse::<i64>()
                        .ok()
                        .filter(|rrn| *rrn > 0)
                        .ok_or_else(|| Error::parameter("Invalid RRN"))
                })
                .transpose()?;
            let written = match fields.get("REVISION") {
                Some(revision) => {
                    let rrn = rrn.ok_or_else(|| Error::parameter("REVISION requires RRN"))?;
                    if revision.is_empty()
                        || revision.len() > 128
                        || !revision.bytes().all(|b| b.is_ascii_graphic())
                    {
                        return Err(Error::parameter("Invalid record revision"));
                    }
                    job.update_reviewed(&definition, member, &values, rrn, revision)?
                }
                None => job.write_record(&definition, member, &values, rrn)?,
            };
            Ok(format!("Record written: RRN({written})"))
        }
        _ => Err(Error::parameter("Unsupported database command")),
    }?;
    Ok((message, Vec::new()))
}

fn authority_level(value: &str) -> Result<i16> {
    match value {
        "*EXCLUDE" => Ok(0),
        "*USE" => Ok(1),
        "*CHANGE" => Ok(2),
        "*ALL" => Ok(3),
        _ => Err(invalid("AUT requires *EXCLUDE, *USE, *CHANGE or *ALL")),
    }
}

#[cfg(test)]
mod tests;
