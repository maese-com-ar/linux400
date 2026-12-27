use crate::zfs::{
    ZfsError, create_dataset, get_objtype, set_objtype, validate_objtype, zfs_command_available,
    zfs_dataset_for_path,
};
use std::env;
use std::fs;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use thiserror::Error;

pub const DEFAULT_L400_ROOT: &str = "/l400";
pub const L400_OBJATTR_ATTR: &str = "user.l400.objattr";
pub const L400_TEXT_ATTR: &str = "user.l400.text";
pub const L400_ID_ATTR: &str = "user.l400.id";
pub const L400_OWNER_ATTR: &str = "user.l400.owner";
pub const L400_OWNER_UID_ATTR: &str = "user.l400.owner_uid";
pub const L400_CREATED_ATTR: &str = "user.l400.created";
pub const L400_CHANGED_ATTR: &str = "user.l400.changed";
pub const L400_SIZE_ATTR: &str = "user.l400.size";
pub const L400_LAST_INTEGRITY_CHECK_ATTR: &str = "user.l400.last_integrity_check";

#[derive(Error, Debug)]
pub enum ObjectError {
    #[error("ZFS Metadata Error: {0}")]
    Zfs(#[from] ZfsError),
    #[error("File System Error: {0}")]
    Fs(#[from] std::io::Error),
    #[error("Target already exists")]
    AlreadyExists,
    #[error("Invalid object name: {0}")]
    InvalidName(String),
    #[error("Invalid Type: {0}")]
    InvalidType(String),
    #[error("Invalid library path: {0}")]
    InvalidLibrary(String),
    #[error("Not Found: {0}")]
    NotFound(String),
    #[error("Authorization metadata error: {0}")]
    Auth(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct L400Object {
    pub path: PathBuf,
    pub library: Option<String>,
    pub name: String,
    pub objtype: String,
    pub attribute: Option<String>,
    pub text: Option<String>,
    pub owner: Option<String>,
    pub public_auth: Option<String>,
    pub created: Option<String>,
    pub changed: Option<String>,
    pub size: Option<String>,
    pub data_format_version: Option<String>,
    pub last_integrity_check: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceMemberInfo {
    pub file_name: String,
    pub name: String,
    pub type_: String,
    pub text: String,
}

/// One WRKOBJ query, with identical interpretation in the terminal and service.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectFilter {
    pub library: String,
    pub name: String,
    pub kind: String,
}

impl ObjectFilter {
    pub fn parse(
        fields: &std::collections::BTreeMap<String, String>,
    ) -> Result<Self, &'static str> {
        if fields
            .keys()
            .any(|key| !matches!(key.as_str(), "OBJ" | "LIB" | "FILTER" | "OBJTYPE"))
        {
            return Err("Unsupported catalog parameter");
        }
        let get = |key: &str, default: &str| {
            fields
                .get(key)
                .map(String::as_str)
                .unwrap_or(default)
                .to_ascii_uppercase()
        };
        let obj = get("OBJ", "*ALL");
        let filter = get("FILTER", "*ALL");
        let spec = match (obj.as_str(), filter.as_str()) {
            (name, "*ALL") | ("*ALL", name) => name,
            _ => return Err("Specify OBJ or FILTER"),
        };
        let (library, name) = match spec.split_once('/') {
            Some(_) if fields.contains_key("LIB") => return Err("Specify a qualified OBJ or LIB"),
            Some((lib, name)) => (lib.to_string(), name),
            None => (get("LIB", "*LIBL"), spec),
        };
        if library.is_empty() || name.is_empty() {
            return Err("Library and object filters cannot be empty");
        }
        Ok(Self {
            library,
            name: name.to_string(),
            kind: get("OBJTYPE", "*ALL"),
        })
    }
}

/// Validate one catalog component before joining it to a trusted library path.
/// Source-member extensions are accepted; directory traversal is never accepted.
pub fn validate_object_name(name: &str) -> Result<(), ObjectError> {
    if name.is_empty()
        || name.len() > 255
        || name.starts_with('.')
        || !name.bytes().all(|ch| {
            ch.is_ascii_alphanumeric() || matches!(ch, b'_' | b'-' | b'.' | b'@' | b'#' | b'$')
        })
    {
        return Err(ObjectError::InvalidName(name.to_string()));
    }
    Ok(())
}

pub fn resolve_l400_root() -> PathBuf {
    if let Some(context) = crate::context::current() {
        return context.root;
    }
    env::var_os("L400_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_L400_ROOT))
}

fn read_l400_attr(path: &Path, attr: &str) -> Result<Option<String>, ObjectError> {
    let value = xattr::get(path, attr)?;
    value
        .map(|raw| {
            String::from_utf8(raw).map_err(|_| {
                ObjectError::Fs(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!("Invalid UTF-8 in {}", attr),
                ))
            })
        })
        .transpose()
}

fn write_l400_attr(path: &Path, attr: &str, value: Option<&str>) -> Result<(), ObjectError> {
    match value {
        Some(value) => xattr::set(path, attr, value.as_bytes())?,
        None => {
            let _ = xattr::remove(path, attr);
        }
    }
    Ok(())
}

fn current_owner_name() -> Option<String> {
    Some(crate::identity::current_profile())
}

fn current_owner_uid() -> String {
    crate::identity::current_uid().to_string()
}

fn object_default_attribute(objtype: &str) -> Option<&'static str> {
    match objtype {
        "*LIB" => Some("LIB"),
        "*PGM" => Some("ELF"),
        "*MODULE" => Some("C"),
        "*FILE" => Some("FILE"),
        "*DTAQ" => Some("DTAQ"),
        "*DTAARA" => Some("DTAARA"),
        "*MENU" => Some("MENU"),
        "*USRPRF" => Some("USRPRF"),
        "*CMD" => Some("CMD"),
        "*SRVPGM" => Some("SRVPGM"),
        "*OUTQ" => Some("OUTQ"),
        "*JOBQ" => Some("JOBQ"),
        "*SPLF" => Some("SPLF"),
        "*AUTL" => Some("AUTL"),
        "*SAVF" => Some("SAVF"),
        "*MSGQ" => Some("MSGQ"),
        "*MSGF" => Some("MSGF"),
        "*SBSD" => Some("SBSD"),
        _ => None,
    }
}

fn library_name_from_path(path: &Path) -> Option<String> {
    path.parent()
        .and_then(|parent| parent.file_name())
        .map(|name| name.to_string_lossy().to_string())
}

fn create_path_for_type(path: &Path, objtype: &str) -> Result<(), ObjectError> {
    match objtype {
        "*LIB" => fs::create_dir(path)?,
        _ => {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(path)?;
        }
    }
    Ok(())
}

fn now_epoch_string() -> String {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_secs().to_string())
        .unwrap_or_else(|_| "0".to_string())
}

fn object_size_string(path: &Path) -> String {
    fn dir_size(path: &Path) -> u64 {
        let Ok(entries) = fs::read_dir(path) else {
            return 0;
        };
        entries
            .filter_map(Result::ok)
            .map(|entry| {
                let path = entry.path();
                if path.is_dir() {
                    dir_size(&path)
                } else {
                    entry.metadata().map(|metadata| metadata.len()).unwrap_or(0)
                }
            })
            .sum()
    }

    if path.is_dir() {
        dir_size(path).to_string()
    } else {
        fs::metadata(path)
            .map(|metadata| metadata.len().to_string())
            .unwrap_or_else(|_| "0".to_string())
    }
}

fn create_library_with_zfs_dataset(
    root_path: &Path,
    name: &str,
) -> Result<Option<PathBuf>, ObjectError> {
    if env::var("L400_ZFS_CREATE_DATASETS")
        .ok()
        .map(|value| matches!(value.trim(), "0" | "false" | "FALSE" | "off" | "OFF"))
        .unwrap_or(false)
    {
        return Ok(None);
    }

    if !zfs_command_available() {
        return Ok(None);
    }

    let dataset_prefix = match env::var("L400_ZFS_DATASET_PREFIX") {
        Ok(value) if !value.trim().is_empty() => value,
        _ => match zfs_dataset_for_path(root_path) {
            Some(dataset) => dataset,
            None => return Ok(None),
        },
    };

    let target = root_path.join(name);
    let dataset_name = format!("{dataset_prefix}/{name}");
    if create_dataset(&dataset_name).is_err() {
        return Ok(None);
    }
    if target.exists() {
        return Ok(Some(target));
    }

    Err(ObjectError::NotFound(format!(
        "ZFS dataset created but mountpoint missing: {}",
        target.display()
    )))
}

fn validate_library_path(lib_path: &Path) -> Result<(), ObjectError> {
    if !lib_path.exists() {
        return Err(ObjectError::NotFound(lib_path.display().to_string()));
    }
    if fs::symlink_metadata(lib_path)?.file_type().is_symlink() || !lib_path.is_dir() {
        return Err(ObjectError::InvalidLibrary(lib_path.display().to_string()));
    }
    let objtype = get_objtype(lib_path)?;
    if objtype != "*LIB" {
        return Err(ObjectError::InvalidLibrary(lib_path.display().to_string()));
    }
    Ok(())
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), ObjectError> {
    fs::create_dir(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            copy_dir_recursive(&src_path, &dst_path)?;
        } else {
            fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}

fn member_info_from_path(path: &Path) -> Option<SourceMemberInfo> {
    if !path.is_file() {
        return None;
    }

    let file_name = path.file_name()?.to_string_lossy().to_uppercase();
    let stem = path
        .file_stem()
        .map(|value| value.to_string_lossy().to_uppercase())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| file_name.clone());
    let type_ = path
        .extension()
        .map(|value| value.to_string_lossy().to_uppercase())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "SRC".to_string());

