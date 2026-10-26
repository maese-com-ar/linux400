//! Authorized RPGREC1 source snapshot; data only, no worker execution.
use super::{invalid, io};
use crate::service::source::{self, CompilationMember};
use std::collections::BTreeMap;
pub(super) struct Snapshot {
    pub source: CompilationMember,
    pub bytes: Vec<u8>,
}
fn selection<'a>(
    fields: &'a BTreeMap<String, String>,
    command: &str,
) -> io::Result<Option<(&'a str, &'a str)>> {
    match (fields.get("RCDSRCFILE"), fields.get("RCDSRCMBR")) {
        (None, None) => Ok(None),
        (Some(file), Some(member)) => {
            if command != "CRTRPGPGM"
                || [
                    "RPTSRCFILE",
                    "RPTSRCMBR",
                    "INCSRCFILE",
                    "INCSRCMBR",
                    "MODULE",
                ]
                .iter()
                .any(|k| fields.contains_key(*k))
                || fields
                    .get("SRCFMT")
                    .is_some_and(|s| !s.eq_ignore_ascii_case("*FREE"))
                || fields
                    .get("SQLPREFIX")
                    .is_some_and(|s| !s.eq_ignore_ascii_case("*NONE"))
            {
                return Err(invalid(
                    "RPGREC1 requires free CRTRPGPGM without report/includes/modules/COBOL SQL profile",
                ));
            }
            let parts = file.split('/').collect::<Vec<_>>();
            if parts.len() != 2
                || parts
                    .iter()
                    .any(|s| crate::object::validate_object_name(s).is_err())
                || crate::object::validate_object_name(member).is_err()
            {
                return Err(invalid("Qualified RCDSRCFILE and one RCDSRCMBR required"));
            }
            Ok(Some((file, member)))
        }
        _ => Err(invalid("RCDSRCFILE and RCDSRCMBR required together")),
    }
}
pub(super) fn read(
    fields: &BTreeMap<String, String>,
    command: &str,
) -> io::Result<Option<Snapshot>> {
    let Some((file, member)) = selection(fields, command)? else {
        return Ok(None);
    };
    let source = source::read_for_compilation(file, member).map_err(invalid)?;
    let c = l400_rpg_frontend::record_program::Config::decode(source.content.as_bytes())
        .map_err(invalid)?;
    let d = crate::compiler::rpg::descriptor(fields, &"0".repeat(64)).map_err(invalid)?;
    if d.profile != "records"
        || d.prefix != c.prefix
        || d.parameters != c.parameters
        || d.results != c.results
    {
        return Err(invalid(
            "RPGREC1 prefix/PARMVAR/RESULTVAR differ from source config",
        ));
    }
    Ok(Some(Snapshot {
        source,
        bytes: c.bytes().map_err(invalid)?,
    }))
}
pub(super) fn revalidate(
    fields: &BTreeMap<String, String>,
    command: &str,
    old: Option<&Snapshot>,
) -> io::Result<()> {
    let now = read(fields, command)?;
    match (old, now.as_ref()) {
        (None, None) => Ok(()),
        (Some(a), Some(b))
            if a.source.reference == b.source.reference
                && a.source.file_id == b.source.file_id
                && a.source.content == b.source.content
                && a.bytes == b.bytes =>
        {
            Ok(())
        }
        _ => Err(invalid(
            "Record config identity/content/authority changed before publication",
        )),
    }
}
pub(super) fn manifest(s: Option<&Snapshot>, manifest: &mut Option<String>) -> io::Result<()> {
    if let Some(s) = s {
        let m = manifest
            .as_mut()
            .ok_or_else(|| invalid("Missing source provenance"))?;
        m.push_str(&format!("rpg_records_schema=RPGREC1\nrpg_records_source={}\nrpg_records_file_id={}\nrpg_records_source_sha256={}\nrpg_records_config_sha256={}\n",s.source.reference,s.source.file_id,crate::spool::digest(s.source.content.as_bytes()),crate::spool::digest(&s.bytes)));
        if m.len() > 2048 {
            return Err(invalid("Input manifest exceeds2048 bytes"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selection_rejects_partial_mixed_or_unqualified_profiles() {
        let mut f = BTreeMap::new();
        assert!(selection(&f, "CRTRPGPGM").unwrap().is_none());
        f.insert("RCDSRCFILE".into(), "APP/SRC".into());
        assert!(selection(&f, "CRTRPGPGM").is_err());
        f.insert("RCDSRCMBR".into(), "SETUP".into());
        assert!(selection(&f, "CRTRPGPGM").unwrap().is_some());
        for cmd in ["CRTPGM", "CRTCBLPGM", "CRTCLPGM"] {
            assert!(selection(&f, cmd).is_err());
        }
        for (k, v) in [
            ("RPTSRCFILE", "APP/R"),
            ("MODULE", "APP/M"),
            ("SRCFMT", "*COLUMN"),
            ("SQLPREFIX", "X"),
        ] {
            let mut bad = f.clone();
            bad.insert(k.into(), v.into());
            assert!(selection(&bad, "CRTRPGPGM").is_err());
        }
        f.insert("RCDSRCMBR".into(), "../X".into());
        assert!(selection(&f, "CRTRPGPGM").is_err());
    }
}
