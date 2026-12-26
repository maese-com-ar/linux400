//! Authorized logical integrity checks. Unsupported content is never certified.
use super::{CommandOutput, ResultTable};
use crate::{
    auth::{self, L400Authority, L400Identity},
    data::{Error, JobSession, Result},
    object,
};

pub(crate) fn ensure(condition: bool, message: &str) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(Error::Invalid(format!("Integrity: {message}")))
    }
}
#[derive(Default)]
pub(crate) struct Report {
    checks: Vec<(String, String)>,
}
impl Report {
    pub(crate) fn pass(&mut self, check: &str, detail: &str) {
        self.checks.push((check.into(), detail.into()));
    }
    pub(crate) fn output(self) -> CommandOutput {
        let table = ResultTable {
            columns: vec!["CHECK".into(), "RESULT".into(), "DETAIL".into()],
            rows: self
                .checks
                .into_iter()
                .map(|(name, detail)| vec![Some(name), Some("OK".into()), Some(detail)])
                .collect(),
        };
        CommandOutput {
            message: format!("Logical integrity verified\n{}", table.display()),
            tables: vec![table],
        }
    }
}
fn failure(error: impl std::fmt::Display) -> Error {
    Error::Invalid(error.to_string())
}

pub(crate) fn execute(mut job: Option<&mut dyn JobSession>, raw: &str) -> Result<CommandOutput> {
    let fields = crate::cl::parse_fields(raw).map_err(failure)?;
    ensure(
        fields
            .keys()
            .all(|k| ["OBJ", "LIB", "OBJTYPE", "OBJID", "REPAIR"].contains(&k.as_str())),
        "Unsupported parameter",
    )?;
    ensure(
        fields
            .get("REPAIR")
            .is_none_or(|v| v.eq_ignore_ascii_case("*NO")),
        "Repair is not available; REPAIR requires *NO",
    )?;
    let spec = fields
        .get("OBJ")
        .ok_or_else(|| failure("OBJ is required"))?
        .to_uppercase();
    let (selector, name) = spec.split_once('/').unwrap_or((
        fields.get("LIB").map(String::as_str).unwrap_or("*LIBL"),
        &spec,
    ));
    ensure(
        !spec.contains('/') || !fields.contains_key("LIB"),
        "Specify qualified OBJ or LIB, not both",
    )?;
    object::validate_object_name(name).map_err(failure)?;
    ensure(
        !matches!(selector.to_ascii_uppercase().as_str(), "*ALL" | "*ALLUSR"),
        "Select one exact object",
    )?;
    let kind = fields
        .get("OBJTYPE")
        .map(|s| s.to_uppercase())
        .unwrap_or_else(|| "*ALL".into());
    ensure(
        kind == "*ALL" || crate::zfs::validate_objtype(&kind),
        "Invalid object type",
    )?;
    let root = object::resolve_l400_root();
    for library in object::resolve_library_names(&root, selector).map_err(failure)? {
        super::catalog::library_authority(&library, L400Authority::Use)?;
        let mut path = object::resolve_library_path(&root, &library)
            .map_err(failure)?
            .join(name);
        if library == "QSYS" && matches!(kind.as_str(), "*ALL" | "*LIB") && root.join(name).is_dir()
        {
            path = root.join(name);
        }
        let fs_type = object::existing_type(&path).map_err(failure)?;
        let exists = fs_type.is_some();
        let pg = match job.as_ref() {
            Some(job) => job.contains_file(&library, name)?,
            None => false,
        };
        if exists && pg {
            ensure(
                fs_type.as_deref() == Some("*PGM"),
                "Conflicting storage catalogs",
            )?;
            ensure(
                kind != "*ALL",
                "More than one object has this name. Specify OBJTYPE",
            )?;
        }
        let database_match = pg && matches!(kind.as_str(), "*ALL" | "*FILE");
        if selector.eq_ignore_ascii_case("*LIBL")
            && kind != "*ALL"
            && !database_match
            && fs_type.as_ref() != Some(&kind)
        {
            continue;
        }
        if database_match {
            return job
                .as_deref_mut()
                .ok_or_else(|| failure("Data service unavailable"))?
                .check_integrity(&library, name, fields.get("OBJID").map(String::as_str));
        }
        if exists {
            // Reject symbolic links in every component before reading attributes.
            for component in path.ancestors().take_while(|p| *p != root) {
                ensure(
                    !component.symlink_metadata()?.file_type().is_symlink(),
                    "Symbolic link in object path",
                )?;
            }
            ensure(
                auth::check_authority_for_identity(
                    &path,
                    &L400Identity::from_env(),
                    L400Authority::Use,
                )
                .map_err(failure)?,
                "Authority insufficient for object",
            )?;
            let object = object::describe_object(&path).map_err(failure)?;
            ensure(
                kind == "*ALL" || kind == object.objtype,
                "Object type differs",
            )?;
            ensure(
                fields.get("OBJID").is_none_or(|id| {
                    super::filesystem::object_id(&path).is_ok_and(|actual| actual == *id)
                }),
                "Object identity changed; refresh the catalog",
            )?;
            let mut report = check_filesystem(&path, &object)?;
            if object.objtype == "*CMD"
                && object.attribute.as_deref() == Some(super::user_command::ATTRIBUTE)
            {
                super::user_command::verify_binding(&path)
                    .map_err(|_| failure("Application command binding unavailable"))?;
                report.pass("BINDING", "Same-library program identity");
            }
            return Ok(report.output());
        }
    }
    Err(failure("Object not found"))
}

