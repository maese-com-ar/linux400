//! Bounded immutable message definitions with explicit UTF-8 variables.
pub(in crate::service) mod catalog;
use super::{CommandOutput, ResultTable};
use crate::{
    auth::{L400Authority, L400Identity},
    data::{CatalogLookup, Error, Result, require_name_available},
    object,
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, fs, os::unix::fs::MetadataExt, path::Path};
pub(super) const VALUE_ATTR: &str = "user.l400.message_file";
const BYTE_LIMIT: usize = 2000;
const DEFINITION_LIMIT: usize = 16;
fn invalid(message: impl std::fmt::Display) -> Error {
    Error::Invalid(message.to_string())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Definition {
    id: String,
    kind: String,
    text: String,
    #[serde(default, skip_serializing_if = "is_zero")]
    parameters: usize,
    #[serde(default, skip_serializing_if = "severity_zero")]
    severity: u8,
}
fn severity_zero(value: &u8) -> bool {
    *value == 0
}
fn is_zero(value: &usize) -> bool {
    *value == 0
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Catalog {
    version: u32,
    definitions: Vec<Definition>,
}
impl Catalog {
    fn empty() -> Self {
        Self {
            version: 3,
            definitions: vec![],
        }
    }
    fn validate(&self) -> Result<()> {
        if !matches!(self.version, 1..=3) || self.definitions.len() > DEFINITION_LIMIT {
            return Err(invalid("Invalid message catalog version or capacity"));
        }
        let mut ids = BTreeSet::new();
        for definition in &self.definitions {
            validate_id(&definition.id)?;
            if definition.severity > 99 || (self.version < 3 && definition.severity != 0) {
                return Err(invalid("Definition severity requires0..99 and format3"));
            }
            if self.version == 1 && definition.parameters != 0 {
                return Err(invalid(
                    "Message catalog version does not support variables",
                ));
            }
            crate::message_parameters::validate_template(&definition.text, definition.parameters)
                .map_err(invalid)?;
            if !ids.insert(&definition.id)
                || !matches!(definition.kind.as_str(), "*INQ" | "*INFO" | "*DIAG")
                || definition.text.is_empty()
                || definition.text.len() > 1024
                || definition
                    .text
                    .chars()
                    .any(|c| c.is_control() && c != '\n' && c != '\t')
            {
                return Err(invalid("Invalid or duplicate message definition"));
            }
        }
        Ok(())
    }
    fn encode(&self) -> Result<Vec<u8>> {
        self.validate()?;
        let bytes = serde_json::to_vec(self).map_err(invalid)?;
        if bytes.len() > BYTE_LIMIT {
            return Err(invalid("Message catalog exceeds 2000 encoded bytes"));
        }
        Ok(bytes)
    }
    fn decode(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > BYTE_LIMIT {
            return Err(invalid("Message catalog exceeds 2000 encoded bytes"));
        }
        let header: serde_json::Value = serde_json::from_slice(bytes).map_err(invalid)?;
        if header["version"] == 1
            && header["definitions"]
                .as_array()
                .is_some_and(|d| d.iter().any(|d| d.get("parameters").is_some()))
        {
            return Err(invalid("Legacy message catalog cannot declare variables"));
        }
        if header["version"].as_u64().is_some_and(|v| v < 3)
            && header["definitions"]
                .as_array()
                .is_some_and(|ds| ds.iter().any(|d| d.get("severity").is_some()))
        {
            return Err(invalid("Legacy message catalog cannot declare severity"));
        }
        let catalog: Self = serde_json::from_slice(bytes).map_err(invalid)?;
        catalog.validate()?;
        Ok(catalog)
    }
    fn add(&mut self, definition: Definition) -> Result<()> {
        let mut proposed = Self {
            version: 3,
            definitions: self.definitions.clone(),
        };
        proposed.definitions.push(definition);
        proposed.encode()?;
        *self = proposed;
        Ok(())
    }
}
fn validate_id(id: &str) -> Result<()> {
    let bytes = id.as_bytes();
    if bytes.len() != 7
        || !bytes[..3].iter().all(u8::is_ascii_uppercase)
        || !bytes[3..].iter().all(u8::is_ascii_digit)
    {
        return Err(invalid(
            "MSGID requires three uppercase ASCII letters and four digits",
        ));
    }
    Ok(())
}
fn library(path: &Path, authority: L400Authority) -> Result<()> {
    let parent = path.parent().ok_or_else(|| invalid("Missing library"))?;
    if fs::symlink_metadata(parent)?.file_type().is_symlink() {
        return Err(invalid("Symbolic library is not allowed"));
    }
    super::catalog::library_authority(
        parent
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| invalid("Missing library name"))?,
        authority,
    )
}
pub(super) fn handles(command: &str) -> bool {
    matches!(command, "CRTMSGF" | "ADDMSGD" | "DSPMSGD")
}
pub(super) fn execute(
    job: Option<&dyn CatalogLookup>,
    command: &str,
    raw: &str,
) -> Result<CommandOutput> {
    let fields = crate::cl::parse_fields(raw).map_err(invalid)?;
    let allowed: &[&str] = match command {
        "CRTMSGF" => &["MSGF", "TEXT"],
        "ADDMSGD" => &["MSGF", "MSGID", "MSGTYPE", "MSG", "PARMS", "SEV"],
        "DSPMSGD" => &["MSGF", "MSGID"],
        _ => return Err(invalid("Unsupported message file command")),
    };
    if fields.keys().any(|key| !allowed.contains(&key.as_str())) {
        return Err(invalid("Unsupported message file parameter"));
    }
    let spec = fields
        .get("MSGF")
        .filter(|s| !s.is_empty())
        .ok_or_else(|| invalid("MSGF is required"))?;
    let root = object::resolve_l400_root();
    let creating = command == "CRTMSGF";
    let path = if creating {
        object::resolve_object_path(&root, spec, Some("*CURLIB"))
    } else {
        object::resolve_typed_object_path(&root, spec, None, "*MSGF")
    }
    .map_err(invalid)?;
    if creating {
        library(&path, L400Authority::Change)?;
        let text = fields.get("TEXT").map(String::as_str).unwrap_or("");
        if text.len() > 256 || text.contains('\0') {
            return Err(invalid("Invalid message file text"));
        }
        if let Some(job) = job {
            let lib = path
                .parent()
                .and_then(Path::file_name)
                .and_then(|s| s.to_str())
                .ok_or_else(|| invalid("Missing library"))?;
            let name = path
                .file_name()
                .and_then(|s| s.to_str())
                .ok_or_else(|| invalid("Missing name"))?;
            require_name_available(Some(job), lib, name)?;
        }
        super::filesystem::create_message_file(&root, &path, text, &Catalog::empty().encode()?)?;
        return Ok("Message file created".to_string().into());
    }
    library(&path, L400Authority::Use)?;
    let metadata = fs::symlink_metadata(&path)?;
    if !metadata.is_file()
        || metadata.file_type().is_symlink()
        || metadata.nlink() != 1
        || object::describe_object(&path).map_err(invalid)?.objtype != "*MSGF"
    {
        return Err(invalid("A private, unaliased message file is required"));
    }
    let authority = if command == "ADDMSGD" {
        L400Authority::Change
    } else {
        L400Authority::Use
    };
    if !crate::auth::check_authority_for_identity(&path, &L400Identity::from_env(), authority)
        .map_err(invalid)?
    {
        return Err(invalid("Message file authority insufficient"));
    }
    let mut catalog = Catalog::decode(
        &xattr::get(&path, VALUE_ATTR)?.ok_or_else(|| invalid("Missing message catalog"))?,
    )?;
    if command == "ADDMSGD" {
        let required = |key| {
            fields
                .get(key)
                .filter(|s| !s.is_empty())
                .cloned()
                .ok_or_else(|| invalid(format!("{key} is required")))
        };
        catalog.add(Definition {
            id: required("MSGID")?,
            kind: required("MSGTYPE")?,
            text: required("MSG")?,
            severity: fields
                .get("SEV")
                .map(|v| {
                    v.parse::<u8>()
                        .map_err(|_| invalid("SEV requires an integer0..99"))
                })
                .transpose()?
                .unwrap_or(0),
            parameters: fields
                .get("PARMS")
                .map(|n| {
                    n.parse::<usize>()
                        .map_err(|_| invalid("PARMS must be a number from zero to eight"))
                })
                .transpose()?
                .unwrap_or(0),
        })?;
        super::filesystem::attributes(
            &root,
            &path,
            command,
            [(VALUE_ATTR.into(), Some(catalog.encode()?))].into(),
        )?;
        return Ok("Message definition added".to_string().into());
    }
    if let Some(id) = fields.get("MSGID") {
        validate_id(id)?;
        if !catalog.definitions.iter().any(|d| &d.id == id) {
            return Err(invalid("Message definition not found"));
        }
    }
    let table = ResultTable {
        columns: ["MSGID", "MSGTYPE", "TEXT", "PARMS", "SEV"]
            .into_iter()
            .map(String::from)
            .collect(),
        rows: catalog
            .definitions
            .into_iter()
            .filter(|d| fields.get("MSGID").is_none_or(|id| id == &d.id))
            .map(|d| {
                vec![
                    Some(d.id),
                    Some(d.kind),
                    Some(d.text),
                    Some(d.parameters.to_string()),
                    Some(d.severity.to_string()),
                ]
            })
            .collect(),
    };
    Ok(CommandOutput {
        message: table.display(),
        tables: vec![table],
    })
}

/// Caller holds the catalog read lock and installs the current authenticated context.
pub(super) fn resolve(
    spec: &str,
    message_id: &str,
    arguments: &[String],
) -> Result<(String, crate::messaging::Kind, String, u8)> {
    validate_id(message_id)?;
    let root = object::resolve_l400_root();
    let path = object::resolve_typed_object_path(&root, spec, None, "*MSGF").map_err(invalid)?;
    library(&path, L400Authority::Use)?;
    let metadata = fs::symlink_metadata(&path)?;
    if !metadata.is_file()
        || metadata.file_type().is_symlink()
        || metadata.nlink() != 1
        || object::describe_object(&path).map_err(invalid)?.objtype != "*MSGF"
        || !crate::auth::check_authority_for_identity(
            &path,
            &L400Identity::from_env(),
            L400Authority::Use,
        )
        .map_err(invalid)?
    {
        return Err(invalid("Message file authority or identity insufficient"));
    }
    let id = String::from_utf8(
        xattr::get(&path, object::L400_ID_ATTR)?
            .ok_or_else(|| invalid("Missing message file ID"))?,
    )
    .map_err(invalid)?;
    if id.len() != 32
        || !id
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    {
        return Err(invalid("Invalid durable message file ID"));
    }
    let payload =
        xattr::get(&path, VALUE_ATTR)?.ok_or_else(|| invalid("Missing message catalog"))?;
    let (kind, text, severity) = inspect_archive(&payload, message_id, arguments)?;
    Ok((id, kind, text, severity))
}

/// The same strict immutable definition/expansion contract for offline verification.
pub(super) fn inspect_archive(
    payload: &[u8],
    message_id: &str,
    arguments: &[String],
) -> Result<(crate::messaging::Kind, String, u8)> {
    validate_id(message_id)?;
    let catalog = Catalog::decode(payload)?;
    let definition = catalog
        .definitions
        .into_iter()
        .find(|d| d.id == message_id)
        .ok_or_else(|| invalid("Message definition not found"))?;
    let kind = match definition.kind.as_str() {
        "*INQ" => crate::messaging::Kind::Inquiry,
        "*INFO" => crate::messaging::Kind::Informational,
        "*DIAG" => crate::messaging::Kind::Diagnostic,
        _ => return Err(invalid("Invalid message definition type")),
    };
    let text =
        crate::message_parameters::expand(&definition.text, definition.parameters, arguments)
            .map_err(invalid)?;
    Ok((kind, text, definition.severity))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn definition(id: &str, text: &str) -> Definition {
        Definition {
            id: id.into(),
            kind: "*INFO".into(),
            text: text.into(),
            parameters: 0,
            severity: 0,
        }
    }
    #[test]
    fn native_legacy2_keeps_zero_and_explicit_severity_upgrades_only_on_addition() {
        let bytes = include_bytes!("../../tests/fixtures/message-severity-msgf2.json");
        let mut catalog = Catalog::decode(bytes).unwrap();
        assert_eq!(catalog.version, 2);
        assert_eq!(catalog.definitions[0].severity, 0);
        assert_eq!(catalog.encode().unwrap(), bytes);
        let before = catalog.encode().unwrap();
        let mut bad = definition("APP0002", "text");
        bad.severity = 100;
        assert!(catalog.add(bad).is_err());
        assert_eq!(catalog.encode().unwrap(), before);
        let mut next = definition("APP0002", "text");
        next.severity = 99;
        catalog.add(next).unwrap();
        assert_eq!(catalog.version, 3);
        assert_eq!(
            Catalog::decode(&catalog.encode().unwrap())
                .unwrap()
                .definitions[1]
                .severity,
            99
        );
        let mut boundary = Catalog::empty();
        boundary.definitions = vec![
            definition("APP0001", &"x".repeat(900)),
            definition("APP0002", &"y".repeat(900)),
        ];
        let padding = BYTE_LIMIT - boundary.encode().unwrap().len();
        boundary.definitions[1].text.push_str(&"y".repeat(padding));
        assert_eq!(boundary.encode().unwrap().len(), BYTE_LIMIT);
        boundary.definitions[0].severity = 99;
        assert!(boundary.encode().is_err());
        for version in [1, 2] {
            for severity in [0, 99] {
                let raw = format!(
                    r#"{{"version":{version},"definitions":[{{"id":"APP0001","kind":"*INFO","text":"text","severity":{severity}}}]}}"#
                );
                assert!(Catalog::decode(raw.as_bytes()).is_err());
            }
        }
    }
    #[test]
    fn definition_severity_is_resolved_with_authority_and_invalid_addition_never_changes_catalog() {
        let (root, context) = fixture();
        crate::context::with_context(&context, || {
            execute(None, "CRTMSGF", "MSGF(QGPL/SEVERITY)").unwrap();
            execute(None,"ADDMSGD","MSGF(QGPL/SEVERITY) MSGID(APP0001) MSGTYPE(*DIAG) MSG('Text {1}') PARMS(1) SEV(40)").unwrap();
            let resolved = resolve("QGPL/SEVERITY", "APP0001", &["value".into()]).unwrap();
            assert_eq!(
                (resolved.1, resolved.2, resolved.3),
                (crate::messaging::Kind::Diagnostic, "Text value".into(), 40)
            );
            let path = root.path().join("QGPL/SEVERITY");
            let before = xattr::get(&path, VALUE_ATTR).unwrap();
            for severity in ["100", "-1", "1.5", "bad"] {
                let raw = format!(
                    "MSGF(QGPL/SEVERITY) MSGID(APP0002) MSGTYPE(*INFO) MSG(text) SEV({severity})"
                );
                assert!(execute(None, "ADDMSGD", &raw).is_err());
                assert_eq!(xattr::get(&path, VALUE_ATTR).unwrap(), before);
            }
            let output = execute(None, "DSPMSGD", "MSGF(QGPL/SEVERITY)").unwrap();
            assert_eq!(output.tables[0].columns.last().unwrap(), "SEV");
            assert_eq!(
                output.tables[0].rows[0].last().unwrap().as_deref(),
                Some("40")
            );
        });
    }
    #[test]
    fn legacy_literals_are_not_templates_and_upgrade_only_on_addition() {
        let old = br#"{"version":1,"definitions":[{"id":"APP0001","kind":"*INFO","text":"literal {1} {{"}]}"#;
        let mut catalog = Catalog::decode(old).unwrap();
        assert_eq!(catalog.version, 1);
        assert_eq!(
            crate::message_parameters::expand(&catalog.definitions[0].text, 0, &[]).unwrap(),
            "literal {1} {{"
        );
        let mut dynamic = definition("APP0002", "Pedido {1}");
        dynamic.parameters = 1;
        catalog.add(dynamic).unwrap();
        assert_eq!(catalog.version, 3);
        assert_eq!(
            Catalog::decode(&catalog.encode().unwrap()).unwrap(),
            catalog
        );
        assert!(Catalog::decode(br#"{"version":1,"definitions":[{"id":"APP0001","kind":"*INFO","text":"{1}","parameters":0}]}"#).is_err());
    }
    #[test]
    fn invalid_variable_definition_preserves_catalog_and_bounds() {
        let mut catalog = Catalog::empty();
        catalog.add(definition("APP0001", "unchanged")).unwrap();
        let before = catalog.encode().unwrap();
        for (text, parameters) in [("{2}", 1), ("{1}", 2), ("{1}", 9)] {
            let mut d = definition("APP0002", text);
            d.parameters = parameters;
            assert!(catalog.add(d).is_err());
            assert_eq!(catalog.encode().unwrap(), before);
        }
    }
    #[test]
    fn strict_codec_bounds_and_immutable_definitions() {
        let mut catalog = Catalog::empty();
        catalog
            .add(definition("APP0001", "Información\ncontinued"))
            .unwrap();
        assert_eq!(
            Catalog::decode(&catalog.encode().unwrap()).unwrap(),
            catalog
        );
        let original = catalog.encode().unwrap();
        for d in [
            definition("APP0001", "replacement"),
            definition("app0002", "bad"),
            definition("APP0002", ""),
            definition("APP0002", "\0"),
            definition("APP0002", &"x".repeat(1025)),
            Definition {
                kind: "*ESCAPE".into(),
                ..definition("APP0002", "bad")
            },
        ] {
            assert!(catalog.add(d).is_err());
            assert_eq!(catalog.encode().unwrap(), original);
        }
        for bytes in [
            b"{\"version\":4,\"definitions\":[]}".as_slice(),
            b"{\"version\":1,\"version\":1,\"definitions\":[]}",
            b"{\"version\":1,\"definitions\":[],\"unknown\":0}",
            b"{}",
        ] {
            assert!(Catalog::decode(bytes).is_err());
        }
        let mut duplicate = Catalog::empty();
        duplicate.definitions = vec![definition("APP0001", "one"), definition("APP0001", "two")];
        assert!(Catalog::decode(&serde_json::to_vec(&duplicate).unwrap()).is_err());
        assert!(Catalog::decode(&vec![b' '; BYTE_LIMIT + 1]).is_err());
    }
    #[test]
    fn count_and_encoded_capacity_reject_without_truncation() {
        let mut catalog = Catalog::empty();
        for n in 0..16 {
            catalog
                .add(definition(&format!("APP{n:04}"), "ok"))
                .unwrap();
        }
        let original = catalog.encode().unwrap();
        assert!(catalog.add(definition("APP0016", "ok")).is_err());
        assert_eq!(catalog.encode().unwrap(), original);
        let mut catalog = Catalog::empty();
        catalog
            .add(definition("APP0001", &"x".repeat(1024)))
            .unwrap();
        let original = catalog.encode().unwrap();
        assert!(
            catalog
                .add(definition("APP0002", &"x".repeat(1024)))
                .is_err()
        );
        assert_eq!(catalog.encode().unwrap(), original);
    }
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
            super::super::filesystem::recover(root.path()).unwrap();
            fs::create_dir(root.path().join("QGPL")).unwrap();
            object::catalog_object(&root.path().join("QGPL"), "*LIB", None, None).unwrap();
        });
        (root, context)
    }
    #[test]
    fn persistent_private_creation_collision_and_recovery() {
        let (root, context) = fixture();
        crate::context::with_context(&context, || {
            execute(
                None,
                "CRTMSGF",
                "MSGF(QGPL/MESSAGES) TEXT('Application catalog')",
            )
            .unwrap();
            let path = root.path().join("QGPL/MESSAGES");
            let desc = object::describe_object(&path).unwrap();
            assert_eq!(desc.objtype, "*MSGF");
            let identity = xattr::get(&path, "user.l400.id").unwrap();
            assert!(identity.is_some());
            assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
            execute(
                None,
                "ADDMSGD",
                "MSGF(QGPL/MESSAGES) MSGID(APP0001) MSGTYPE(*INQ) MSG('Continue?')",
            )
            .unwrap();
            let bytes = xattr::get(&path, VALUE_ATTR).unwrap();
            assert!(execute(None, "CRTMSGF", "MSGF(QGPL/MESSAGES)").is_err());
            assert!(
                execute(
                    None,
                    "ADDMSGD",
                    "MSGF(QGPL/MESSAGES) MSGID(APP0001) MSGTYPE(*INFO) MSG(replaced)"
                )
                .is_err()
            );
            super::super::filesystem::recover(root.path()).unwrap();
            assert_eq!(xattr::get(&path, VALUE_ATTR).unwrap(), bytes);
            assert_eq!(xattr::get(&path, "user.l400.id").unwrap(), identity);
            let output = execute(None, "DSPMSGD", "MSGF(QGPL/MESSAGES) MSGID(APP0001)").unwrap();
            assert_eq!(
                output.tables[0].rows[0],
                vec![
                    Some("APP0001".into()),
                    Some("*INQ".into()),
                    Some("Continue?".into()),
                    Some("0".into()),
                    Some("0".into())
                ]
            );
            assert!(execute(None, "DSPMSGD", "MSGF(QGPL/MESSAGES) MSGID(APP0002)").is_err());
        });
    }
    #[test]
    fn current_authority_and_revocation_without_change_grant() {
        let (root, owner) = fixture();
        let path = root.path().join("QGPL/MESSAGES");
        crate::context::with_context(&owner, || {
            execute(None, "CRTMSGF", "MSGF(QGPL/MESSAGES)").unwrap();
        });
        let mut reader = owner.clone();
        reader.identity.uid = 2002;
        reader.identity.owner = "2002".into();
        reader.identity.profile = "READER".into();
        crate::context::with_context(&reader, || {
            assert!(execute(None, "DSPMSGD", "MSGF(QGPL/MESSAGES)").is_err());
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
        crate::context::with_context(&reader, || {
            execute(None, "DSPMSGD", "MSGF(QGPL/MESSAGES)").unwrap();
            assert!(
                execute(
                    None,
                    "ADDMSGD",
                    "MSGF(QGPL/MESSAGES) MSGID(APP0001) MSGTYPE(*INFO) MSG(denied)"
                )
                .is_err()
            );
        });
        crate::auth::set_object_authorities(
            &path,
            &[("*PUBLIC".into(), L400Authority::Exclude)].into(),
        )
        .unwrap();
        crate::context::with_context(&reader, || {
            assert!(execute(None, "DSPMSGD", "MSGF(QGPL/MESSAGES)").is_err());
        });
    }
    #[test]
    fn aliases_wrong_type_and_corrupt_payload_fail_closed() {
        let (root, context) = fixture();
        crate::context::with_context(&context, || {
            for raw in ["MSGF(QGPL/../BAD)", "MSGF(QGPL/BAD) USER(ROOT)"] {
                assert!(execute(None, "CRTMSGF", raw).is_err());
            }
            execute(None, "CRTMSGF", "MSGF(QGPL/MESSAGES)").unwrap();
            let path = root.path().join("QGPL/MESSAGES");
            let alias = root.path().join("QGPL/ALIAS");
            fs::hard_link(&path, &alias).unwrap();
            assert!(execute(None, "DSPMSGD", "MSGF(QGPL/MESSAGES)").is_err());
            fs::remove_file(&alias).unwrap();
            std::os::unix::fs::symlink(&path, &alias).unwrap();
            assert!(execute(None, "DSPMSGD", "MSGF(QGPL/ALIAS)").is_err());
            xattr::set(&path, VALUE_ATTR, b"{}").unwrap();
            assert!(execute(None, "DSPMSGD", "MSGF(QGPL/MESSAGES)").is_err());
            object::catalog_object(&path, "*DTAARA", None, None).unwrap();
            assert!(execute(None, "DSPMSGD", "MSGF(QGPL/MESSAGES)").is_err());
        });
    }
}