    Some(SourceMemberInfo {
        file_name,
        name: stem,
        type_,
        text: String::new(),
    })
}

pub fn catalog_object(
    path: &Path,
    objtype: &str,
    attribute: Option<&str>,
    text: Option<&str>,
) -> Result<(), ObjectError> {
    if !path.exists() {
        return Err(ObjectError::NotFound(path.display().to_string()));
    }
    if !validate_objtype(objtype) {
        return Err(ObjectError::InvalidType(objtype.to_string()));
    }

    set_objtype(path, objtype)?;
    if xattr::get(path, L400_ID_ATTR)?.is_none() {
        use std::io::Read;
        let mut bytes = [0u8; 16];
        fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
        let id = bytes
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        xattr::set(path, L400_ID_ATTR, id.as_bytes())?;
    }
    write_l400_attr(
        path,
        L400_OBJATTR_ATTR,
        attribute.or_else(|| object_default_attribute(objtype)),
    )?;
    write_l400_attr(path, L400_TEXT_ATTR, text)?;
    if read_l400_attr(path, L400_OWNER_ATTR)?.is_none() {
        write_l400_attr(path, L400_OWNER_ATTR, current_owner_name().as_deref())?;
    }
    if read_l400_attr(path, L400_OWNER_UID_ATTR)?.is_none() {
        write_l400_attr(path, L400_OWNER_UID_ATTR, Some(&current_owner_uid()))?;
    }
    let now = now_epoch_string();
    if read_l400_attr(path, L400_CREATED_ATTR)?.is_none() {
        write_l400_attr(path, L400_CREATED_ATTR, Some(&now))?;
    }
    write_l400_attr(path, L400_CHANGED_ATTR, Some(&now))?;
    write_l400_attr(path, L400_SIZE_ATTR, Some(&object_size_string(path)))?;
    if read_l400_attr(path, crate::storage::L400_DATA_FORMAT_VERSION_ATTR)?.is_none() {
        write_l400_attr(
            path,
            crate::storage::L400_DATA_FORMAT_VERSION_ATTR,
            Some(&crate::storage::L400_DATA_FORMAT_VERSION.to_string()),
        )?;
    }
    let auths = crate::auth::get_object_authorities(path)
        .map_err(|error| ObjectError::Auth(error.to_string()))?;
    if !auths.contains_key("*PUBLIC") {
        crate::auth::grant_object_authority(path, "*PUBLIC", crate::auth::L400Authority::Use)
            .map_err(|error| ObjectError::Auth(error.to_string()))?;
    }
    Ok(())
}

