mod owned;
mod sled_handles;
pub(crate) use owned::{ResourceLease, reserve_resource};
use sha2::Digest;
pub use sled_handles::{SledDb, SledIter, SledTree};
use std::collections::HashMap;
use std::env;
use std::fs;
use std::io::Read;
use std::path::Path;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use thiserror::Error;

pub const L400_STORAGE_BACKEND_ATTR: &str = "user.l400.storage_backend";
pub const L400_RECORD_LEN_ATTR: &str = "user.l400.record_len";
pub const L400_BASE_PF_ATTR: &str = "user.l400.base_pf";
pub const L400_FIELD_SCHEMA_ATTR: &str = "user.l400.field_schema";
pub const L400_KEY_FIELDS_ATTR: &str = "user.l400.key_fields";
pub const L400_PF_MEMBERS_ATTR: &str = "user.l400.pf_members";
pub const L400_DATA_FORMAT_VERSION_ATTR: &str = "user.l400.data.version";
pub const L400_DATA_FORMAT_VERSION: u32 = 1;
pub const L400_OUTQ_RETENTION_DAYS_ATTR: &str = "user.l400.outq.retention_days";
pub const L400_OUTQ_ROUTING_ATTR: &str = "user.l400.outq.routing";
pub const L400_OUTQ_DEFAULT_STATUS_ATTR: &str = "user.l400.outq.default_status";
pub const L400_SPOOL_OWNER_ATTR: &str = "user.l400.spool.owner";
pub const L400_SPOOL_JOB_ATTR: &str = "user.l400.spool.job";
pub const L400_SPOOL_OUTQ_ATTR: &str = "user.l400.spool.outq";
pub const L400_SPOOL_STATUS_ATTR: &str = "user.l400.spool.status";
pub const L400_SPOOL_SIZE_ATTR: &str = "user.l400.spool.size";
pub const L400_SPOOL_PAGES_ATTR: &str = "user.l400.spool.pages";
pub const L400_SPOOL_CREATED_ATTR: &str = "user.l400.spool.created";
pub const L400_SPOOL_RETAINED_ATTR: &str = "user.l400.spool.retained";
pub const L400_SPOOL_FORMTYPE_ATTR: &str = "user.l400.spool.formtype";
pub const L400_TOOLCHAIN_MANIFEST_ATTR: &str = "user.l400.toolchain.manifest";
pub const L400_TOOLCHAIN_MANIFEST_VERSION: u32 = 1;
pub const L400_JOBQ_STATUS_ATTR: &str = "user.l400.jobq.status";
pub const L400_JOBQ_SUBSYSTEM_ATTR: &str = "user.l400.jobq.subsystem";
pub const L400_JOBQ_MAX_ACTIVE_ATTR: &str = "user.l400.jobq.max_active";
pub const L400_JOBQ_PRIORITY_ATTR: &str = "user.l400.jobq.priority";
// Cache, Db, Tree and Iter share the same actual backend owner. Explicit eviction
// does not certify closure while any derived value survives.
type CachedDb = Arc<sled_handles::Backend>;
static SLED_DB_CACHE: OnceLock<Mutex<HashMap<PathBuf, CachedDb>>> = OnceLock::new();
thread_local! {
    static RUNTIME_LIFETIME: std::cell::RefCell<Option<crate::service::lifetime::Lease>> = const { std::cell::RefCell::new(None) };
}

/// Only a live original Service-issued capability enters this dynamic scope.
/// Nothing is derived from ExecutionContext, a path, UID or a serialized record.
pub(crate) fn with_runtime_lifetime<T>(
    lease: &crate::service::lifetime::Lease,
    operation: impl FnOnce() -> T,
) -> std::io::Result<T> {
    lease.check()?;
    struct Restore(Option<crate::service::lifetime::Lease>);
    impl Drop for Restore {
        fn drop(&mut self) {
            RUNTIME_LIFETIME.with(|current| *current.borrow_mut() = self.0.take());
        }
    }
    let previous = RUNTIME_LIFETIME.with(|current| current.replace(Some(lease.clone())));
    let _restore = Restore(previous);
    Ok(operation())
}

pub(crate) fn runtime_lifetime() -> Option<crate::service::lifetime::Lease> {
    RUNTIME_LIFETIME.with(|scope| scope.borrow().clone())
}

