//! Operation-scoped original authority for PF schema/member writers.
//! Serialization covers these writers, not readers, raw sled or external IO.
use super::*;
use std::{
    collections::HashMap,
    fs::{self, File, OpenOptions},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::PathBuf,
    sync::{Arc, Mutex, OnceLock, Weak},
};
use xattr::FileExt;

type Gate = Mutex<()>;
type Identity = (u64, u64);

fn denied(message: &str) -> DbError {
    std::io::Error::new(std::io::ErrorKind::PermissionDenied, message).into()
}

fn gate(identity: Identity) -> Result<Arc<Gate>, DbError> {
    static GATES: OnceLock<Mutex<HashMap<Identity, Weak<Gate>>>> = OnceLock::new();
    let mut gates = GATES
        .get_or_init(Default::default)
        .lock()
        .map_err(|_| denied("PF metadata lock registry unavailable"))?;
    gates.retain(|_, gate| gate.strong_count() != 0);
    if let Some(gate) = gates.get(&identity).and_then(Weak::upgrade) {
        return Ok(gate);
    }
    let gate = Arc::new(Mutex::new(()));
    gates.insert(identity, Arc::downgrade(&gate));
    Ok(gate)
}

struct Operation {
    db: Option<Db>,
    _native: Option<BdbHandle>,
    file: File,
    path: PathBuf,
    backend_attribute: Option<StorageBackend>,
    gate: Arc<Gate>,
    // All backend state, descriptor and the gate die before the capability.
    lifetime: Option<crate::storage::ResourceLease>,
}
impl Operation {
    fn open(path: &Path, needs_backend: bool) -> Result<Self, DbError> {
        let reserved = crate::storage::reserve_resource(path)?;
        let cache_path = if let Some(reservation) = &reserved {
            reservation.path()
        } else {
            path
        }
        .to_path_buf();
        let path = match &reserved {
            Some(r) => r.path().to_path_buf(),
            None => fs::canonicalize(path)?,
        };
        require_physical_file(&path)?;
        require_data_authority(&path, crate::auth::L400Authority::Change)?;
        let backend_attribute = read_storage_backend(&path)?;
        let backend = backend_attribute.unwrap_or(default_storage_backend());
        let lifetime = reserved.map(|r| r.bind(backend)).transpose()?;
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK)
            .open(&path)?;
        let metadata = file.metadata()?;
        let kind = match backend {
            StorageBackend::Sled => metadata.is_dir(),
            StorageBackend::BerkeleyDb => metadata.is_file(),
        };
        if !kind {
            return Err(denied("PF metadata resource kind changed"));
        }
        // Use the real cache admission; a raw standalone cache is not adopted.
        let db = if needs_backend && backend == StorageBackend::Sled {
            Some(open_sled_db(&cache_path)?)
        } else {
            None
        };
        // The native tree lock also belongs to the original Service. Keep
        // its admission live through metadata publication and fsync.
        let native = (backend == StorageBackend::BerkeleyDb)
            .then(|| BdbHandle::open(&path, false))
            .transpose()?;
        let operation = Self {
            _native: native,
            gate: gate((metadata.dev(), metadata.ino()))?,
            db,
            file,
            path,
            backend_attribute,
            lifetime,
        };
        operation.check()?;
        Ok(operation)
    }
    fn check(&self) -> Result<(), DbError> {
        match &self.lifetime {
            Some(lifetime) => lifetime.check(&self.path)?,
            None => crate::storage::ResourceLease::require_standalone_scope()?,
        }
        let held = self.file.metadata()?;
        let current = fs::symlink_metadata(&self.path)?;
        if current.file_type().is_symlink()
            || (held.dev(), held.ino()) != (current.dev(), current.ino())
        {
            return Err(denied("PF metadata original descriptor changed"));
        }
        crate::storage::check_existing_cache_lifetime(&self.path)?;
        require_physical_file(&self.path)?;
        require_data_authority(&self.path, crate::auth::L400Authority::Change)?;
        if read_storage_backend(&self.path)? != self.backend_attribute {
            return Err(denied("PF metadata backend definition changed"));
        }
        if let Some(lifetime) = &self.lifetime {
            lifetime.check(&self.path)?;
        }
        Ok(())
    }
    fn write(&self, attribute: &str, value: &[u8]) -> Result<(), DbError> {
        self.check()?;
        // Mutate the held resource, never a newly substituted pathname target.
        self.file.set_xattr(attribute, value)?;
        #[cfg(test)]
        observe("written");
        self.check()
    }
}