pub fn create_library(root_path: &Path, name: &str) -> Result<PathBuf, ObjectError> {
    validate_object_name(name)?;
    fs::create_dir_all(root_path)?;
    let target = root_path.join(name);
    if target.exists() {
        return Err(ObjectError::AlreadyExists);
    }

    if let Some(dataset_path) = create_library_with_zfs_dataset(root_path, name)? {
        catalog_object(
            &dataset_path,
            "*LIB",
            Some("LIB"),
            Some("Linux/400 library"),
        )?;
        return Ok(dataset_path);
    }

    create_path_for_type(&target, "*LIB")?;
    catalog_object(&target, "*LIB", Some("LIB"), Some("Linux/400 library"))?;
    Ok(target)
}

pub fn ensure_library(root_path: &Path, name: &str) -> Result<PathBuf, ObjectError> {
    validate_object_name(name)?;
    let target = root_path.join(name);
    if target.exists() {
        validate_library_path(&target)?;
        return Ok(target);
    }
    create_library(root_path, name)
}

pub fn create_object(lib_path: &Path, name: &str, objtype: &str) -> Result<PathBuf, ObjectError> {
    create_object_with_metadata(
        lib_path,
        name,
        objtype,
        object_default_attribute(objtype),
        None,
    )
}

pub fn create_object_with_metadata(
    lib_path: &Path,
    name: &str,
    objtype: &str,
    attribute: Option<&str>,
    text: Option<&str>,
) -> Result<PathBuf, ObjectError> {
    validate_object_name(name)?;
    validate_library_path(lib_path)?;
    if !validate_objtype(objtype) {
        return Err(ObjectError::InvalidType(objtype.to_string()));
    }

    let target = lib_path.join(name);
    if target.exists() {
        return Err(ObjectError::AlreadyExists);
    }

    create_path_for_type(&target, objtype)?;
    if let Err(error) = catalog_object(&target, objtype, attribute, text) {
        let _ = fs::remove_file(&target);
        return Err(error);
    }
    Ok(target)
}

