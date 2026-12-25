//! Explicit authorized catalog module snapshots; no dynamic dependencies/adoption.
pub(super) mod cobol;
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
    pub cl: Option<ClDescriptor>,
    cobol: Option<cobol::Descriptor>,
}
#[derive(Debug, PartialEq, Eq)]
pub(super) struct ClDescriptor {
    entry: String,
    manifest_sha256: String,
}
fn cl_descriptor(manifest: &str, actual_size: usize) -> io::Result<ClDescriptor> {
    const KEYS: [&str; 14] = [
        "manifest_version",
        "toolchain",
        "toolchain_version",
        "size",
        "checksum",
        "source",
        "inputs_version",
        "input_count",
        "input_0_source",
        "input_0_file_id",
        "input_0_sha256",
        "module_origin",
        "module_abi",
        "module_entry",
    ];
    let mut fields = BTreeMap::new();
    if manifest.len() > 4096 {
        return Err(invalid("CL module descriptor exceeds 4096 bytes"));
    }
    for line in manifest.lines() {
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| invalid("Malformed CL module descriptor"))?;
        if !KEYS.contains(&key) || fields.insert(key, value).is_some() {
            return Err(invalid(
                "CL module descriptor has unknown or duplicate keys",
            ));
        }
    }
    if fields.len() != KEYS.len()
        || fields.get("manifest_version") != Some(&"1")
        || fields.get("toolchain") != Some(&"clc")
        || fields.get("inputs_version") != Some(&"1")
        || fields.get("input_count") != Some(&"1")
        || fields.get("module_origin") != Some(&"CRTCLMOD")
        || fields.get("module_abi") != Some(&compiler::CL_MODULE_ABI)
    {
        return Err(invalid(
            "CL module requires authenticated CRTCLMOD source/ABI descriptor",
        ));
    }
    let entry = compiler::cl_module_entry(fields["module_entry"]).map_err(invalid)?;
    let sha = |s: &str| {
        s.len() == 64
            && s.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    };
    let id = fields["input_0_file_id"];
    let reference = fields["input_0_source"];
    let valid_source = reference
        .split_once('(')
        .and_then(|(file, member)| Some((file.split_once('/')?, member.strip_suffix(')')?)))
        .is_some_and(|((library, file), member)| {
            [library, file, member]
                .into_iter()
                .all(|n| object::validate_object_name(n).is_ok())
        });
    // Managed CRTCLMOD publishes its main source and first captured input from
    // the same member. Do not accept a contradictory construction record.
    if fields["source"] != reference
        || !valid_source
        || id.is_empty()
        || id.len() > 128
        || !id.bytes().all(|b| b.is_ascii_graphic() && b != b'=')
        || !sha(fields["input_0_sha256"])
        || !sha(fields["checksum"])
        || fields["size"]
            .parse::<usize>()
            .ok()
            .filter(|n| *n == actual_size && *n <= compiler::MAX_NATIVE_MODULE)
            .is_none()
        || fields["toolchain_version"].is_empty()
        || fields["toolchain_version"].len() > 64
    {
        return Err(invalid("Invalid CL module source provenance"));
    }
    Ok(ClDescriptor {
        entry,
        manifest_sha256: crate::spool::digest(manifest.as_bytes()),
    })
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
pub(super) fn capture(reference: String, allow_cobol: bool) -> io::Result<Snapshot> {
    let root = object::resolve_l400_root();
    let (library, _) = reference.split_once('/').unwrap();
    super::super::catalog::library_authority(library, L400Authority::Use).map_err(invalid)?;
    let path =
        object::resolve_typed_object_path(&root, &reference, None, "*MODULE").map_err(invalid)?;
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
    if description.objtype != "*MODULE"
        || !(matches!(description.attribute.as_deref(), Some("C" | "CL"))
            || (allow_cobol && description.attribute.as_deref() == Some("CBL")))
    {
        return Err(invalid(
            "Catalog dependency requires *MODULE with attribute C or CL",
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
    let manifest =
        crate::storage::read_string_attr(&path, crate::storage::L400_TOOLCHAIN_MANIFEST_ATTR)
            .map_err(invalid)?
            .ok_or_else(|| invalid("Module manifest missing"))?;
    let (cl, cobol) = match description.attribute.as_deref() {
        Some("CL") => (Some(cl_descriptor(&manifest, before.len() as usize)?), None),
        Some("CBL") => (None, Some(cobol::parse(&manifest, before.len() as usize)?)),
        _ => {
            if manifest
                .lines()
                .filter_map(|line| line.split_once('='))
                .rfind(|(k, _)| k.trim() == "toolchain")
                .map(|(_, v)| v.trim())
                != Some("c400c")
            {
                return Err(invalid("C module requires c400c constructor"));
            }
            (None, None)
        }
    };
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
        cl,
        cobol,
    })
}
impl Snapshot {
    pub(super) fn cobol(&self) -> Option<&cobol::Descriptor> {
        self.cobol.as_ref()
    }
}
pub(super) fn read(fields: &BTreeMap<String, String>, command: &str) -> io::Result<Vec<Snapshot>> {
    let value = match fields.get("MODULE") {
        None => return Ok(Vec::new()),
        Some(_) if matches!(command, "CRTCMOD" | "CRTCLMOD" | "CRTCBLMOD") => return Ok(Vec::new()),
        Some(value) if matches!(command, "CRTPGM" | "CRTCBLPGM") => value,
        _ => {
            return Err(invalid(
                "MODULE binding applies only to CRTPGM or CRTCBLPGM with source",
            ));
        }
    };
    let mut total = 0usize;
    let mut identities = BTreeSet::new();
    let mut snapshots = Vec::new();
    for name in names(value)? {
        let module = capture(name, command == "CRTCBLPGM")?;
        if let Some(cobol) = &module.cobol {
            cobol.static_program_binding()?;
        }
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
        if let Some(cl) = &module.cl {
            result.push_str(&format!(
                "module_{i}_abi={}\nmodule_{i}_entry={}\nmodule_{i}_descriptor_sha256={}\n",
                compiler::CL_MODULE_ABI,
                cl.entry,
                cl.manifest_sha256
            ));
        }
        if let Some(cobol) = &module.cobol {
            result.push_str(&format!(
                "module_{i}_abi={}\nmodule_{i}_descriptor_sha256={}\n",
                compiler::COBOL_MODULE_ABI,
                cobol.manifest_sha256
            ));
        }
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
            "Module identity, bytes or descriptor changed before publication; rebuild explicitly",
        ));
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn cl_manifest() -> String {
        format!(
            "manifest_version=1\ntoolchain=clc\ntoolchain_version=0.2.0\nsize=64\nchecksum={}\nsource=L/S(M)\ninputs_version=1\ninput_count=1\ninput_0_source=L/S(M)\ninput_0_file_id=source-id\ninput_0_sha256={}\nmodule_origin=CRTCLMOD\nmodule_abi=l400-cl-text-v1\nmodule_entry=L400CL_TEST\n",
            "a".repeat(64),
            "b".repeat(64)
        )
    }
    #[test]
    fn cl_descriptor_rejects_ambiguity_and_unproven_constructor_fields() {
        let valid = cl_manifest();
        let parsed = cl_descriptor(&valid, 64).unwrap();
        assert!(cl_descriptor(&valid, 65).is_err());
        assert_eq!(parsed.entry, "L400CL_TEST");
        assert_eq!(
            parsed.manifest_sha256,
            crate::spool::digest(valid.as_bytes())
        );
        for (from, to) in [
            ("module_origin=CRTCLMOD\n", ""),
            ("module_abi=l400-cl-text-v1", "module_abi=future"),
            ("module_entry=L400CL_TEST", "module_entry=main"),
            ("input_0_source=L/S(M)", "input_0_source=../S(M)"),
            ("input_0_file_id=source-id", "input_0_file_id="),
            ("toolchain=clc", "toolchain=c400c"),
            ("input_count=1", "input_count=2"),
        ] {
            assert!(
                cl_descriptor(&valid.replace(from, to), 64).is_err(),
                "{from}"
            );
        }
        assert!(cl_descriptor(&(valid.clone() + "module_entry=L400CL_OTHER\n"), 64).is_err());
        assert!(cl_descriptor(&(valid.clone() + "unknown=value\n"), 64).is_err());
        let changed = cl_descriptor(&valid.replace("source-id", "different-source"), 64).unwrap();
        assert_ne!(
            parsed, changed,
            "same ELF/entry must not adopt changed provenance"
        );
        assert!(cl_descriptor(&"x".repeat(4097), 64).is_err());
    }
    #[test]
    fn managed_cl_module_main_source_must_equal_its_captured_input() {
        let valid = cl_manifest();
        assert!(cl_descriptor(&valid, 64).is_ok());
        for source in ["L/S(OTHER)", "OTHER/S(M)", "L/OTHER(M)", "", "../S(M)"] {
            let changed = valid.replacen("source=L/S(M)\n", &format!("source={source}\n"), 1);
            assert!(changed.contains("input_0_source=L/S(M)\n"));
            assert!(cl_descriptor(&changed, 64).is_err(), "source={source}");
        }
    }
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
                cl: None,
                cobol: None,
            },
            Snapshot {
                reference: "L/B".into(),
                object_id: "id-b".into(),
                bytes: b"different".to_vec(),
                cl: Some(ClDescriptor {
                    entry: "L400CL_TEST".into(),
                    manifest_sha256: "d".repeat(64),
                }),
                cobol: None,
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
        assert!(value.contains("module_1_abi=l400-cl-text-v1\nmodule_1_entry=L400CL_TEST\n"));
        assert!(!value.contains("module_0_abi="));
        assert!(!value.contains("private"));
        assert!(manifest(&snapshots, Some("X".repeat(3072))).is_err());
    }
}
