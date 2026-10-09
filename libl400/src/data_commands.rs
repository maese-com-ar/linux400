//! Command adapters for the existing record and queue backend.
//! Transactional SQL/record integration is tracked separately by D04.

use crate::auth::{L400Authority, L400Identity, check_authority_for_identity};
use crate::db::{self, PfField, PfSchema, PhysicalFile};
use crate::dtaq::DataQueue;
use crate::object::{
    describe_object, resolve_l400_root, resolve_object_path, validate_object_name,
};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
#[error("{detail}")]
pub struct CommandError {
    pub code: &'static str,
    pub detail: String,
}

type Result<T> = std::result::Result<T, CommandError>;

fn error(code: &'static str, detail: impl ToString) -> CommandError {
    CommandError {
        code,
        detail: detail.to_string(),
    }
}

fn backend(detail: impl ToString) -> CommandError {
    error("CPF0001", detail)
}

fn invalid(detail: impl ToString) -> CommandError {
    error("CPF0006", detail)
}

fn required<'a>(fields: &'a BTreeMap<String, String>, name: &str) -> Result<&'a str> {
    fields
        .get(name)
        .map(String::as_str)
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| invalid(format!("{name} is required")))
}

fn authorize(path: &Path, authority: L400Authority) -> Result<()> {
    if check_authority_for_identity(path, &L400Identity::from_env(), authority).map_err(backend)? {
        Ok(())
    } else {
        Err(error("CPF2204", "Authority insufficient"))
    }
}

fn object_path(fields: &BTreeMap<String, String>, key: &str) -> Result<PathBuf> {
    resolve_object_path(
        &resolve_l400_root(),
        required(fields, key)?,
        fields.get("LIB").map(String::as_str),
    )
    .map_err(invalid)
}

fn creation_target(path: &Path) -> Result<(&Path, &str)> {
    if path.exists() {
        return Err(error("CPF0001", "Object already exists"));
    }
    let parent = path.parent().ok_or_else(|| invalid("Missing library"))?;
    let library = describe_object(parent).map_err(backend)?;
    if library.objtype != "*LIB" {
        return Err(error("CPF9802", "Target is not a library"));
    }
    authorize(parent, L400Authority::Change)?;
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| invalid("Invalid name"))?;
    validate_object_name(name).map_err(invalid)?;
    Ok((parent, name))
}

fn existing(
    path: &Path,
    kind: &str,
    attribute: Option<&str>,
    authority: L400Authority,
) -> Result<()> {
    if !path.exists() {
        return Err(error("CPF9801", "Object not found"));
    }
    if let Some(parent) = path.parent() {
        authorize(parent, L400Authority::Use)?;
    }
    let object = describe_object(path).map_err(backend)?;
    if object.objtype != kind
        || attribute.is_some_and(|attr| object.attribute.as_deref() != Some(attr))
    {
        return Err(error("CPF9802", "Object type or attribute incorrect"));
    }
    authorize(path, authority)
}

fn member(fields: &BTreeMap<String, String>) -> Result<String> {
    let value = fields
        .get("MBR")
        .map(String::as_str)
        .unwrap_or("*FIRST")
        .trim()
        .to_uppercase();
    if value == "*FIRST" {
        Ok(db::DEFAULT_PF_MEMBER.into())
    } else {
        validate_object_name(&value).map_err(invalid)?;
        Ok(value)
    }
}

