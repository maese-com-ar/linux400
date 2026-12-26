//! Source members are owned by the authenticated service, including legacy SRC files.
use super::{CommandOutput, ResultTable};
use crate::{
    auth::{L400Authority, L400Identity},
    data::{CatalogLookup, Error, Result},
    object,
};
pub(super) mod catalog;
pub(crate) mod compilation;
pub(super) mod records;
use sha2::Digest;
use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};
use xattr::FileExt;
const LIMIT: usize = 65536;
fn invalid(e: impl std::fmt::Display) -> Error {
    Error::Invalid(e.to_string())
}
fn required<'a>(fields: &'a BTreeMap<String, String>, key: &str) -> Result<&'a str> {
    fields
        .get(key)
        .map(String::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| invalid(format!("{key} is required")))
}
fn component(value: &str) -> Result<String> {
    let value = value.to_ascii_uppercase();
    object::validate_object_name(&value).map_err(invalid)?;
    Ok(value)
}
/// Resolve only the supported copy selector, in the same name order as PDM.
/// The caller has authorized the SRC file and holds the service catalog lock.
fn member_name(file: &Path, command: &str, requested: &str) -> Result<String> {
    if command != "CPYSRCF" || !requested.eq_ignore_ascii_case("*FIRST") {
        return component(requested);
    }
    let mut names = Vec::new();
    for entry in fs::read_dir(file)?.take(1001) {
        let name = entry?
            .file_name()
            .into_string()
            .map_err(|_| invalid("Source member name is not UTF8"))?;
        if component(&name)? != name {
            return Err(invalid(
                "Source member name is not canonical; review the catalog",
            ));
        }
        names.push(name);
    }
    if names.len() > 1000 {
        return Err(invalid("Source file exceeds 1000 members"));
    }
    names.sort();
    names
        .into_iter()
        .next()
        .ok_or_else(|| invalid("Source file has no members"))
}
fn target(spec: &str, creating: bool) -> Result<PathBuf> {
    let root = object::resolve_l400_root();
    if creating {
        object::resolve_object_path(&root, spec, Some("*CURLIB"))
    } else {
        object::resolve_typed_object_path(&root, spec, None, "*FILE")
    }
    .map_err(invalid)
}
fn library(path: &Path, authority: L400Authority) -> Result<()> {
    let parent = path.parent().ok_or_else(|| invalid("Missing library"))?;
    if fs::symlink_metadata(parent)?.file_type().is_symlink() {
        return Err(invalid("Library cannot be a symbolic link"));
    }
    let name = parent
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| invalid("Invalid library"))?;
    super::catalog::library_authority(name, authority)
}
fn authorize(path: &Path, authority: L400Authority) -> Result<()> {
    library(path, L400Authority::Use)?;
    if fs::symlink_metadata(path)?.file_type().is_symlink() {
        return Err(invalid("Source file cannot be a symbolic link"));
    }
    let object = object::describe_object(path).map_err(invalid)?;
    if object.objtype != "*FILE" || object.attribute.as_deref() != Some("SRC") || !path.is_dir() {
        return Err(invalid("A source file with attribute SRC is required"));
    }
    if !crate::auth::check_authority_for_identity(path, &L400Identity::from_env(), authority)
        .map_err(invalid)?
    {
        return Err(invalid("Authority insufficient for source file"));
    }
    Ok(())
}
pub(crate) fn manages(raw: &str) -> bool {
    crate::cl::parse_fields(raw)
        .ok()
        .and_then(|f| f.get("FILE").and_then(|s| target(s, false).ok()))
        .and_then(|p| object::describe_object(&p).ok())
        .is_some_and(|o| o.objtype == "*FILE" && o.attribute.as_deref() == Some("SRC"))
}
struct Snapshot {
    content: String,
    revision: String,
    source_type: String,
    text: String,
    records: Option<records::Records>,
    encoded_records: Option<Vec<u8>>,
}
fn snapshot(file: &Path, member: &str) -> Result<Snapshot> {
    let path = file.join(component(member)?);
    let input = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(&path)?;
    let file_id = super::filesystem::object_id(file).map_err(invalid)?;
    snapshot_input(&file_id, &path, &input)
}
fn snapshot_input(file_id: &str, path: &Path, input: &fs::File) -> Result<Snapshot> {
    let meta = input.metadata()?;
    if !meta.is_file() || meta.nlink() != 1 || meta.len() > LIMIT as u64 {
        return Err(invalid(
            "Source member requires a regular single-link file of at most 65536 bytes",
        ));
    }
    let mut content = String::new();
    input
        .take((LIMIT + 1) as u64)
        .read_to_string(&mut content)?;
    validate_content(&content)?;
    let attribute = |name: &str| -> Result<Option<String>> {
        input
            .get_xattr(name)?
            .map(|bytes| String::from_utf8(bytes).map_err(invalid))
            .transpose()
    };
    let source_type = attribute("user.l400.srctype")?.unwrap_or_else(|| {
        path.extension()
            .map(|s| s.to_string_lossy().to_ascii_uppercase())
            .unwrap_or_else(|| "SRC".into())
    });
    let text = attribute("user.l400.text")?.unwrap_or_default();
    let encoded_records = input.get_xattr(records::ATTRIBUTE)?;
    let records = encoded_records
        .as_deref()
        .map(|bytes| records::Records::decode(&content, bytes))
        .transpose()?;
    let mut hash = sha2::Sha256::new();
    hash.update(file_id.as_bytes());
    for value in [
        meta.dev(),
        meta.ino(),
        meta.mtime() as u64,
        meta.mtime_nsec() as u64,
    ] {
        hash.update(value.to_le_bytes());
    }
    for value in [&content, &source_type, &text] {
        hash.update(value.len().to_le_bytes());
        hash.update(value.as_bytes());
    }
    if let Some(bytes) = &encoded_records {
        hash.update(b"L400SRC_RECORD_METADATA");
        hash.update(bytes.len().to_le_bytes());
        hash.update(bytes);
    }
    let revision = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    Ok(Snapshot {
        content,
        revision,
        source_type,
        text,
        records,
        encoded_records,
    })
}
fn validate_content(value: &str) -> Result<()> {
    if value.len() > LIMIT || value.contains('\0') {
        Err(invalid("Source exceeds 65536 bytes or contains NUL"))
    } else {
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CompilationMember {
    pub name: String,
    pub reference: String,
    pub file_id: String,
    pub content: String,
}
pub(crate) fn read(spec: &str, member: &str) -> Result<String> {
    read_for_compilation(spec, member).map(|source| source.content)
}
pub(crate) fn read_for_compilation(spec: &str, member: &str) -> Result<CompilationMember> {
    let file = target(spec, false)?;
    authorize(&file, L400Authority::Use)?;
    let name = component(member)?;
    Ok(CompilationMember {
        reference: format!(
            "{}/{}({name})",
            file.parent()
                .unwrap()
                .file_name()
                .unwrap()
                .to_string_lossy(),
            file.file_name().unwrap().to_string_lossy()
        ),
        name,
        file_id: super::filesystem::object_id(&file).map_err(invalid)?,
        content: snapshot(&file, member)?.content,
    })
}
fn output(columns: &[&str], rows: Vec<Vec<Option<String>>>) -> CommandOutput {
    let table = ResultTable {
        columns: columns.iter().map(|s| s.to_string()).collect(),
        rows,
    };
    CommandOutput {
        message: table.display(),
        tables: vec![table],
    }
}
fn state(value: Snapshot) -> CommandOutput {
    let records = value
        .records
        .clone()
        .unwrap_or_else(|| records::Records::unknown(&value.content));
    let mut out = output(
        &["CONTENT", "REVISION", "SRCTYPE", "TEXT"],
        vec![vec![
            Some(value.content),
            Some(value.revision),
            Some(value.source_type),
            Some(value.text),
        ]],
    );
    out.tables.extend(records.tables(value.records.is_some()));
    out.message = out
        .tables
        .iter()
        .map(ResultTable::display)
        .collect::<Vec<_>>()
        .join("\n");
    out
}
pub(crate) fn execute(
    job: Option<&dyn CatalogLookup>,
    command: &str,
    raw: &str,
) -> Result<CommandOutput> {
    let mut fields = crate::cl::parse_fields(raw).map_err(invalid)?;
    let allowed: &[&str] = match command {
        "CRTSRCPF" => &["FILE", "TEXT"],
        "ADDPFM" => &["FILE", "MBR", "SRCTYPE", "TEXT"],
        "CPYMBR" => &["FILE", "MBR", "TOFILE", "TOMBR", "REVISION"],
        "CPYSRCF" => &[
            "FROMFILE",
            "FROMMBR",
            "TOFILE",
            "TOMBR",
            "MBROPT",
            "TEXT",
            "SRCTYPE",
            "REVISION",
            "TOREVISION",
        ],
        "CHGMBRD" | "CHGPFM" => &["FILE", "MBR", "SRCTYPE", "TEXT", "REVISION"],
        "DLTMBR" => &["FILE", "MBR", "CONFIRM", "REVISION"],
        "RMVM" => &["FILE", "MBR", "REVISION"],
        "WRKMBRPDM" => &["FILE", "MBR"],
        "L400SRC" => &["FILE", "MBR", "OP", "CONTENT", "REVISION"],
        _ => return Err(invalid("Unsupported source command")),
    };
    if fields.keys().any(|k| !allowed.contains(&k.as_str())) {
        return Err(invalid("Unsupported source parameter"));
    }
    if command == "CPYSRCF" {
        let file = required(&fields, "FROMFILE")?.to_string();
        let member = required(&fields, "FROMMBR")?.to_string();
        required(&fields, "TOFILE")?;
        fields.insert("FILE".into(), file);
        fields.insert("MBR".into(), member);
    }
    let root = object::resolve_l400_root();
    let file = target(required(&fields, "FILE")?, command == "CRTSRCPF")?;
    if command == "CRTSRCPF" {
        library(&file, L400Authority::Change)?;
        if let Some(job) = job {
            let lib = file
                .parent()
                .and_then(Path::file_name)
                .and_then(|s| s.to_str())
                .ok_or_else(|| invalid("Missing library"))?;
            let name = file
                .file_name()
                .and_then(|s| s.to_str())
                .ok_or_else(|| invalid("Missing file"))?;
            if job.contains_file(lib, name)? {
                return Err(invalid("Name occupied by a database file"));
            }
        }
        let text = fields.get("TEXT").map(String::as_str).unwrap_or("");
        if text.len() > 256 || text.contains('\0') {
            return Err(invalid("Invalid source file text"));
        }
        super::filesystem::create_source_file(&root, &file, text)?;
        return Ok("Source file created".to_string().into());
    }
    let modifying = matches!(command, "ADDPFM" | "CHGMBRD" | "CHGPFM")
        || (command == "L400SRC" && fields.get("OP").is_some_and(|v| v == "WRITE"));
    authorize(
        &file,
        if matches!(command, "RMVM" | "DLTMBR") {
            L400Authority::All
        } else if modifying {
            L400Authority::Change
        } else {
            L400Authority::Use
        },
    )?;
    if command == "WRKMBRPDM" {
        let pattern = fields.get("MBR").map(String::as_str).unwrap_or("*ALL");
        let mut members = fs::read_dir(&file)?
            .take(1001)
            .map(|entry| entry.map(|e| e.file_name().to_string_lossy().into_owned()))
            .collect::<std::io::Result<Vec<_>>>()?;
        if members.len() > 1000 {
            return Err(invalid("Source file exceeds 1000 members"));
        }
        members.sort();
        let mut rows = vec![];
        for member in members {
            if !crate::cl::selection_matches(pattern, &member) {
                continue;
            }
            let data = snapshot(&file, &member)?;
            rows.push(vec![
                Some(member),
                Some(data.source_type),
                Some(data.text),
                Some(data.content.len().to_string()),
                Some(data.revision),
            ]);
        }
        return Ok(output(
            &["MEMBER", "SRCTYPE", "TEXT", "SIZE", "REVISION"],
            rows,
        ));
    }
    let member = member_name(&file, command, required(&fields, "MBR")?)?;
    if command == "ADDPFM" {
        let source_type = fields.get("SRCTYPE").cloned().unwrap_or_else(|| {
            member
                .rsplit_once('.')
                .map(|(_, ext)| ext.to_string())
                .unwrap_or_else(|| "SRC".into())
        });
        let source_type = validate_type(&source_type)?;
        let text = fields.get("TEXT").map(String::as_str).unwrap_or("");
        validate_text(text)?;
        super::filesystem::write_source_member(
            &root,
            &file.join(&member),
            "",
            &super::filesystem::SourceMemberMetadata {
                source_type: &source_type.to_ascii_uppercase(),
                text,
                records: Some(&records::Records::unknown("").encode("")?),
            },
            false,
            command,
        )?;
        return Ok(state(snapshot(&file, &member)?));
    }
    if matches!(
        command,
        "CPYMBR" | "CPYSRCF" | "CHGMBRD" | "CHGPFM" | "DLTMBR" | "RMVM"
    ) {
        let previous = snapshot(&file, &member)?;
        check_revision(fields.get("REVISION"), &previous)?;
        match command {
            "CPYMBR" | "CPYSRCF" => {
                return copy_member(command, &fields, &file, &member, &previous);
            }
            "CHGMBRD" | "CHGPFM" => {
                let source_type = match fields.get("SRCTYPE").map(String::as_str) {
                    None | Some("*SAME") => previous.source_type.clone(),
                    Some(value) => validate_type(value)?,
                };
                let text = match fields.get("TEXT").map(String::as_str) {
                    None | Some("*SAME") => previous.text.as_str(),
                    Some("*BLANK") => "",
                    Some(value) => value,
                };
                validate_text(text)?;
                super::filesystem::write_source_member(
                    &root,
                    &file.join(&member),
                    &previous.content,
                    &super::filesystem::SourceMemberMetadata {
                        source_type: &source_type,
                        text,
                        records: previous
                            .records
                            .as_ref()
                            .map(|r| r.encode(&previous.content))
                            .transpose()?
                            .as_deref(),
                    },
                    true,
                    command,
                )?;
                return Ok("Member description changed".to_string().into());
            }
            _ => {
                if command == "DLTMBR" && fields.get("CONFIRM").map(String::as_str) != Some("*YES")
                {
                    return Err(invalid("DLTMBR requires CONFIRM(*YES)"));
                }
                super::filesystem::remove_source_member(&root, &file.join(&member), command)?;
                return Ok("Member removed".to_string().into());
            }
        }
    }
    match required(&fields, "OP")? {
        "READ" if !fields.contains_key("CONTENT") && !fields.contains_key("REVISION") => {
            Ok(state(snapshot(&file, &member)?))
        }
        "WRITE" => {
            let content = fields
                .get("CONTENT")
                .ok_or_else(|| invalid("CONTENT is required"))?;
            validate_content(content)?;
            let previous = snapshot(&file, &member)?;
            if required(&fields, "REVISION")? != previous.revision {
                return Err(invalid("Source member changed; reload before saving"));
            }
            super::filesystem::write_source_member(
                &root,
                &file.join(&member),
                content,
                &super::filesystem::SourceMemberMetadata {
                    source_type: &previous.source_type,
                    text: &previous.text,
                    records: previous
                        .records
                        .as_ref()
                        .map(|r| r.updated(&previous.content, content, records::utc_today()?))
                        .transpose()?
                        .as_ref()
                        .map(|r| r.encode(content))
                        .transpose()?
                        .as_deref(),
                },
                true,
                command,
            )?;
            Ok(state(snapshot(&file, &member)?))
        }
        _ => Err(invalid(
            "L400SRC requires OP(READ) or OP(WRITE) with its declared parameters",
        )),
    }
}

fn validate_type(value: &str) -> Result<String> {
    let value = value.to_ascii_uppercase();
    if value == "*NONE" {
        return Ok(value);
    }
    if value.is_empty()
        || value.len() > 10
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'@' | b'#' | b'$'))
        || !matches!(value.as_bytes()[0], b'A'..=b'Z' | b'@' | b'#' | b'$')
    {
        return Err(invalid("Invalid source type"));
    }
    Ok(value)
}
fn validate_text(value: &str) -> Result<()> {
    if value.len() > 256 || value.contains('\0') {
        return Err(invalid("Invalid member text"));
    }
    Ok(())
}
fn check_revision(expected: Option<&String>, current: &Snapshot) -> Result<()> {
    if expected.is_some_and(|value| value != &current.revision) {
        return Err(invalid("Source member changed; refresh the selection"));
    }
    Ok(())
}
fn copy_member(
    command: &str,
    fields: &BTreeMap<String, String>,
    source_file: &Path,
    source_member: &str,
    source: &Snapshot,
) -> Result<CommandOutput> {
    let destination = match fields.get("TOFILE") {
        Some(spec) => target(spec, false)?,
        None => source_file.to_path_buf(),
    };
    authorize(&destination, L400Authority::Change)?;
    let member = match fields.get("TOMBR").map(String::as_str) {
        Some("*FROMMBR") | None if command == "CPYSRCF" => source_member.to_string(),
        Some(value) => component(value)?,
        None => return Err(invalid("TOMBR is required")),
    };
    let path = destination.join(&member);
    if path == source_file.join(source_member) {
        return Err(invalid("Source and destination members must differ"));
    }
    let existing = match fs::symlink_metadata(&path) {
        Ok(_) => Some(snapshot(&destination, &member)?),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(error.into()),
    };
    if command == "CPYMBR" && existing.is_some() {
        return Err(invalid("Target member already exists"));
    }
    if let Some(revision) = fields.get("TOREVISION") {
        match (&existing, revision.as_str()) {
            (None, "*NEW") => {}
            (Some(current), _) => check_revision(Some(revision), current)?,
            _ => return Err(invalid("Target member changed; refresh the selection")),
        }
    }
    let mode = fields
        .get("MBROPT")
        .map(String::as_str)
        .unwrap_or("*REPLACE");
    if !matches!(mode, "*ADD" | "*REPLACE") {
        return Err(invalid("MBROPT requires *ADD or *REPLACE"));
    }
    let content = if mode == "*ADD" {
        let prefix = existing.as_ref().map(|s| s.content.as_str()).unwrap_or("");
        let separator =
            if !prefix.is_empty() && !source.content.is_empty() && !prefix.ends_with('\n') {
                "\n"
            } else {
                ""
            };
        format!("{prefix}{separator}{}", source.content)
    } else {
        source.content.clone()
    };
    validate_content(&content)?;
    let select = |key: &str| -> Result<&Snapshot> {
        match fields.get(key).map(String::as_str).unwrap_or("*SAME") {
            "*SAME" => Ok(existing.as_ref().unwrap_or(source)),
            "*FROMMBR" => Ok(source),
            _ => Err(invalid(format!("{key} requires *SAME or *FROMMBR"))),
        }
    };
    let source_type = &select("SRCTYPE")?.source_type;
    let text = &select("TEXT")?.text;
    validate_type(source_type)?;
    validate_text(text)?;
    super::filesystem::write_source_member(
        &object::resolve_l400_root(),
        &path,
        &content,
        &super::filesystem::SourceMemberMetadata {
            source_type,
            text,
            records: Some(
                &records::Records::copied(
                    &source.content,
                    source.records.as_ref(),
                    existing
                        .as_ref()
                        .map(|s| (s.content.as_str(), s.records.as_ref())),
                    mode == "*ADD",
                )
                .encode(&content)?,
            ),
        },
        existing.is_some(),
        command,
    )?;
    let message = if fields
        .get("FROMMBR")
        .is_some_and(|value| value.eq_ignore_ascii_case("*FIRST"))
    {
        format!("First member selected: {source_member}. Member copied.")
    } else {
        "Member copied".into()
    };
    Ok(message.into())
}