fn lifetime_error(error: impl ToString) -> sled::Error {
    sled::Error::Unsupported(error.to_string())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StorageBackend {
    Sled,
    BerkeleyDb,
}

impl StorageBackend {
    pub fn as_str(self) -> &'static str {
        match self {
            StorageBackend::Sled => "sled",
            StorageBackend::BerkeleyDb => "berkeleydb",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "sled" => Some(StorageBackend::Sled),
            "berkeleydb" | "bdb" | "libdb" => Some(StorageBackend::BerkeleyDb),
            _ => None,
        }
    }
}

#[derive(Error, Debug)]
pub enum StorageError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Invalid storage backend: {0}")]
    InvalidBackend(String),
    #[error("Unsupported storage backend in this build: {0}")]
    UnsupportedBackend(String),
}

pub fn default_storage_backend() -> StorageBackend {
    env::var("L400_STORAGE_BACKEND")
        .ok()
        .and_then(|value| StorageBackend::parse(&value))
        .unwrap_or(StorageBackend::Sled)
}

pub fn write_storage_backend(path: &Path, backend: StorageBackend) -> Result<(), StorageError> {
    xattr::set(path, L400_STORAGE_BACKEND_ATTR, backend.as_str().as_bytes())?;
    Ok(())
}

pub fn read_storage_backend(path: &Path) -> Result<Option<StorageBackend>, StorageError> {
    let raw = xattr::get(path, L400_STORAGE_BACKEND_ATTR)?;
    match raw {
        Some(raw) => {
            let value = String::from_utf8(raw)
                .map_err(|_| StorageError::InvalidBackend("invalid UTF-8".to_string()))?;
            let backend =
                StorageBackend::parse(&value).ok_or(StorageError::InvalidBackend(value))?;
            Ok(Some(backend))
        }
        None => Ok(None),
    }
}

/// Validate an existing cache owner without opening or creating a backend.
/// Used by descriptor-only metadata IO; no authority is issued by this lookup.
pub(crate) fn check_existing_cache_lifetime(path: &Path) -> Result<(), sled::Error> {
    use std::os::unix::fs::MetadataExt;
    let caller = runtime_lifetime();
    if let Some(caller) = &caller {
        caller.check().map_err(lifetime_error)?;
    }
    let canonical = fs::canonicalize(path).map_err(lifetime_error)?;
    let cache = SLED_DB_CACHE
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .map_err(|_| lifetime_error("sled db cache poisoned"))?;
    for (key, entry) in cache.iter() {
        if key.as_path() != path
            && key.as_path() != canonical.as_path()
            && !fs::canonicalize(key).is_ok_and(|p| p == canonical)
        {
            continue;
        }
        match (&entry.lifetime, &caller) {
            (None, None) => {}
            (Some(original), Some(caller)) if original.same_original(caller) => {
                entry.check()?;
                let held = entry
                    .directory
                    .as_ref()
                    .ok_or_else(|| lifetime_error("Bound cache directory missing"))?
                    .metadata()
                    .map_err(lifetime_error)?;
                let observed = fs::symlink_metadata(&canonical).map_err(lifetime_error)?;
                if !observed.is_dir()
                    || observed.file_type().is_symlink()
                    || (held.dev(), held.ino()) != (observed.dev(), observed.ino())
                {
                    return Err(lifetime_error("Bound storage directory changed"));
                }
            }
            _ => {
                return Err(lifetime_error(
                    "Storage cache original lifetime mismatch; no adoption",
                ));
            }
        }
    }
    if let Some(caller) = &caller {
        caller.check().map_err(lifetime_error)?;
    }
    Ok(())
}