pub fn lookup_object(lib_path: &Path, name: &str) -> Result<L400Object, ObjectError> {
    validate_object_name(name)?;
    validate_library_path(lib_path)?;
    let target = lib_path.join(name);
    if !target.exists() {
        return Err(ObjectError::NotFound(target.display().to_string()));
    }
    describe_object(&target)
}

pub fn describe_object(path: &Path) -> Result<L400Object, ObjectError> {
    let objtype = get_objtype(path)?;
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    let mut public_auth = None;
    if let Ok(Some(raw)) = read_l400_attr(path, crate::auth::L400_AUTH_ATTR) {
        for part in raw.split(',') {
            if let Some(("*PUBLIC", perm)) = part.split_once(':') {
                public_auth = Some(perm.to_string());
            } else if let Some(("PUBLIC", perm)) = part.split_once(':') {
                public_auth = Some(perm.to_string());
            }
        }
    }

    Ok(L400Object {
        path: path.to_path_buf(),
        library: library_name_from_path(path),
        name,
        objtype,
        attribute: read_l400_attr(path, L400_OBJATTR_ATTR)?,
        text: read_l400_attr(path, L400_TEXT_ATTR)?,
        owner: read_l400_attr(path, L400_OWNER_ATTR)?,
        public_auth,
        created: read_l400_attr(path, L400_CREATED_ATTR)?,
        changed: read_l400_attr(path, L400_CHANGED_ATTR)?,
        size: read_l400_attr(path, L400_SIZE_ATTR)?,
        data_format_version: read_l400_attr(path, crate::storage::L400_DATA_FORMAT_VERSION_ATTR)?,
        last_integrity_check: read_l400_attr(path, L400_LAST_INTEGRITY_CHECK_ATTR)?,
    })
}

pub fn library_list_from_env() -> Vec<String> {
    if let Some(context) = crate::context::current() {
        let mut libraries = vec![context.current_library];
        for library in context.library_list {
            if !libraries.contains(&library) {
                libraries.push(library);
            }
        }
        return libraries;
    }
    let mut libraries = Vec::new();
    let env_has_library_state =
        env::var_os("L400_CURLIB").is_some() || env::var_os("L400_LIBLIST").is_some();

    if env_has_library_state {
        if let Ok(current) = env::var("L400_CURLIB") {
            let current = current.trim().to_uppercase();
            if !current.is_empty() && current != "*NONE" {
                libraries.push(current);
            }
        }
        if let Ok(raw) = env::var("L400_LIBLIST") {
            for library in raw.split([':', ',', ' ']) {
                let library = library.trim().to_uppercase();
                if !library.is_empty() && !libraries.iter().any(|entry| entry == &library) {
                    libraries.push(library);
                }
            }
        }
    } else if let Ok(session) =
        crate::runtime::read_session_state(&crate::runtime::current_session_id())
    {
        let current = session.current_library.trim().to_uppercase();
        if !current.is_empty() && current != "*NONE" {
            libraries.push(current);
        }
        for library in session.library_list {
            let library = library.trim().to_uppercase();
            if !library.is_empty() && !libraries.iter().any(|entry| entry == &library) {
                libraries.push(library);
            }
        }
    }
    for library in ["QTEMP", "QGPL", "QUSRSYS", "QSYS"] {
        if !libraries.iter().any(|entry| entry == library) {
            libraries.push(library.to_string());
        }
    }
    libraries
}

/// Map a logical library to its physical location in the active job.
pub fn resolve_library_path(root: &Path, library: &str) -> Result<PathBuf, ObjectError> {
    validate_object_name(library)?;
    if library.eq_ignore_ascii_case("QTEMP")
        && let Some(context) = crate::context::current()
    {
        return Ok(context.qtemp);
    }
    Ok(root.join(library.to_uppercase()))
}

pub fn resolve_library_names(root: &Path, library: &str) -> Result<Vec<String>, ObjectError> {
    let library = library.trim().to_uppercase();
    match library.as_str() {
        "" | "*LIBL" => Ok(library_list_from_env()),
        "*CURLIB" => Ok(vec![
            crate::context::current()
                .map(|context| context.current_library)
                .or_else(|| env::var("L400_CURLIB").ok())
                .map(|value| value.trim().to_uppercase())
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| "QGPL".to_string()),
        ]),
        "*ALL" => list_libraries(root),
        "*ALLUSR" => Ok(list_libraries(root)?
            .into_iter()
            .filter(|library| !library.starts_with('Q') || library == "QGPL")
            .collect()),
        other => {
            validate_object_name(other)?;
            Ok(vec![other.to_string()])
        }
    }
}

