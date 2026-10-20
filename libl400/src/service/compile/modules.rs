//! Explicit authorized catalog module snapshots; no dynamic dependencies/adoption.
use super::{invalid, io};
use crate::{
    auth::{L400Authority, L400Identity},
    compiler, object,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    os::unix::fs::MetadataExt,
};

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Snapshot {
    pub reference: String,
    pub object_id: String,
    pub bytes: Vec<u8>,
}
fn names(value: &str) -> io::Result<Vec<String>> {
    let names: Vec<_> = value
        .split_whitespace()
        .map(str::to_ascii_uppercase)
        .collect();
    if names.is_empty() || names.len() > compiler::MAX_NATIVE_MODULES {
        return Err(invalid("MODULE requires 1..8 explicit LIB/MODULE names"));
    }
    let mut unique = BTreeSet::new();
    for name in &names {
        let parts: Vec<_> = name.split('/').collect();
        if parts.len() != 2
            || parts
                .iter()
                .any(|p| object::validate_object_name(p).is_err())
            || !unique.insert(name)
        {
            return Err(invalid(
                "MODULE requires distinct explicit LIB/MODULE names",
            ));
        }
    }
    Ok(names)
}
fn capture(reference: String) -> io::Result<Snapshot> {
    let root = object::resolve_l400_root();
    let (library, _) = reference.split_once('/').unwrap();
    super::super::catalog::library_authority(library, L400Authority::Use).map_err(invalid)?;
    let path = object::resolve_object_path(&root, &reference, None).map_err(invalid)?;
    if fs::symlink_metadata(
        path.parent()
            .ok_or_else(|| invalid("Missing module library"))?,
    )?
    .file_type()
    .is_symlink()
    {
        return Err(invalid("Module library cannot be a symbolic link"));
    }
    let before = fs::symlink_metadata(&path)?;
    if !before.is_file()
        || before.nlink() != 1
        || before.mode() & 0o6000 != 0
        || before.len() > compiler::MAX_NATIVE_MODULE as u64
    {
        return Err(invalid(
            "Catalog module requires bounded regular single-link nonsetid file",
        ));
    }
    let description = object::describe_object(&path).map_err(invalid)?;
    if description.objtype != "*MODULE" || description.attribute.as_deref() != Some("C") {
        return Err(invalid(
            "Catalog dependency requires *MODULE with attribute C",
        ));
    }
    if !crate::auth::check_authority_for_identity(
        &path,
        &L400Identity::from_env(),
        L400Authority::Use,
    )
    .map_err(invalid)?
    {
        return Err(invalid("Authority insufficient for module"));
    }
    let object_id = crate::storage::read_string_attr(&path, object::L400_ID_ATTR)
        .map_err(invalid)?
        .filter(|s| {
            !s.is_empty() && s.len() <= 128 && s.bytes().all(|b| b.is_ascii_graphic() && b != b'=')
        })
        .ok_or_else(|| invalid("Module catalog identity missing or invalid"))?;
    crate::storage::verify_toolchain_manifest(&path).map_err(invalid)?;
    let bytes = compiler::read_native_module(&path)?;
    let after = fs::symlink_metadata(&path)?;
    let stable = |m: &fs::Metadata| {
        (
            m.dev(),
            m.ino(),
            m.mode(),
            m.uid(),
            m.gid(),
            m.len(),
            m.nlink(),
            m.mtime(),
            m.mtime_nsec(),
            m.ctime(),
            m.ctime_nsec(),
        )
    };
    if stable(&before) != stable(&after) {
        return Err(invalid("Module changed while being captured"));
    }
    Ok(Snapshot {
        reference,
        object_id,
        bytes,
    })
}
pub(super) fn read(fields: &BTreeMap<String, String>, command: &str) -> io::Result<Vec<Snapshot>> {
    let value = match fields.get("MODULE") {
        None => return Ok(Vec::new()),
        Some(_) if command == "CRTCMOD" => return Ok(Vec::new()),
        Some(value) if command == "CRTPGM" => value,
        _ => {
            return Err(invalid(
                "MODULE binding applies only to C CRTPGM with source",
            ));
        }
    };
    let mut total = 0usize;
    let mut identities = BTreeSet::new();
    let mut snapshots = Vec::new();
    for name in names(value)? {
        let module = capture(name)?;
        total += module.bytes.len();
        if total > compiler::MAX_MODULE_INPUT_BYTES || !identities.insert(module.object_id.clone())
        {
            return Err(invalid(
                "Module inputs exceed 64MiB or duplicate a catalog identity",
            ));
        }
        snapshots.push(module);
    }
    Ok(snapshots)
}
pub(super) fn manifest(modules: &[Snapshot], source: Option<String>) -> io::Result<Option<String>> {
    if modules.is_empty() {
        return Ok(source);
    }
    let mut result = source.unwrap_or_default();
    result.push_str(&format!(
        "binding_version=1\nbinding_mode=static\nmodule_count={}\n",
        modules.len()
    ));
    for (i, module) in modules.iter().enumerate() {
        result.push_str(&format!(
            "module_{i}_object={}\nmodule_{i}_id={}\nmodule_{i}_sha256={}\nmodule_{i}_size={}\n",
            module.reference,
            module.object_id,
            crate::spool::digest(&module.bytes),
            module.bytes.len()
        ));
    }
    if result.len() > 3072 {
        return Err(invalid(
            "Declared source/module input manifest exceeds 3072 bytes",
        ));
    }
    Ok(Some(result))
}
pub(super) fn revalidate(
    fields: &BTreeMap<String, String>,
    command: &str,
    previous: &[Snapshot],
) -> io::Result<()> {
    if read(fields, command)? != previous {
        return Err(invalid(
            "Module identity or bytes changed before publication; rebuild explicitly",
        ));
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn binding_selectors_require_explicit_distinct_catalog_names() {
        assert_eq!(names("qgpl/a LIB/b").unwrap(), ["QGPL/A", "LIB/B"]);
        for value in [
            "",
            "A",
            "*LIBL/A",
            "L/*ALL",
            "L/A L/a",
            "L/A/X",
            "../A",
            "L/A L/B L/C L/D L/E L/F L/G L/H L/I",
        ] {
            assert!(names(value).is_err(), "{value}");
        }
    }
    #[test]
    fn binding_manifest_orders_logical_identity_and_exact_bytes_without_payload() {
        let snapshots = vec![
            Snapshot {
                reference: "L/A".into(),
                object_id: "id-a".into(),
                bytes: b"private\0bytes".to_vec(),
            },
            Snapshot {
                reference: "L/B".into(),
                object_id: "id-b".into(),
                bytes: b"different".to_vec(),
            },
        ];
        let value = manifest(&snapshots, Some("inputs_version=1\n".into()))
            .unwrap()
            .unwrap();
        assert!(value.starts_with(
            "inputs_version=1\nbinding_version=1\nbinding_mode=static\nmodule_count=2\n"
        ));
        assert!(value.contains(&format!(
            "module_0_object=L/A\nmodule_0_id=id-a\nmodule_0_sha256={}\nmodule_0_size=13\n",
            crate::spool::digest(b"private\0bytes")
        )));
        assert!(value.contains("module_1_object=L/B\nmodule_1_id=id-b\n"));
        assert!(!value.contains("private"));
        assert!(manifest(&snapshots, Some("X".repeat(3072))).is_err());
    }
}