/// Opens the finite original-scoped facade, not a raw sled handle.
/// API migration: callers use SledDb/SledTree; len/is_empty/tree_names are fallible.
/// Direct third-party sled::open and offline backup staging remain separate.
pub fn open_sled_db(path: &Path) -> Result<SledDb, sled::Error> {
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    let lifetime = RUNTIME_LIFETIME.with(|current| current.borrow().clone());
    let mut key = match &lifetime {
        Some(lease) => lease.storage_path(path).map_err(lifetime_error)?,
        None => path.to_path_buf(),
    };
    let cache = SLED_DB_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut cache = cache
        .lock()
        .map_err(|_| lifetime_error("sled db cache poisoned"))?;
    // Preserve standalone key semantics (including relative paths). An alias
    // to an already-bound canonical entry still cannot bypass its capability.
    if lifetime.is_none()
        && let Ok(canonical) = fs::canonicalize(path)
        && cache
            .get(&canonical)
            .is_some_and(|entry| entry.lifetime.is_some())
    {
        key = canonical;
    }
    // Revalidate after waiting for the shared cache lock.
    if let Some(lease) = &lifetime {
        lease.check().map_err(lifetime_error)?;
    }
    if let Some(entry) = cache.get(&key) {
        match (&entry.lifetime, &lifetime) {
            (Some(original), Some(caller)) if original.same_original(caller) => {
                entry.check()?;
                let observed = fs::symlink_metadata(&key).map_err(lifetime_error)?;
                let held = entry
                    .directory
                    .as_ref()
                    .ok_or_else(|| lifetime_error("Bound cache directory missing"))?
                    .metadata()
                    .map_err(lifetime_error)?;
                if !observed.is_dir()
                    || observed.file_type().is_symlink()
                    || (observed.dev(), observed.ino()) != (held.dev(), held.ino())
                {
                    return Err(lifetime_error("Bound storage directory changed"));
                }
            }
            (None, None) => {}
            _ => {
                return Err(lifetime_error(
                    "Storage cache original lifetime mismatch; no adoption",
                ));
            }
        }
        entry.check()?;
        return Ok(SledDb {
            owner: entry.clone(),
        });
    }

    let db = sled::open(&key)?;
    let directory = if let Some(lease) = &lifetime {
        let directory = fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open(&key)
            .map_err(lifetime_error)?;
        lease.check().map_err(lifetime_error)?;
        Some(directory)
    } else {
        None
    };
    let owner = Arc::new(sled_handles::Backend::new(
        db,
        directory,
        key.clone(),
        lifetime,
    ));
    owner.check()?;
    cache.insert(key, owner.clone());
    Ok(SledDb { owner })
}

pub fn write_string_attr(path: &Path, attr: &str, value: &str) -> Result<(), StorageError> {
    xattr::set(path, attr, value.as_bytes())?;
    Ok(())
}

pub fn read_string_attr(path: &Path, attr: &str) -> Result<Option<String>, StorageError> {
    let raw = xattr::get(path, attr)?;
    match raw {
        Some(raw) => Ok(Some(String::from_utf8(raw).map_err(|_| {
            StorageError::InvalidBackend(format!("invalid UTF-8 in {attr}"))
        })?)),
        None => Ok(None),
    }
}

pub fn write_u32_attr(path: &Path, attr: &str, value: u32) -> Result<(), StorageError> {
    write_string_attr(path, attr, &value.to_string())
}

pub fn read_u32_attr(path: &Path, attr: &str) -> Result<Option<u32>, StorageError> {
    match read_string_attr(path, attr)? {
        Some(value) => Ok(Some(value.parse::<u32>().map_err(|_| {
            StorageError::InvalidBackend(format!("invalid integer in {attr}"))
        })?)),
        None => Ok(None),
    }
}

pub fn file_checksum(path: &Path) -> Result<String, StorageError> {
    let mut file = fs::File::open(path)?;
    let mut hasher = sha2::Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        sha2::Digest::update(&mut hasher, &buffer[..read]);
    }
    let digest = sha2::Digest::finalize(hasher);
    Ok(digest
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>())
}

pub fn build_toolchain_manifest(
    path: &Path,
    toolchain: &str,
    version: &str,
    source: Option<&str>,
) -> Result<String, StorageError> {
    let metadata = fs::metadata(path)?;
    let checksum = file_checksum(path)?;
    Ok(format!(
        "manifest_version={}\ntoolchain={}\ntoolchain_version={}\nsize={}\nchecksum={}\nsource={}\n",
        L400_TOOLCHAIN_MANIFEST_VERSION,
        toolchain,
        version,
        metadata.len(),
        checksum,
        source.unwrap_or("-")
    ))
}

pub fn write_toolchain_manifest(
    path: &Path,
    toolchain: &str,
    version: &str,
    source: Option<&str>,
) -> Result<(), StorageError> {
    let manifest = build_toolchain_manifest(path, toolchain, version, source)?;
    write_string_attr(path, L400_TOOLCHAIN_MANIFEST_ATTR, &manifest)?;
    write_string_attr(path, "user.l400.toolchain", toolchain)?;
    write_string_attr(path, "user.l400.toolchain_version", version)?;
    Ok(())
}