/// Look up an existing object by (library, name, type), never by authority.
/// The caller must still authorize and validate the selected object. In
/// particular a denied or damaged first match cannot fall through to a
/// different library. Creation uses a separate destination resolver.
pub(crate) fn resolve_typed_object_path(
    root: &Path,
    spec: &str,
    library: Option<&str>,
    kind: &str,
) -> Result<PathBuf, ObjectError> {
    if !validate_objtype(kind) {
        return Err(ObjectError::InvalidType(kind.into()));
    }
    let (selector, name) = spec
        .split_once('/')
        .unwrap_or((library.unwrap_or("*LIBL"), spec));
    let selector = selector.trim().to_ascii_uppercase();
    if !matches!(selector.as_str(), "*LIBL" | "*CURLIB") {
        validate_object_name(&selector)?;
    }
    let name = name.trim().to_ascii_uppercase();
    validate_object_name(&name)?;
    for lib in resolve_library_names(root, &selector)? {
        let directory = resolve_library_path(root, &lib)?;
        if existing_type(&directory.join(&name))?.as_deref() == Some(kind) {
            return Ok(directory.join(name));
        }
    }
    Err(ObjectError::NotFound(format!("{selector}/{name} {kind}")))
}

/// Absence is the only safe negative result for an untyped candidate.
/// Broken links, missing attributes and unknown types are catalog errors.
pub(crate) fn existing_type(path: &Path) -> Result<Option<String>, ObjectError> {
    let parent = path
        .parent()
        .ok_or_else(|| ObjectError::InvalidLibrary(path.display().to_string()))?;
    for candidate in [parent, path] {
        let meta = match fs::symlink_metadata(candidate) {
            Ok(meta) => meta,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        if meta.file_type().is_symlink() || (candidate == parent && !meta.is_dir()) {
            return Err(ObjectError::InvalidName(candidate.display().to_string()));
        }
    }
    let kind = get_objtype(path)?;
    if !validate_objtype(&kind) {
        return Err(ObjectError::InvalidType(kind));
    }
    Ok(Some(kind))
}

/// A database file has no filesystem carrier. Only a distinct, cataloged
/// program may occupy its path. Never treat broken links as a vacant name.
pub(crate) fn database_file_target_available(path: &Path) -> Result<bool, ObjectError> {
    use std::os::unix::fs::MetadataExt;
    match existing_type(path)?.as_deref() {
        None => Ok(true),
        Some("*PGM") => {
            let meta = fs::symlink_metadata(path)?;
            Ok(meta.is_file()
                && meta.nlink() == 1
                && xattr::get(path, L400_ID_ATTR)?
                    .is_some_and(|id| id.len() == 32 && id.iter().all(u8::is_ascii_hexdigit)))
        }
        Some(_) => Ok(false),
    }
}

pub fn resolve_object_path(
    root: &Path,
    object_spec: &str,
    library: Option<&str>,
) -> Result<PathBuf, ObjectError> {
    let object_spec = object_spec.trim();
    if object_spec.is_empty() {
        return Err(ObjectError::NotFound("empty object spec".to_string()));
    }
    if let Some((lib, object)) = object_spec.split_once('/') {
        validate_object_name(lib.trim())?;
        validate_object_name(object.trim())?;
        return Ok(resolve_library_path(root, &lib.trim().to_uppercase())?
            .join(object.trim().to_uppercase()));
    }

    let object = object_spec.to_uppercase();
    validate_object_name(&object)?;
    for library in resolve_library_names(root, library.unwrap_or("*LIBL"))? {
        validate_object_name(&library)?;
        let candidate = resolve_library_path(root, &library)?.join(&object);
        if candidate.exists() {
            return Ok(candidate);
        }
    }

    let fallback = library
        .filter(|name| !name.starts_with('*'))
        .map(str::to_string)
        .or_else(|| crate::context::current().map(|context| context.current_library))
        .or_else(|| env::var("L400_CURLIB").ok())
        .map(|value| value.trim().to_uppercase())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "QGPL".to_string());
    validate_object_name(&fallback)?;
    Ok(resolve_library_path(root, &fallback)?.join(object))
}

pub fn list_libraries(root_path: &Path) -> Result<Vec<String>, ObjectError> {
    if !root_path.exists() {
        return Err(ObjectError::NotFound(root_path.display().to_string()));
    }
    if !root_path.is_dir() {
        return Err(ObjectError::InvalidLibrary(root_path.display().to_string()));
    }

    let mut libraries = Vec::new();
    for entry in fs::read_dir(root_path)? {
        let entry = entry?;
        let path = entry.path();
        if let Ok(object) = describe_object(&path)
            && object.objtype == "*LIB"
        {
            libraries.push(object.name);
        }
    }

    libraries.sort();
    Ok(libraries)
}

pub fn delete_object(path: &Path) -> Result<(), ObjectError> {
    let _ = get_objtype(path)?;
    if path.is_dir() {
        fs::remove_dir_all(path)?;
    } else {
        fs::remove_file(path)?;
    }
    Ok(())
}