pub(super) fn check_filesystem(
    path: &std::path::Path,
    object: &object::L400Object,
) -> Result<Report> {
    let mut report = Report::default();
    if object.objtype == "*FILE" && object.attribute.as_deref() == Some("SRC") {
        let project = super::source::catalog::snapshot(path)?;
        project.revalidate()?;
        report.pass(
            "METADATA",
            "SRC identity, type, owner, timestamps and version",
        );
        report.pass(
            "AUTHORITIES",
            "Manifest and runtime/kernel projections agree",
        );
        report.pass("CONTENT", &project.description);
        return Ok(report);
    }
    if object.objtype == "*MSGF" {
        let catalog = super::message_file::catalog::snapshot(path)?;
        report.pass(
            "METADATA",
            "Message file identity, type, owner, timestamps and version",
        );
        report.pass(
            "AUTHORITIES",
            "Manifest and runtime/kernel projections agree",
        );
        report.pass("CONTENT", &catalog.description);
        return Ok(report);
    }
    if object.objtype == "*DTAARA" {
        let area = super::data_area::catalog::snapshot(path)?;
        report.pass(
            "METADATA",
            "Data area identity, type, owner, timestamps and version",
        );
        report.pass(
            "AUTHORITIES",
            "Manifest and runtime/kernel projections agree",
        );
        report.pass("CONTENT", &area.description);
        return Ok(report);
    }
    ensure(
        matches!(
            object.objtype.as_str(),
            "*LIB" | "*PGM" | "*MODULE" | "*SRVPGM" | "*CMD" | "*AUTL" | "*MENU"
        ) || (object.objtype == "*FILE"
            && matches!(
                object.attribute.as_deref(),
                Some("PRTF" | "DSPF" | "BNDDIR" | "SRVPKG" | "SRVIMG" | "SRVRES3")
            )),
        "Content verification unavailable for this object type",
    )?;
    let read = |key: &str| -> Result<String> {
        String::from_utf8(
            xattr::get(path, key)?.ok_or_else(|| failure(format!("Integrity: Missing {key}")))?,
        )
        .map_err(failure)
    };
    let id = read(object::L400_ID_ATTR)?;
    ensure(
        (id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()))
            || id.strip_prefix("FS:").is_some_and(|v| {
                v.split_once(':').is_some_and(|(device, inode)| {
                    device.parse::<u64>().is_ok() && inode.parse::<u64>().is_ok()
                })
            }),
        "Invalid persistent identity",
    )?;
    ensure(
        !read(object::L400_OWNER_ATTR)?.is_empty()
            && read(object::L400_OWNER_UID_ATTR)?.parse::<u32>().is_ok(),
        "Invalid object owner",
    )?;
    ensure(
        object.attribute.as_ref().is_some_and(|s| !s.is_empty()),
        "Missing object attribute",
    )?;
    let created = read(object::L400_CREATED_ATTR)?
        .parse::<u64>()
        .map_err(failure)?;
    let changed = read(object::L400_CHANGED_ATTR)?
        .parse::<u64>()
        .map_err(failure)?;
    ensure(
        created > 0 && changed >= created,
        "Invalid object timestamps",
    )?;
    ensure(
        read(crate::storage::L400_DATA_FORMAT_VERSION_ATTR)?
            .parse::<u32>()
            .map_err(failure)?
            == crate::storage::L400_DATA_FORMAT_VERSION,
        "Unsupported object data version",
    )?;
    report.pass("METADATA", "Identity, type, owner, timestamps and version");
    let authorities = auth::get_object_authorities(path).map_err(failure)?;
    for (key, value) in auth::authority_attributes(path, &authorities).map_err(failure)? {
        ensure(
            xattr::get(path, &key)?.as_ref() == Some(&value),
            "Authority manifest, flat entries or UID projection differ",
        )?;
    }
    report.pass(
        "AUTHORITIES",
        "Manifest and runtime/kernel projections agree",
    );
    let metadata = path.symlink_metadata()?;
    let kind = object.objtype.as_str();
    let attribute = object.attribute.as_deref().unwrap_or("");
    if matches!(
        (kind, attribute),
        ("*FILE", "BNDDIR" | "SRVPKG" | "SRVIMG" | "SRVRES3")
            | ("*SRVPGM", "SRVPKG" | "SRVIMG" | "SRVRES3")
            | ("*PGM", "RSPGM3")
    ) {
        use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
        ensure(
            metadata.is_file()
                && metadata.nlink() == 1
                && metadata.mode() & 0o111 == 0
                && read(object::L400_SIZE_ATTR)?
                    .parse::<u64>()
                    .map_err(failure)?
                    == metadata.len(),
            "Invalid service object",
        )?;
        let file = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)?;
        let bytes =
            crate::persistence::read_bounded(file, crate::compiler::MAX_NATIVE_MODULE as u64)?;
        match attribute {
            "BNDDIR" => {
                super::binding_directory::Manifest::decode(&bytes)?;
            }
            "RSPGM3" => {
                super::own_services::Program::decode(&bytes).map_err(failure)?;
            }
            _ => {
                super::service_program::Construction::decode(attribute, &bytes)?;
            }
        }
        if xattr::get(path, crate::storage::L400_TOOLCHAIN_MANIFEST_ATTR)?.is_some() {
            crate::storage::verify_toolchain_manifest(path).map_err(failure)?;
        }
        report.pass(
            "CONTENT",
            "Checked service definition and format without loading code",
        );
    } else if object.objtype == "*FILE" {
        use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
        ensure(
            metadata.is_file()
                && metadata.nlink() == 1
                && read(object::L400_SIZE_ATTR)?
                    .parse::<u64>()
                    .map_err(failure)?
                    == metadata.len(),
            "Format size or file type differs",
        )?;
        let file = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)?;
        let bytes =
            crate::persistence::read_bounded(file, l400_format_file::MAX_MANIFEST_BYTES as u64)?;
        let model = crate::report_spool::CompiledFile::from_manifest(&bytes).map_err(failure)?;
        let name = format!(
            "{}/{}",
            object
                .library
                .as_deref()
                .ok_or_else(|| failure("Format library missing"))?,
            object.name
        );
        ensure(
            model.file().to_string() == name
                && Some(model.attribute()) == object.attribute.as_deref(),
            "Unexpected display or printer file definition",
        )?;
        report.pass("CONTENT", "Canonical format, file name and type");
    } else if object.objtype == "*CMD"
        && object.attribute.as_deref() == Some(super::user_command::ATTRIBUTE)
    {
        super::user_command::verify(path)?;
        report.pass("CONTENT", "Canonical application command");
    } else if object.objtype == "*MENU" {
        super::menu::verify(path)?;
        ensure(
            read(object::L400_SIZE_ATTR)?
                .parse::<u64>()
                .map_err(failure)?
                == metadata.len(),
            "Menu size differs from content",
        )?;
        report.pass(
            "CONTENT",
            "Menu version, structure, options and navigation commands",
        );
    } else if object.objtype == "*AUTL" {
        ensure(
            metadata.is_file()
                && read(object::L400_SIZE_ATTR)?
                    .parse::<u64>()
                    .map_err(failure)?
                    == metadata.len(),
            "Invalid list carrier",
        )?;
        super::catalog::autl::check_integrity(path)?;
        report.pass(
            "CONTENT",
            "List membership, identities, reverse links and effective grants agree",
        );
    } else if object.objtype == "*LIB" {
        ensure(metadata.is_dir(), "Library is not a directory")?;
        report.pass(
            "NAMESPACE",
            "Library directory; child objects require separate checks",
        );
    } else {
        ensure(
            metadata.is_file(),
            "Program or command is not a regular file",
        )?;
        ensure(
            read(object::L400_SIZE_ATTR)?
                .parse::<u64>()
                .map_err(failure)?
                == metadata.len(),
            "Catalog size differs from content",
        )?;
        ensure(
            xattr::get(path, crate::storage::L400_TOOLCHAIN_MANIFEST_ATTR)?.is_some(),
            "Content verification requires a toolchain manifest",
        )?;
        crate::storage::verify_toolchain_manifest(path).map_err(failure)?;
        report.pass("CONTENT", "Catalog size and toolchain manifest checksum");
    }
    Ok(report)
}