pub fn verify_toolchain_manifest(path: &Path) -> Result<(), String> {
    let manifest = read_string_attr(path, L400_TOOLCHAIN_MANIFEST_ATTR)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "missing toolchain manifest".to_string())?;
    let fields = manifest
        .lines()
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| (key.trim().to_string(), value.trim().to_string()))
        .collect::<HashMap<_, _>>();
    if fields.get("manifest_version").map(String::as_str) != Some("1") {
        return Err("unsupported toolchain manifest version".to_string());
    }
    let toolchain = fields.get("toolchain").map(String::as_str).unwrap_or("");
    if !matches!(toolchain, "clc" | "c400c" | "cob400c") {
        return Err(format!("unsupported toolchain '{toolchain}'"));
    }
    let expected = fields
        .get("checksum")
        .ok_or_else(|| "toolchain manifest missing checksum".to_string())?;
    let actual = file_checksum(path).map_err(|error| error.to_string())?;
    if expected != &actual {
        return Err("toolchain manifest checksum mismatch".to_string());
    }
    Ok(())
}

pub(crate) fn close_sled_under(root: &Path) -> Result<(), sled::Error> {
    let cache = SLED_DB_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut cache = cache
        .lock()
        .map_err(|_| sled::Error::Unsupported("Database cache poisoned".into()))?;
    // Queue constructors register before acquiring this cache. A live or
    // constructing handle denies close; hold the registry gate until all
    // flushes and eviction succeed. Errors never silently reset poison.
    let health = crate::dtaq::quiesce_health_under(root)
        .map_err(|e| sled::Error::Unsupported(e.to_string()))?;
    for (_, db) in cache.iter().filter(|(path, _)| path.starts_with(root)) {
        db.db.flush()?;
    }
    cache.retain(|path, _| !path.starts_with(root));
    health.commit();
    Ok(())
}

/// Offline capture excludes constructors until this guard drops. Unlike explicit
/// recovery close, a backup never clears an uncertain queue's health decision.
pub(crate) fn quiesce_sled_for_backup(
    root: &Path,
) -> Result<crate::dtaq::HealthClose<'static>, sled::Error> {
    let cache = SLED_DB_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut cache = cache
        .lock()
        .map_err(|_| sled::Error::Unsupported("Database cache poisoned".into()))?;
    let health = crate::dtaq::quiesce_health_for_backup(root)
        .map_err(|e| sled::Error::Unsupported(e.to_string()))?;
    health
        .ensure_healthy()
        .map_err(|e| sled::Error::Unsupported(e.to_string()))?;
    for (_, db) in cache.iter().filter(|(path, _)| {
        path.starts_with(root) || std::fs::canonicalize(path).is_ok_and(|p| p.starts_with(root))
    }) {
        db.db.flush()?;
    }
    cache.retain(|path, _| {
        !(path.starts_with(root) || std::fs::canonicalize(path).is_ok_and(|p| p.starts_with(root)))
    });
    Ok(health)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backend_parser_accepts_aliases() {
        assert_eq!(StorageBackend::parse("sled"), Some(StorageBackend::Sled));
        assert_eq!(
            StorageBackend::parse("berkeleydb"),
            Some(StorageBackend::BerkeleyDb)
        );
        assert_eq!(
            StorageBackend::parse("bdb"),
            Some(StorageBackend::BerkeleyDb)
        );
        assert_eq!(StorageBackend::parse("nope"), None);
    }

    #[test]
    fn default_backend_matches_current_target() {
        assert_eq!(default_storage_backend(), StorageBackend::Sled);
    }

    #[test]
    fn toolchain_manifest_verifies_and_detects_tampering() {
        let dir = tempfile::tempdir().expect("tempdir");
        let program = dir.path().join("HELLO");
        std::fs::write(&program, b"#!/bin/sh\nexit 0\n").expect("write program");

        for toolchain in ["clc", "c400c", "cob400c"] {
            std::fs::write(&program, b"original").unwrap();
            write_toolchain_manifest(&program, toolchain, "0.2.0", Some("HELLO"))
                .expect("write manifest");
            verify_toolchain_manifest(&program).expect("verify manifest");
            std::fs::write(&program, b"modified").expect("tamper");
            assert!(verify_toolchain_manifest(&program).is_err());
        }
    }
}