pub fn copy_object(src: &Path, dst: &Path) -> Result<(), ObjectError> {
    let source = describe_object(src)?;
    if dst.exists() {
        return Err(ObjectError::AlreadyExists);
    }

    if src.is_dir() {
        copy_dir_recursive(src, dst)?;
    } else {
        fs::copy(src, dst)?;
    }

    catalog_object(
        dst,
        &source.objtype,
        source.attribute.as_deref(),
        source.text.as_deref(),
    )?;
    Ok(())
}

pub fn list_objects(lib_path: &Path) -> Result<Vec<L400Object>, ObjectError> {
    validate_library_path(lib_path)?;
    let mut objects = Vec::new();
    for entry in fs::read_dir(lib_path)? {
        let entry = entry?;
        let path = entry.path();
        if let Ok(obj) = describe_object(&path) {
            objects.push(obj);
        }
    }
    objects.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(objects)
}

pub fn list_members(lib_path: &Path, file: &str) -> Result<Vec<SourceMemberInfo>, ObjectError> {
    validate_object_name(file)?;
    validate_library_path(lib_path)?;

    let source_file = lib_path.join(file);
    if !source_file.exists() {
        return Err(ObjectError::NotFound(source_file.display().to_string()));
    }
    if fs::symlink_metadata(&source_file)?.file_type().is_symlink() || !source_file.is_dir() {
        return Err(ObjectError::InvalidType(format!(
            "source file {} is not a directory",
            source_file.display()
        )));
    }

    let mut members = Vec::new();
    for entry in fs::read_dir(&source_file)? {
        let entry = entry?;
        if let Some(member) = member_info_from_path(&entry.path()) {
            members.push(member);
        }
    }

    members.sort_by(|left, right| left.file_name.cmp(&right.file_name));
    Ok(members)
}

pub fn member_path(lib_path: &Path, file: &str, member: &str) -> Result<PathBuf, ObjectError> {
    validate_library_path(lib_path)?;
    validate_object_name(file)?;
    validate_object_name(member)?;

    let source_file = lib_path.join(file);
    if !source_file.exists() {
        return Err(ObjectError::NotFound(source_file.display().to_string()));
    }
    if fs::symlink_metadata(&source_file)?.file_type().is_symlink() || !source_file.is_dir() {
        return Err(ObjectError::InvalidType(format!(
            "source file {} is not a directory",
            source_file.display()
        )));
    }

    Ok(source_file.join(member))
}

pub fn create_source_member(
    lib_path: &Path,
    file: &str,
    member: &str,
) -> Result<PathBuf, ObjectError> {
    let path = member_path(lib_path, file, member)?;
    if path.exists() {
        return Err(ObjectError::AlreadyExists);
    }

    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)?;
    Ok(path)
}

pub fn open_object_direct(path: &Path) -> Result<fs::File, ObjectError> {
    let _ = get_objtype(path)?;
    let identity = crate::auth::L400Identity::from_env();
    let allowed =
        crate::auth::check_authority_for_identity(path, &identity, crate::auth::L400Authority::Use)
            .map_err(|error| {
                ObjectError::Fs(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    error,
                ))
            })?;
    if !allowed {
        let _ = crate::audit::audit_event(
            "AUTH_DENIED",
            &identity.profile,
            path,
            "source=runtime operation=file_open",
        );
        return Err(ObjectError::Fs(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "Linux/400 object authority denied",
        )));
    }
    let mut options = fs::OpenOptions::new();
    options.read(true);

    #[cfg(target_os = "linux")]
    options.custom_flags(rustix::fs::OFlags::DIRECT.bits() as i32);

    let file = options.open(path)?;
    Ok(file)
}