fn schema(fields: &BTreeMap<String, String>) -> Result<PfSchema> {
    let record_len = fields
        .get("RCDLEN")
        .map(String::as_str)
        .unwrap_or("80")
        .parse::<u32>()
        .map_err(|_| invalid("Invalid RCDLEN"))?;
    if record_len == 0 || record_len > 1_048_576 {
        return Err(invalid("RCDLEN must be between 1 and 1048576 bytes"));
    }
    let mut schema = PfSchema::minimal(record_len);
    if let Some(spec) = fields.get("FIELDS") {
        for field in spec.split(',') {
            let pieces = field.splitn(4, ':').collect::<Vec<_>>();
            if pieces.len() < 3 {
                return Err(invalid("FIELDS requires NAME:TYPE:LENGTH[:TEXT]"));
            }
            let name = pieces[0].trim().to_uppercase();
            let type_ = pieces[1].trim().to_uppercase();
            if !matches!(name.as_str(), "KEY" | "DATA") || !matches!(type_.as_str(), "CHAR" | "NUM")
            {
                return Err(error(
                    "CPF9898",
                    "This backend supports KEY/DATA fields of type CHAR or NUM",
                ));
            }
            if schema.fields.iter().any(|field| field.name == name) {
                return Err(invalid("Duplicate field"));
            }
            let length = pieces[2]
                .trim()
                .parse::<u32>()
                .map_err(|_| invalid("Invalid field length"))?;
            if length == 0 || length > record_len {
                return Err(invalid("Field length exceeds record length or is zero"));
            }
            schema.fields.push(PfField {
                name,
                type_,
                length,
                text: pieces.get(3).map(|v| v.to_string()),
            });
        }
    }
    if fields
        .get("KEY")
        .is_some_and(|key| !key.eq_ignore_ascii_case("KEY"))
    {
        return Err(error("CPF9898", "This backend supports KEY(KEY) only"));
    }
    Ok(schema)
}

fn command_fields(command: &str, raw: &str) -> Result<BTreeMap<String, String>> {
    let mut fields = crate::cl::parse_fields(raw).map_err(invalid)?;
    let allowed: &[&str] = match command {
        "CRTPF" => &["FILE", "LIB", "RCDLEN", "FIELDS", "KEY", "TEXT"],
        "CRTLF" => &["FILE", "LIB", "SRCFILE", "SRCLIB", "KEY", "TEXT"],
        "DSPPFM" | "ADDPFM" => &["FILE", "LIB", "MBR"],
        "WRTPFM" => &["FILE", "LIB", "MBR", "KEY", "DATA"],
        "CLRPFM" => &["FILE", "LIB", "MBR", "CONFIRM"],
        "CRTDTAQ" => &["DTAQ", "LIB"],
        "SNDDTAQ" => &["DTAQ", "LIB", "MSG", "OBJID"],
        "RCVDTAQ" => &["DTAQ", "LIB", "WAIT", "OBJID"],
        "DSPDTAQ" => &["DTAQ", "OBJ", "LIB"],
        _ => return Err(invalid("Unknown data command")),
    };
    if let Some(key) = fields.keys().find(|key| !allowed.contains(&key.as_str())) {
        return Err(invalid(format!("Unknown parameter {key}")));
    }
    if command == "DSPDTAQ"
        && let Some(object) = fields.remove("OBJ")
        && fields.insert("DTAQ".into(), object).is_some()
    {
        return Err(invalid("Specify DTAQ or OBJ, not both"));
    }
    Ok(fields)
}

fn queue_identity(path: &Path) -> Result<String> {
    let id = crate::storage::read_string_attr(path, crate::object::L400_ID_ATTR)
        .map_err(backend)?
        .ok_or_else(|| backend("Queue has no stable identity"))?;
    if id.is_empty()
        || id.len() > 128
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.:".contains(&b))
    {
        return Err(backend("Invalid queue identity"));
    }
    Ok(id)
}