#[cfg(test)]
mod member_selection_tests {
    use super::*;
    use std::os::unix::ffi::OsStrExt;
    #[test]
    fn first_is_name_order_not_creation_order_and_other_operations_stay_exact() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["Z", "FIRST", "A1", "A.C"] {
            fs::write(dir.path().join(name), name).unwrap();
        }
        assert_eq!(member_name(dir.path(), "CPYSRCF", "*first").unwrap(), "A.C");
        assert_eq!(
            member_name(dir.path(), "CPYSRCF", "first").unwrap(),
            "FIRST"
        );
        assert_eq!(member_name(dir.path(), "CPYMBR", "A1").unwrap(), "A1");
        for cmd in ["CPYMBR", "RMVM", "DLTMBR", "ADDPFM", "L400SRC"] {
            assert!(member_name(dir.path(), cmd, "*FIRST").is_err());
        }
        for value in ["*ALL", "*LAST", "A*", "../A", "A/B"] {
            assert!(member_name(dir.path(), "CPYSRCF", value).is_err());
        }
    }
    #[test]
    fn empty_noncanonical_and_non_utf8_names_are_not_skipped_or_aliased() {
        let dir = tempfile::tempdir().unwrap();
        assert!(member_name(dir.path(), "CPYSRCF", "*FIRST").is_err());
        fs::write(dir.path().join("A"), "valid").unwrap();
        let lower = dir.path().join("lower");
        fs::write(&lower, "legacy").unwrap();
        assert!(member_name(dir.path(), "CPYSRCF", "*FIRST").is_err());
        fs::remove_file(lower).unwrap();
        fs::write(
            dir.path().join(std::ffi::OsStr::from_bytes(b"\xff")),
            "legacy",
        )
        .unwrap();
        assert!(member_name(dir.path(), "CPYSRCF", "*FIRST").is_err());
    }
    #[test]
    fn thousand_names_are_complete_and_extra_entry_refuses_without_truncation() {
        let dir = tempfile::tempdir().unwrap();
        for i in (0..1000).rev() {
            fs::write(dir.path().join(format!("M{i:09}")), []).unwrap();
        }
        assert_eq!(
            member_name(dir.path(), "CPYSRCF", "*FIRST").unwrap(),
            "M000000000"
        );
        fs::write(dir.path().join("Z"), []).unwrap();
        assert!(
            member_name(dir.path(), "CPYSRCF", "*FIRST")
                .unwrap_err()
                .to_string()
                .contains("1000")
        );
    }
}
