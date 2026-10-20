//! One validated, observed message-file generation for copy and logical integrity.
use super::*;
use std::{
    fs::{File, OpenOptions},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
};
use xattr::FileExt;

pub(in crate::service) struct Snapshot {
    pub(in crate::service) payload: Vec<u8>,
    pub(in crate::service) text: String,
    pub(in crate::service) description: String,
}

fn bytes(file: &File, key: &str) -> Result<Vec<u8>> {
    file.get_xattr(key)?
        .ok_or_else(|| invalid(format!("Message file metadata missing: {key}")))
}
fn text(file: &File, key: &str) -> Result<String> {
    String::from_utf8(bytes(file, key)?).map_err(invalid)
}
fn number(file: &File, key: &str) -> Result<u64> {
    text(file, key)?.parse().map_err(invalid)
}
type FileState = (u64, u64, u32, u32, u32, u64, i64, i64, i64, i64, u64);
fn stable(m: &fs::Metadata) -> FileState {
    (
        m.dev(),
        m.ino(),
        m.mode(),
        m.uid(),
        m.gid(),
        m.len(),
        m.mtime(),
        m.mtime_nsec(),
        m.ctime(),
        m.ctime_nsec(),
        m.nlink(),
    )
}

pub(in crate::service) fn snapshot(path: &Path) -> Result<Snapshot> {
    let root = object::resolve_l400_root();
    if !path.starts_with(&root) {
        return Err(invalid("Message file outside current catalog"));
    }
    for component in path.ancestors().take_while(|p| *p != root) {
        if fs::symlink_metadata(component)?.file_type().is_symlink() {
            return Err(invalid("Symbolic link in message file path"));
        }
    }
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let before = file.metadata()?;
    if !before.is_file() || before.nlink() != 1 || before.len() != 0 {
        return Err(invalid(
            "Message file requires an empty regular single-link carrier",
        ));
    }
    if !crate::auth::check_authority_for_identity(
        path,
        &L400Identity::from_env(),
        L400Authority::Use,
    )
    .map_err(invalid)?
    {
        return Err(invalid("Message file authority insufficient"));
    }
    if bytes(&file, "user.l400.objtype")? != b"*MSGF"
        || bytes(&file, object::L400_OBJATTR_ATTR)? != b"MSGF"
    {
        return Err(invalid("Message file catalog type or attribute differs"));
    }
    let id = text(&file, object::L400_ID_ATTR)?;
    let valid_id = id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
        || id.strip_prefix("FS:").is_some_and(|value| {
            value
                .split_once(':')
                .is_some_and(|(dev, ino)| dev.parse::<u64>().is_ok() && ino.parse::<u64>().is_ok())
        });
    if !valid_id
        || text(&file, object::L400_OWNER_ATTR)?.is_empty()
        || number(&file, object::L400_OWNER_UID_ATTR)? > u64::from(u32::MAX)
        || number(&file, object::L400_SIZE_ATTR)? != 0
        || number(&file, crate::storage::L400_DATA_FORMAT_VERSION_ATTR)?
            != u64::from(crate::storage::L400_DATA_FORMAT_VERSION)
    {
        return Err(invalid(
            "Invalid message file identity, owner, size or data version",
        ));
    }
    let created = number(&file, object::L400_CREATED_ATTR)?;
    if created == 0 || number(&file, object::L400_CHANGED_ATTR)? < created {
        return Err(invalid("Invalid message file timestamps"));
    }
    let description = text(&file, object::L400_TEXT_ATTR)?;
    if description.len() > 256 || description.contains('\0') {
        return Err(invalid("Invalid message file text"));
    }
    let grants = crate::auth::get_object_authorities(path).map_err(invalid)?;
    for (key, value) in crate::auth::authority_attributes(path, &grants).map_err(invalid)? {
        if file.get_xattr(&key)?.as_ref() != Some(&value) {
            return Err(invalid(
                "Message file authority manifest or UID projection differs",
            ));
        }
    }
    let payload = bytes(&file, VALUE_ATTR)?;
    // Decode the existing format, but retain its original encoding, version,
    // definition order and whitespace. Copy/check never migrate the source.
    let catalog = Catalog::decode(&payload)?;
    let summary = format!(
        "Validated message format{} with{} definitions; empty carrier and bounded payload",
        catalog.version,
        catalog.definitions.len()
    );
    if stable(&before) != stable(&file.metadata()?)
        || stable(&before) != stable(&fs::symlink_metadata(path)?)
    {
        return Err(invalid("Message file changed during catalog snapshot"));
    }
    Ok(Snapshot {
        payload,
        text: description,
        description: summary,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create() -> (tempfile::TempDir, crate::context::ExecutionContext) {
        let (root, context) = crate::service::data_area::tests::fixture();
        crate::context::with_context(&context, || {
            execute(None, "CRTMSGF", "MSGF(QGPL/ORIGINAL) TEXT('private text')").unwrap();
        });
        (root, context)
    }

    #[test]
    fn versions_copy_exactly_without_migration_and_integrity_never_discloses_text() {
        let (root, context) = create();
        crate::context::with_context(&context, || {
            let source = root.path().join("QGPL/ORIGINAL");
            for (i, raw) in [
                br#"{ "version": 1, "definitions": [{"id":"APP0001","kind":"*INFO","text":"SECRET"}] }"#.as_slice(),
                br#"{"version":2,"definitions":[{"id":"APP0001","kind":"*INQ","text":"SECRET {1}","parameters":1}]}"#,
                br#"{"version":3,"definitions":[{"id":"APP0001","kind":"*DIAG","text":"SECRET {1}","parameters":1,"severity":99}]}"#,
                br#"{"version":3,"definitions":[]}"#,
            ].iter().enumerate() {
                xattr::set(&source, VALUE_ATTR, raw).unwrap();
                let before = snapshot(&source).unwrap();
                let id = super::super::super::filesystem::object_id(&source).unwrap();
                let target = root.path().join(format!("QGPL/COPY{i}"));
                super::super::super::filesystem::copy_message_file(root.path(), &source, &target).unwrap();
                assert_eq!(snapshot(&target).unwrap().payload, *raw);
                assert_eq!(snapshot(&target).unwrap().text, before.text);
                assert_ne!(super::super::super::filesystem::object_id(&target).unwrap(), id);
                assert_eq!(target.metadata().unwrap().mode() & 0o7777, 0o600);
                assert_eq!(xattr::get(&target, crate::auth::L400_AUTH_ATTR).unwrap().unwrap(), b"*PUBLIC:*EXCLUDE");
                let check = super::super::super::integrity::execute(None,"OBJ(QGPL/ORIGINAL) OBJTYPE(*MSGF)").unwrap();
                assert_eq!(check.tables[0].rows.len(),3);
                assert!(!check.message.contains("SECRET"));
                assert!(!check.message.contains("private text"));
                assert_eq!(snapshot(&source).unwrap().payload,*raw);
                assert_eq!(super::super::super::filesystem::object_id(&source).unwrap(),id);
            }
            execute(
                None,
                "ADDMSGD",
                "MSGF(QGPL/COPY0) MSGID(APP0002) MSGTYPE(*INFO) MSG(added)",
            )
            .unwrap();
            assert_eq!(
                Catalog::decode(&snapshot(&root.path().join("QGPL/COPY0")).unwrap().payload)
                    .unwrap()
                    .version,
                3
            );
        });
    }

    #[test]
    fn corrupt_definitions_are_never_repaired_copied_or_certified() {
        let (root, context) = create();
        crate::context::with_context(&context, || {
            let source = root.path().join("QGPL/ORIGINAL");
            let target = root.path().join("QGPL/COPY");
            for raw in [
                b"".to_vec(), b"not json".to_vec(), b"x".repeat(2001),
                br#"{"version":4,"definitions":[]}"#.to_vec(),
                br#"{"version":1,"definitions":[{"id":"APP0001","kind":"*INFO","text":"x","parameters":0}]}"#.to_vec(),
                br#"{"version":2,"definitions":[{"id":"APP0001","kind":"*INFO","text":"x","severity":0}]}"#.to_vec(),
                br#"{"version":3,"definitions":[{"id":"APP0001","kind":"*INFO","text":"x","severity":100}]}"#.to_vec(),
                br#"{"version":3,"definitions":[{"id":"APP0001","kind":"*INFO","text":"unused","parameters":1}]}"#.to_vec(),
                br#"{"version":3,"definitions":[{"id":"APP0001","kind":"*INFO","text":"x"},{"id":"APP0001","kind":"*INFO","text":"y"}]}"#.to_vec(),
                br#"{"version":3,"version":3,"definitions":[]}"#.to_vec(),
            ] {
                xattr::set(&source,VALUE_ATTR,&raw).unwrap();
                assert!(snapshot(&source).is_err());
                assert!(super::super::super::filesystem::copy_message_file(root.path(),&source,&target).is_err());
                assert!(super::super::super::integrity::execute(None,"OBJ(QGPL/ORIGINAL) OBJTYPE(*MSGF)").is_err());
                assert!(!target.exists());
                assert_eq!(xattr::get(&source,VALUE_ATTR).unwrap().unwrap(),raw);
            }
        });
    }

    #[test]
    fn metadata_corruption_and_missing_payload_are_fail_closed() {
        for (key, value) in [
            (object::L400_OBJATTR_ATTR, b"SRC".as_slice()),
            (object::L400_ID_ATTR, b"bad/id"),
            (object::L400_OWNER_ATTR, b""),
            (object::L400_OWNER_UID_ATTR, b"4294967296"),
            (object::L400_SIZE_ATTR, b"1"),
            (object::L400_CREATED_ATTR, b"0"),
            (object::L400_CHANGED_ATTR, b"0"),
            (crate::storage::L400_DATA_FORMAT_VERSION_ATTR, b"99"),
            (crate::auth::L400_AUTH_ATTR, b"*PUBLIC:*ALL"),
            (crate::auth::L400_AUTH_MANIFEST_ATTR, b"invalid"),
        ] {
            let (root, context) = create();
            crate::context::with_context(&context, || {
                let source = root.path().join("QGPL/ORIGINAL");
                xattr::set(&source, key, value).unwrap();
                assert!(snapshot(&source).is_err(), "{key}");
                assert!(
                    super::super::super::filesystem::copy_message_file(
                        root.path(),
                        &source,
                        &root.path().join("QGPL/COPY")
                    )
                    .is_err()
                );
                assert_eq!(xattr::get(&source, key).unwrap().unwrap(), value);
                assert!(!root.path().join("QGPL/COPY").exists());
            });
        }
        let (root, context) = create();
        crate::context::with_context(&context, || {
            let source = root.path().join("QGPL/ORIGINAL");
            xattr::remove(&source, VALUE_ATTR).unwrap();
            assert!(snapshot(&source).is_err());
            assert!(xattr::get(&source, VALUE_ATTR).unwrap().is_none());
        });
    }

    #[test]
    fn exact_payload_and_definition_capacity_boundaries_keep_the_existing_format() {
        let (root, context) = create();
        crate::context::with_context(&context, || {
            let source = root.path().join("QGPL/ORIGINAL");
            let mut catalog = Catalog::empty();
            catalog.definitions = vec![
                Definition {
                    id: "APP0001".into(),
                    kind: "*INFO".into(),
                    text: "x".repeat(900),
                    parameters: 0,
                    severity: 0,
                },
                Definition {
                    id: "APP0002".into(),
                    kind: "*INFO".into(),
                    text: "y".repeat(900),
                    parameters: 0,
                    severity: 0,
                },
            ];
            let padding = BYTE_LIMIT - catalog.encode().unwrap().len();
            catalog.definitions[1].text.push_str(&"y".repeat(padding));
            let raw = catalog.encode().unwrap();
            assert_eq!(raw.len(), BYTE_LIMIT);
            xattr::set(&source, VALUE_ATTR, &raw).unwrap();
            assert_eq!(snapshot(&source).unwrap().payload, raw);
            super::super::super::filesystem::copy_message_file(
                root.path(),
                &source,
                &root.path().join("QGPL/MAXBYTES"),
            )
            .unwrap();
            catalog.definitions = (0..DEFINITION_LIMIT)
                .map(|i| Definition {
                    id: format!("APP{i:04}"),
                    kind: "*INFO".into(),
                    text: "x".into(),
                    parameters: 0,
                    severity: 0,
                })
                .collect();
            let raw = catalog.encode().unwrap();
            xattr::set(&source, VALUE_ATTR, &raw).unwrap();
            assert_eq!(snapshot(&source).unwrap().payload, raw);
            super::super::super::filesystem::copy_message_file(
                root.path(),
                &source,
                &root.path().join("QGPL/MAXCOUNT"),
            )
            .unwrap();
            catalog.definitions.push(Definition {
                id: "APP9999".into(),
                kind: "*INFO".into(),
                text: "x".into(),
                parameters: 0,
                severity: 0,
            });
            let raw = serde_json::to_vec(&catalog).unwrap();
            xattr::set(&source, VALUE_ATTR, &raw).unwrap();
            assert!(snapshot(&source).is_err());
        });
    }
}