pub(crate) fn display_queue(raw: &str) -> Result<crate::service::CommandOutput> {
    let fields = command_fields("DSPDTAQ", raw)?;
    let path = object_path(&fields, "DTAQ")?;
    existing(&path, "*DTAQ", None, L400Authority::Use)?;
    let identity = queue_identity(&path)?;
    let object = describe_object(&path).map_err(backend)?;
    let rows = DataQueue::open(&path)
        .map_err(backend)?
        .read_all_bounded(1024, 128 * 1024)
        .map_err(backend)?;
    let mut message = "SEQUENCE MESSAGE\n".to_string();
    for (sequence, bytes) in &rows {
        message.push_str(&format!("{sequence} {}\n", String::from_utf8_lossy(bytes)));
    }
    use crate::service::ResultTable;
    Ok(crate::service::CommandOutput {
        message,
        tables: vec![
            ResultTable {
                columns: ["DTAQ", "ID", "COUNT"].map(String::from).into(),
                rows: vec![vec![
                    Some(format!(
                        "{}/{}",
                        object.library.unwrap_or_else(|| "QTEMP".into()),
                        object.name
                    )),
                    Some(identity),
                    Some(rows.len().to_string()),
                ]],
            },
            ResultTable {
                columns: ["SEQUENCE", "LENGTH", "DATA_HEX"].map(String::from).into(),
                rows: rows
                    .into_iter()
                    .map(|(sequence, bytes)| {
                        vec![
                            Some(sequence.to_string()),
                            Some(bytes.len().to_string()),
                            Some(bytes.iter().map(|b| format!("{b:02x}")).collect()),
                        ]
                    })
                    .collect(),
            },
        ],
    })
}