/// Check that a buffer meets the alignment requirements of `O_DIRECT`.
pub fn validate_alignment(buffer: &[u8], alignment: usize) -> bool {
    (buffer.as_ptr() as usize).is_multiple_of(alignment) && buffer.len().is_multiple_of(512)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;
    use tempfile::TempDir;

    fn temp_root() -> TempDir {
        tempfile::tempdir().expect("Could not create temporary root")
    }

    #[test]
    fn database_file_can_only_share_a_regular_program_identity() {
        let root = temp_root();
        let path = root.path().join("BOTH");
        assert!(database_file_target_available(&path).unwrap());
        fs::write(&path, b"").unwrap();
        assert!(database_file_target_available(&path).is_err());
        set_objtype(&path, "*PGM").unwrap();
        assert!(!database_file_target_available(&path).unwrap());
        catalog_object(&path, "*PGM", None, None).unwrap();
        assert!(database_file_target_available(&path).unwrap());
        let link = root.path().join("LINK");
        fs::hard_link(&path, &link).unwrap();
        assert!(!database_file_target_available(&path).unwrap());
        fs::remove_file(&link).unwrap();
        for other in ["*DTAQ", "*FILE", "*MODULE"] {
            set_objtype(&path, other).unwrap();
            assert!(!database_file_target_available(&path).unwrap());
        }
        std::os::unix::fs::symlink(root.path().join("MISSING"), &link).unwrap();
        assert!(database_file_target_available(&link).is_err());
    }

    #[test]
    fn typed_library_search_preserves_job_precedence_and_fails_on_corruption() {
        let root = tempfile::tempdir().unwrap();
        let job = crate::context::ExecutionContext {
            identity: crate::auth::L400Identity::from_env(),
            root: root.path().into(),
            qtemp: root.path().join(".jobs/a/QTEMP"),
            current_library: "A".into(),
            library_list: vec!["QTEMP".into(), "B".into(), "C".into()],
        };
        crate::context::with_context(&job, || {
            for lib in ["A", "QTEMP", "B", "C"] {
                let folder = resolve_library_path(root.path(), lib).unwrap();
                fs::create_dir_all(&folder).unwrap();
                set_objtype(&folder, "*LIB").unwrap();
                let path = folder.join("ITEM");
                fs::write(&path, []).unwrap();
                set_objtype(
                    &path,
                    match lib {
                        "A" => "*DTAARA",
                        "QTEMP" => "*MSGF",
                        _ => "*PGM",
                    },
                )
                .unwrap();
            }
            let lookup =
                |name: &str, kind: &str| resolve_typed_object_path(root.path(), name, None, kind);
            assert_eq!(
                lookup("item", "*DTAARA").unwrap(),
                root.path().join("A/ITEM")
            );
            assert_eq!(
                lookup("*LIBL/item", "*MSGF").unwrap(),
                job.qtemp.join("ITEM")
            );
            assert_eq!(lookup("ITEM", "*PGM").unwrap(), root.path().join("B/ITEM"));
            assert_eq!(
                lookup("C/ITEM", "*PGM").unwrap(),
                root.path().join("C/ITEM")
            );
            for name in ["*CURLIB/ITEM", "A/ITEM", "*ALL/ITEM", "C/../ITEM", "/ITEM"] {
                assert!(lookup(name, "*PGM").is_err(), "{name}");
            }
            assert!(lookup("ITEM", "*INVALID").is_err());
            let earlier = root.path().join("B/ITEM");
            xattr::remove(&earlier, crate::zfs::L400_OBJTYPE_ATTR).unwrap();
            assert!(lookup("ITEM", "*PGM").is_err());
            fs::remove_file(&earlier).unwrap();
            std::os::unix::fs::symlink(root.path().join("A/ITEM"), &earlier).unwrap();
            assert!(lookup("ITEM", "*PGM").is_err());
            fs::remove_file(&earlier).unwrap();
            assert_eq!(lookup("ITEM", "*PGM").unwrap(), root.path().join("C/ITEM"));
        });
    }

    struct EnvGuard {
        key: &'static str,
        original: Option<OsString>,
    }

    impl EnvGuard {
        fn set(key: &'static str, value: &str) -> Self {
            let original = env::var_os(key);
            // Tests need process-wide env changes to exercise fallback policy.
            unsafe {
                env::set_var(key, value);
            }
            Self { key, original }
        }

        fn remove(key: &'static str) -> Self {
            let original = env::var_os(key);
            unsafe {
                env::remove_var(key);
            }
            Self { key, original }
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            match &self.original {
                Some(value) => unsafe {
                    env::set_var(self.key, value);
                },
                None => unsafe {
                    env::remove_var(self.key);
                },
            }
        }
    }

    #[test]
    fn names_cannot_escape_catalog_directories() {
        let root = temp_root();
        let lib = create_library(root.path(), "MYLIB").unwrap();
        for name in ["../OUTSIDE", "/tmp/OUTSIDE", "..", ".hidden", "A/B", "A\nB"] {
            assert!(create_library(root.path(), name).is_err());
            assert!(create_object(&lib, name, "*PGM").is_err());
            assert!(resolve_object_path(root.path(), &format!("MYLIB/{name}"), None).is_err());
        }
    }

    #[test]
    fn catalog_refresh_preserves_owner() {
        let root = temp_root();
        let lib = create_library(root.path(), "MYLIB").unwrap();
        let object = create_object(&lib, "OBJ", "*PGM").unwrap();
        xattr::set(&object, L400_OWNER_ATTR, b"ORIGINAL").unwrap();
        xattr::set(&object, L400_OWNER_UID_ATTR, b"12345").unwrap();
        catalog_object(&object, "*PGM", None, Some("updated")).unwrap();
        assert_eq!(
            describe_object(&object).unwrap().owner.as_deref(),
            Some("ORIGINAL")
        );
        assert_eq!(
            read_l400_attr(&object, L400_OWNER_UID_ATTR)
                .unwrap()
                .as_deref(),
            Some("12345")
        );
    }

    #[test]
    fn create_and_list_library_objects() {
        let root = temp_root();
        let lib = create_library(root.path(), "QSYS").expect("create_library failed");

        create_object_with_metadata(&lib, "DEMOUSR", "*USRPRF", Some("USRPRF"), Some("Demo"))
            .expect("create_object_with_metadata failed");
        create_object_with_metadata(&lib, "HELLO", "*PGM", Some("C"), Some("Demo program"))
            .expect("create_object_with_metadata failed");

        let objects = list_objects(&lib).expect("list_objects failed");
        assert_eq!(objects.len(), 2);
        assert_eq!(objects[0].name, "DEMOUSR");
        assert_eq!(objects[1].attribute.as_deref(), Some("C"));
    }

    #[test]
    fn lookup_and_copy_preserve_metadata() {
        let root = temp_root();
        let lib = create_library(root.path(), "QGPL").expect("create_library failed");
        let source =
            create_object_with_metadata(&lib, "SOURCE", "*PGM", Some("CL"), Some("CL program"))
                .expect("create_object_with_metadata failed");

        let dest = lib.join("COPY");
        copy_object(&source, &dest).expect("copy_object failed");

        let copied = describe_object(&dest).expect("describe_object failed");
        assert_eq!(copied.objtype, "*PGM");
        assert_eq!(copied.attribute.as_deref(), Some("CL"));
        assert_eq!(copied.text.as_deref(), Some("CL program"));
    }

    #[test]
    fn delete_directory_object_works_for_libraries() {
        let root = temp_root();
        let lib = create_library(root.path(), "QTEMP").expect("create_library failed");
        assert!(lib.exists());
        delete_object(&lib).expect("delete_object failed");
        assert!(!lib.exists());
    }

    #[test]
    fn create_object_requires_l400_library() {
        let root = temp_root();
        let plain_dir = root.path().join("plain");
        fs::create_dir(&plain_dir).unwrap();

        let result = create_object(&plain_dir, "BADOBJ", "*PGM");
        assert!(matches!(
            result,
            Err(ObjectError::Zfs(_) | ObjectError::InvalidLibrary(_))
        ));
    }

    #[test]
    fn create_library_ignores_blank_dataset_prefix() {
        let _prefix = EnvGuard::set("L400_ZFS_DATASET_PREFIX", "   ");
        let _toggle = EnvGuard::remove("L400_ZFS_CREATE_DATASETS");

        let root = temp_root();
        let lib = create_library(root.path(), "QSYS").expect("create_library failed");

        assert_eq!(lib, root.path().join("QSYS"));
        assert!(lib.exists());
        assert_eq!(get_objtype(&lib).unwrap(), "*LIB");
    }

    #[test]
    fn create_library_respects_explicit_dataset_disable() {
        let _toggle = EnvGuard::set("L400_ZFS_CREATE_DATASETS", "0");
        let _prefix = EnvGuard::set("L400_ZFS_DATASET_PREFIX", "pool/linux400");

        let root = temp_root();
        let lib = create_library(root.path(), "QGPL").expect("create_library failed");

        assert_eq!(lib, root.path().join("QGPL"));
        assert!(lib.exists());
        assert_eq!(get_objtype(&lib).unwrap(), "*LIB");
    }

    #[test]
    fn list_libraries_filters_non_libraries() {
        let root = temp_root();
        let qsys = create_library(root.path(), "QSYS").expect("create_library failed");
        create_library(root.path(), "QGPL").expect("create_library failed");
        create_object_with_metadata(&qsys, "HELLO", "*PGM", Some("CL"), None)
            .expect("create_object_with_metadata failed");

        let libraries = list_libraries(root.path()).expect("list_libraries failed");
        assert_eq!(libraries, vec!["QGPL".to_string(), "QSYS".to_string()]);
    }

    #[test]
    fn create_and_list_source_members() {
        let root = temp_root();
        let lib = create_library(root.path(), "QGPL").expect("create_library failed");
        let source_file = lib.join("QCLSRC");
        fs::create_dir(&source_file).expect("Could not create source file");
        catalog_object(
            &source_file,
            "*FILE",
            Some("SRC"),
            Some("Source physical file"),
        )
        .expect("catalog_object failed");

        create_source_member(&lib, "QCLSRC", "HELLO.CLP").expect("create_source_member failed");
        create_source_member(&lib, "QCLSRC", "DEMO.RPGLE").expect("create_source_member failed");

        let members = list_members(&lib, "QCLSRC").expect("list_members failed");
        assert_eq!(members.len(), 2);
        assert_eq!(members[0].file_name, "DEMO.RPGLE");
        assert_eq!(members[0].name, "DEMO");
        assert_eq!(members[0].type_, "RPGLE");
        assert_eq!(members[1].file_name, "HELLO.CLP");
        assert_eq!(
            member_path(&lib, "QCLSRC", "HELLO.CLP").unwrap(),
            source_file.join("HELLO.CLP")
        );
    }
}