pub(super) fn write_schema(path: &Path, schema: &PfSchema) -> Result<(), DbError> {
    let operation = Operation::open(path, false)?;
    #[cfg(test)]
    observe("reserved");
    let _guard = operation
        .gate
        .lock()
        .map_err(|_| denied("PF metadata writer unwound; inspect state"))?;
    operation.check()?;
    #[cfg(test)]
    observe("locked");
    let fields = schema
        .fields
        .iter()
        .map(|field| {
            format!(
                "{}:{}:{}:{}",
                field.name,
                field.type_,
                field.length,
                field.text.as_deref().unwrap_or("")
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    operation.write(
        L400_RECORD_LEN_ATTR,
        schema.record_len.to_string().as_bytes(),
    )?;
    operation.write(
        L400_DATA_FORMAT_VERSION_ATTR,
        L400_DATA_FORMAT_VERSION.to_string().as_bytes(),
    )?;
    operation.write(L400_FIELD_SCHEMA_ATTR, fields.as_bytes())?;
    operation.write(L400_KEY_FIELDS_ATTR, schema.key_fields.join(",").as_bytes())?;
    operation.file.sync_all()?;
    operation.check()
}

pub(super) fn add_member(path: &Path, member: &str) -> Result<bool, DbError> {
    let member = member.trim().to_uppercase();
    crate::object::validate_object_name(&member)?;
    let operation = Operation::open(path, true)?;
    #[cfg(test)]
    observe("reserved");
    let _guard = operation
        .gate
        .lock()
        .map_err(|_| denied("PF metadata writer unwound; inspect state"))?;
    operation.check()?;
    #[cfg(test)]
    observe("locked");
    if operation.db.is_none() && member != DEFAULT_PF_MEMBER {
        return Err(unsupported_native_member());
    }
    // Read and update under the same gate. Descriptor reads preserve identity.
    let raw = operation
        .file
        .get_xattr(L400_PF_MEMBERS_ATTR)?
        .unwrap_or_else(|| DEFAULT_PF_MEMBER.as_bytes().to_vec());
    let raw = String::from_utf8(raw)
        .map_err(|_| DbError::CpfInvalidRecordFormat("Invalid member metadata UTF-8".into()))?;
    let mut members: Vec<String> = raw
        .split(',')
        .map(|m| m.trim().to_uppercase())
        .filter(|m| !m.is_empty())
        .collect();
    if members.iter().any(|m| m.eq_ignore_ascii_case(&member)) {
        operation.check()?;
        return Ok(false);
    }
    if let Some(db) = &operation.db {
        operation.check()?;
        db.open_tree(pf_member_tree_name(&member))?;
        db.flush()?;
    }
    operation.write(
        L400_PF_MEMBERS_ATTR,
        {
            members.push(member);
            members.join(",")
        }
        .as_bytes(),
    )?;
    operation.file.sync_all()?;
    operation.check()?;
    Ok(true)
}

#[cfg(test)]
thread_local! {
    static OBSERVER: std::cell::RefCell<Option<Box<dyn FnOnce()>>> = const { std::cell::RefCell::new(None) };
    static STAGE: std::cell::Cell<&'static str> = const { std::cell::Cell::new("") };
}
#[cfg(test)]
pub(crate) fn with_metadata_observer<T>(
    stage: &'static str,
    observer: impl FnOnce() + 'static,
    run: impl FnOnce() -> T,
) -> T {
    struct Restore(Option<Box<dyn FnOnce()>>, &'static str);
    impl Drop for Restore {
        fn drop(&mut self) {
            OBSERVER.with(|v| *v.borrow_mut() = self.0.take());
            STAGE.with(|v| v.set(self.1));
        }
    }
    let _restore = Restore(
        OBSERVER.with(|v| v.replace(Some(Box::new(observer)))),
        STAGE.with(|v| v.replace(stage)),
    );
    run()
}
#[cfg(test)]
fn observe(stage: &str) {
    if STAGE.with(|v| v.get() == stage) {
        let observer = OBSERVER.with(|v| v.borrow_mut().take());
        if let Some(observer) = observer {
            observer();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn descriptor_identity_serializes_hardlink_aliases_without_native_backend() {
        let directory = tempfile::tempdir().unwrap();
        let first = directory.path().join("original");
        let alias = directory.path().join("alias");
        fs::write(&first, b"identity only, not a BDB database").unwrap();
        fs::hard_link(&first, &alias).unwrap();
        let one = File::open(&first).unwrap().metadata().unwrap();
        let two = File::open(&alias).unwrap().metadata().unwrap();
        let a = gate((one.dev(), one.ino())).unwrap();
        let b = gate((two.dev(), two.ino())).unwrap();
        assert!(Arc::ptr_eq(&a, &b));
        let _held = a.lock().unwrap();
        assert!(b.try_lock().is_err());
    }
}