pub fn execute(command: &str, raw: &str) -> Result<String> {
    let fields = command_fields(command, raw)?;
    let queue = matches!(command, "CRTDTAQ" | "SNDDTAQ" | "RCVDTAQ" | "DSPDTAQ");
    let path = object_path(&fields, if queue { "DTAQ" } else { "FILE" })?;
    match command {
        "CRTPF" => {
            let schema = schema(&fields)?;
            let (library, name) = creation_target(&path)?;
            db::create_pf(library, name, schema.record_len as usize).map_err(backend)?;
            db::write_pf_schema(&path, &schema).map_err(backend)?;
            if let Some(text) = fields.get("TEXT") {
                crate::storage::write_string_attr(&path, crate::object::L400_TEXT_ATTR, text)
                    .map_err(backend)?;
            }
            Ok("Physical file created".into())
        }
        "CRTLF" => {
            if fields.contains_key("KEY") {
                return Err(error(
                    "CPF9898",
                    "Explicit LF key selection requires the transactional backend",
                ));
            }
            let source = resolve_object_path(
                &resolve_l400_root(),
                required(&fields, "SRCFILE")?,
                fields.get("SRCLIB").map(String::as_str),
            )
            .map_err(invalid)?;
            existing(&source, "*FILE", Some("PF"), L400Authority::Use)?;
            let (library, name) = creation_target(&path)?;
            let pf = PhysicalFile::open(&source).map_err(backend)?;
            db::create_lf(library, name, &pf).map_err(backend)?;
            if let Some(text) = fields.get("TEXT") {
                crate::storage::write_string_attr(&path, crate::object::L400_TEXT_ATTR, text)
                    .map_err(backend)?;
            }
            Ok("Logical file created".into())
        }
        "DSPPFM" | "WRTPFM" | "CLRPFM" | "ADDPFM" => {
            let authority = if command == "DSPPFM" {
                L400Authority::Use
            } else {
                L400Authority::Change
            };
            existing(&path, "*FILE", Some("PF"), authority)?;
            if command == "CLRPFM" && fields.get("CONFIRM").map(String::as_str) != Some("*YES") {
                return Err(invalid("CLRPFM requires CONFIRM(*YES)"));
            }
            let member = member(&fields)?;
            if command == "ADDPFM" {
                required(&fields, "MBR")?;
                if db::list_pf_members(&path)
                    .map_err(backend)?
                    .contains(&member)
                {
                    return Err(invalid("Member already exists"));
                }
                db::add_pf_member(&path, &member).map_err(backend)?;
                return Ok("Member added".into());
            }
            if !db::list_pf_members(&path)
                .map_err(backend)?
                .contains(&member)
            {
                return Err(error("CPF9801", "Member not found"));
            }
            let pf = PhysicalFile::open_member(&path, &member).map_err(backend)?;
            match command {
                "DSPPFM" => {
                    let mut output = "KEY DATA\n".to_string();
                    for (key, data) in pf.read_all().map_err(backend)? {
                        output.push_str(&format!(
                            "{} {}\n",
                            String::from_utf8_lossy(&key),
                            String::from_utf8_lossy(&data)
                        ));
                    }
                    Ok(output)
                }
                "WRTPFM" => {
                    let key = required(&fields, "KEY")?;
                    let data = fields
                        .get("DATA")
                        .ok_or_else(|| invalid("DATA is required"))?;
                    pf.write_rcd(key.as_bytes(), data.as_bytes())
                        .map_err(backend)?;
                    Ok("Record written".into())
                }
                _ => {
                    pf.clear().map_err(backend)?;
                    Ok("Member cleared".into())
                }
            }
        }
        "CRTDTAQ" => {
            let (library, name) = creation_target(&path)?;
            crate::dtaq::crtdtaq(library, name).map_err(backend)?;
            Ok("Data queue created".into())
        }
        "SNDDTAQ" | "RCVDTAQ" | "DSPDTAQ" => {
            existing(
                &path,
                "*DTAQ",
                None,
                if command == "DSPDTAQ" {
                    L400Authority::Use
                } else {
                    L400Authority::Change
                },
            )?;
            let wait = if command == "RCVDTAQ" {
                let wait = fields
                    .get("WAIT")
                    .map(String::as_str)
                    .unwrap_or("0")
                    .parse::<i32>()
                    .map_err(|_| invalid("WAIT must be an integer"))?;
                if !(0..=30).contains(&wait) {
                    return Err(invalid(
                        "This backend supports WAIT from 0 through 30 seconds",
                    ));
                }
                if wait != 0 && crate::context::current().is_none() {
                    return Err(error(
                        "CPF9898",
                        "WAIT other than 0 requires the shared queue service",
                    ));
                }
                wait
            } else {
                0
            };
            if let Some(expected) = fields.get("OBJID") {
                if expected != &queue_identity(&path)? {
                    return Err(backend("Queue identity changed; review before an effect"));
                }
                if wait != 0 {
                    return Err(invalid("Reviewed OBJID receive supports WAIT(0) only"));
                }
            }
            let queue = DataQueue::open(&path).map_err(backend)?;
            match command {
                "SNDDTAQ" => {
                    queue
                        .snddtaq(required(&fields, "MSG")?.as_bytes())
                        .map_err(backend)?;
                    Ok("Message sent".into())
                }
                "RCVDTAQ" => Ok(
                    String::from_utf8_lossy(&queue.rcvdtaq(wait).map_err(backend)?).into_owned(),
                ),
                _ => {
                    let mut output = "SEQUENCE MESSAGE\n".to_string();
                    for (sequence, message) in queue.read_all().map_err(backend)? {
                        output.push_str(&format!(
                            "{sequence} {}\n",
                            String::from_utf8_lossy(&message)
                        ));
                    }
                    Ok(output)
                }
            }
        }
        _ => Err(invalid("Unknown data command")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (tempfile::TempDir, crate::context::ExecutionContext) {
        let root = tempfile::tempdir().unwrap();
        let context = crate::context::ExecutionContext {
            identity: L400Identity {
                profile: "OWNER".into(),
                uid: 1001,
                owner: "1001".into(),
                groups: vec![],
                group_ids: vec![],
            },
            root: root.path().into(),
            qtemp: root.path().join(".jobs/test/QTEMP"),
            current_library: "QGPL".into(),
            library_list: vec!["QGPL".into()],
        };
        crate::context::with_context(&context, || {
            crate::object::create_library(root.path(), "QGPL").unwrap();
            execute("CRTDTAQ", "DTAQ(QGPL/Q)").unwrap();
        });
        (root, context)
    }
    #[test]
    fn structured_display_preserves_binary_identity_and_non_consuming_empty_queue() {
        let (root, context) = fixture();
        crate::context::with_context(&context, || {
            let empty = display_queue("OBJ(QGPL/Q)").unwrap();
            assert_eq!(empty.tables[0].rows[0][2].as_deref(), Some("0"));
            assert!(empty.tables[1].rows.is_empty());
            let queue = DataQueue::open(&root.path().join("QGPL/Q")).unwrap();
            queue.snddtaq(b"\x00\x0a\xff").unwrap();
            let output = display_queue("DTAQ(QGPL/Q)").unwrap();
            assert_eq!(output.tables[1].rows[0][2].as_deref(), Some("000aff"));
            assert_eq!(output.tables[1].rows[0][1].as_deref(), Some("3"));
            assert_eq!(output.tables[0].rows[0][1], empty.tables[0].rows[0][1]);
            assert_eq!(queue.read_all().unwrap().len(), 1);
            assert!(display_queue("DTAQ(QGPL/Q) OBJ(QGPL/Q)").is_err());
            assert!(display_queue("DTAQ(QGPL/Q) MSG(fake)").is_err());
        });
    }
    #[test]
    fn reviewed_effects_reject_replacement_missing_id_and_wait_without_consuming() {
        let (root, context) = fixture();
        crate::context::with_context(&context, || {
            execute("SNDDTAQ", "DTAQ(QGPL/Q) MSG(kept)").unwrap();
            let id = queue_identity(&root.path().join("QGPL/Q")).unwrap();
            let pin = format!("DTAQ(QGPL/Q) OBJID({})", crate::cl::quote_value(&id));
            assert!(execute("RCVDTAQ", &format!("{pin} WAIT(1)")).is_err());
            xattr::set(
                root.path().join("QGPL/Q"),
                crate::object::L400_ID_ATTR,
                b"replacement",
            )
            .unwrap();
            assert!(execute("RCVDTAQ", &format!("{pin} WAIT(0)")).is_err());
            assert!(execute("SNDDTAQ", &format!("{pin} MSG(rejected)")).is_err());
            assert_eq!(
                execute("RCVDTAQ", "DTAQ(QGPL/Q) OBJID(replacement) WAIT(0)").unwrap(),
                "kept"
            );
            xattr::remove(root.path().join("QGPL/Q"), crate::object::L400_ID_ATTR).unwrap();
            assert!(display_queue("DTAQ(QGPL/Q)").is_err());
            assert!(execute("SNDDTAQ", "DTAQ(QGPL/Q) OBJID(replacement) MSG(rejected)").is_err());
        });
    }
    #[test]
    fn use_only_reads_and_revocation_blocks_read_and_reviewed_effects() {
        let (root, owner) = fixture();
        let path = root.path().join("QGPL/Q");
        crate::context::with_context(&owner, || {
            execute("SNDDTAQ", "DTAQ(QGPL/Q) MSG(kept)").unwrap()
        });
        crate::auth::set_object_authorities(
            &path,
            &[
                ("READER".into(), L400Authority::Use),
                ("*PUBLIC".into(), L400Authority::Exclude),
            ]
            .into(),
        )
        .unwrap();
        let mut reader = owner.clone();
        reader.identity.profile = "READER".into();
        reader.identity.uid = 2002;
        reader.identity.owner = "2002".into();
        crate::context::with_context(&reader, || {
            let output = display_queue("DTAQ(QGPL/Q)").unwrap();
            let id = output.tables[0].rows[0][1].as_ref().unwrap();
            assert!(execute("SNDDTAQ", &format!("DTAQ(QGPL/Q) OBJID({id}) MSG(no)")).is_err());
            assert!(execute("RCVDTAQ", &format!("DTAQ(QGPL/Q) OBJID({id}) WAIT(0)")).is_err());
        });
        crate::auth::set_object_authorities(
            &path,
            &[("*PUBLIC".into(), L400Authority::Exclude)].into(),
        )
        .unwrap();
        crate::context::with_context(&reader, || assert!(display_queue("DTAQ(QGPL/Q)").is_err()));
        crate::context::with_context(&owner, || {
            assert_eq!(execute("RCVDTAQ", "DTAQ(QGPL/Q)").unwrap(), "kept")
        });
    }
}
