//! One validated, observed data-area generation for copy and logical integrity.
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
        .ok_or_else(|| invalid(format!("Data area metadata missing: {key}")))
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
        return Err(invalid("Data area outside current catalog"));
    }
    for component in path.ancestors().take_while(|p| *p != root) {
        if fs::symlink_metadata(component)?.file_type().is_symlink() {
            return Err(invalid("Symbolic link in data area path"));
        }
    }
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let before = file.metadata()?;
    if !before.is_file() || before.nlink() != 1 || before.len() != 0 {
        return Err(invalid(
            "Data area requires an empty regular single-link carrier",
        ));
    }
    if !crate::auth::check_authority_for_identity(
        path,
        &L400Identity::from_env(),
        L400Authority::Use,
    )
    .map_err(invalid)?
    {
        return Err(invalid("Data area authority insufficient"));
    }
    if bytes(&file, "user.l400.objtype")? != b"*DTAARA"
        || bytes(&file, object::L400_OBJATTR_ATTR)? != b"DTAARA"
    {
        return Err(invalid("Data area catalog type or attribute differs"));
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
            "Invalid data area identity, owner, size or data version",
        ));
    }
    let created = number(&file, object::L400_CREATED_ATTR)?;
    if created == 0 || number(&file, object::L400_CHANGED_ATTR)? < created {
        return Err(invalid("Invalid data area timestamps"));
    }
    let description = text(&file, object::L400_TEXT_ATTR)?;
    if description.len() > 256 || description.contains('\0') {
        return Err(invalid("Invalid data area text"));
    }
    let grants = crate::auth::get_object_authorities(path).map_err(invalid)?;
    for (key, value) in crate::auth::authority_attributes(path, &grants).map_err(invalid)? {
        if file.get_xattr(&key)?.as_ref() != Some(&value) {
            return Err(invalid(
                "Data area authority manifest or UID projection differs",
            ));
        }
    }
    let payload = bytes(&file, VALUE_ATTR)?;
    if payload.len() > LIMIT + 6 {
        return Err(invalid("Data area payload exceeds format limit"));
    }
    let area = Area::decode(&payload)?;
    if area.encode() != payload {
        return Err(invalid("Data area payload is not canonical; no repair"));
    }
    let summary = match area.1 {
        Kind::Decimal(spec) => format!(
            "Canonical *DEC precision{} scale{}; empty carrier and bounded payload",
            spec.precision, spec.scale
        ),
        _ => format!(
            "Canonical {} length{}; empty carrier and bounded payload",
            area.type_name(),
            area.0.len()
        ),
    };
    if stable(&before) != stable(&file.metadata()?)
        || stable(&before) != stable(&fs::symlink_metadata(path)?)
    {
        return Err(invalid("Data area changed during catalog snapshot"));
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

    #[test]
    fn existing_formats_copy_exactly_and_integrity_is_read_only() {
        let (root, context) = super::super::tests::fixture();
        crate::context::with_context(&context, || {
            for (i, definition) in [
                "TYPE(*CHAR) LEN(8) VALUE(ABC)",
                "TYPE(*LGL) LEN(1) VALUE(1)",
                "TYPE(*DEC) LEN(18 2) VALUE(-9007199254740992.03)",
            ]
            .iter()
            .enumerate()
            {
                let source = root.path().join(format!("QGPL/A{i}"));
                let target = root.path().join(format!("QGPL/B{i}"));
                execute(
                    None,
                    "CRTDTAARA",
                    &format!("DTAARA(QGPL/A{i}) {definition}"),
                )
                .unwrap();
                let original = snapshot(&source).unwrap();
                let id = bytes(&File::open(&source).unwrap(), object::L400_ID_ATTR).unwrap();
                super::super::super::filesystem::copy_data_area(root.path(), &source, &target)
                    .unwrap();
                assert_eq!(snapshot(&target).unwrap().payload, original.payload);
                assert_ne!(
                    bytes(&File::open(&target).unwrap(), object::L400_ID_ATTR).unwrap(),
                    id
                );
                let check = super::super::super::integrity::execute(
                    None,
                    &format!("OBJ(QGPL/B{i}) OBJTYPE(*DTAARA)"),
                )
                .unwrap();
                assert_eq!(check.tables[0].rows.len(), 3);
                assert_eq!(snapshot(&source).unwrap().payload, original.payload);
            }
        });
    }

    #[test]
    fn malformed_payload_and_catalog_projection_never_repair_or_publish() {
        let (root, context) = super::super::tests::fixture();
        crate::context::with_context(&context, || {
            execute(
                None,
                "CRTDTAARA",
                "DTAARA(QGPL/A) TYPE(*CHAR) LEN(4) VALUE(TEST)",
            )
            .unwrap();
            let source = root.path().join("QGPL/A");
            let destination = root.path().join("QGPL/COPY");
            for (key, corrupt) in [
                (VALUE_ATTR, b"L4A1\0\x04BAD".as_slice()),
                (crate::auth::L400_AUTH_MANIFEST_ATTR, b"corrupt"),
                (object::L400_SIZE_ATTR, b"1"),
                (object::L400_OBJATTR_ATTR, b"SRC"),
            ] {
                let before = xattr::get(&source, key).unwrap().unwrap();
                xattr::set(&source, key, corrupt).unwrap();
                assert!(snapshot(&source).is_err());
                assert!(
                    super::super::super::filesystem::copy_data_area(
                        root.path(),
                        &source,
                        &destination
                    )
                    .is_err()
                );
                assert!(!destination.exists());
                assert_eq!(xattr::get(&source, key).unwrap().unwrap(), corrupt);
                xattr::set(&source, key, &before).unwrap();
            }
        });
    }
}
