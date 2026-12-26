//! Both actual resources of an LF retain the original, issued owner.
use super::*;
use std::sync::atomic::{AtomicBool, Ordering};

pub(super) struct LogicalLifetime {
    base_attribute: String,
    backend_attribute: Option<StorageBackend>,
    physical_backend_attribute: Option<StorageBackend>,
    backend: StorageBackend,
    compromised: AtomicBool,
    physical: crate::storage::ResourceLease,
    logical: crate::storage::ResourceLease,
}

fn denied(message: &str) -> DbError {
    std::io::Error::new(std::io::ErrorKind::PermissionDenied, message).into()
}

impl LogicalLifetime {
    pub(super) fn bind(
        logical: Option<crate::storage::ResourceLease>,
        physical: Option<crate::storage::ResourceLease>,
        base_attribute: String,
        backend_attribute: Option<StorageBackend>,
        physical_backend_attribute: Option<StorageBackend>,
        backend: StorageBackend,
    ) -> Result<Option<Self>, DbError> {
        match (logical, physical) {
            (None, None) => Ok(None),
            (Some(logical), Some(physical)) => {
                logical.with_scope(logical.path(), || physical.check(physical.path()))??;
                Ok(Some(Self {
                    base_attribute,
                    backend_attribute,
                    physical_backend_attribute,
                    backend,
                    compromised: AtomicBool::new(false),
                    physical,
                    logical,
                }))
            }
            _ => Err(denied(
                "LF resources require the same original runtime scope",
            )),
        }
    }

    pub(super) fn path(&self) -> &Path {
        self.logical.path()
    }

    pub(super) fn with_scope<T>(
        &self,
        lf: &LogicalFile,
        operation: impl FnOnce() -> Result<T, DbError>,
    ) -> Result<T, DbError> {
        self.logical.with_scope(&lf.path, || {
            self.check(lf)?;
            let result = operation();
            self.check(lf)?;
            result
        })?
    }

    fn check(&self, lf: &LogicalFile) -> Result<(), DbError> {
        self.logical.check(&lf.path)?;
        self.physical.check(&lf.base_path)?;
        if lf.base_pf != self.base_attribute
            || lf.backend != self.backend
            || lf.path.file_name().unwrap_or_default().to_string_lossy() != lf.name
        {
            return Err(denied(
                "LF public metadata cannot redirect its bound resources",
            ));
        }
        if self.compromised.load(Ordering::Acquire) {
            return Err(denied("LF original binding was compromised"));
        }
        let binding = || -> Result<(), DbError> {
            if read_string_attr(&lf.path, L400_BASE_PF_ATTR)?.as_deref()
                != Some(self.base_attribute.as_str())
                || read_storage_backend(&lf.path)? != self.backend_attribute
                || read_storage_backend(&lf.base_path)? != self.physical_backend_attribute
            {
                return Err(denied("LF persisted origin changed; no rebind"));
            }
            Ok(())
        };
        if let Err(error) = binding() {
            self.compromised.store(true, Ordering::Release);
            return Err(error);
        }
        // Lifetime never grants object authority; use the existing PF evaluator.
        require_physical_file(&lf.base_path)?;
        if lf.initializing {
            let library = lf
                .path
                .parent()
                .ok_or_else(|| denied("LF library required"))?;
            require_data_authority(library, crate::auth::L400Authority::Change)?;
        }
        Ok(())
    }
}

/// Private derived-index work. The real PF borrow, its original lifetime and
/// current Change authority are required; no public LF handle is granted.
pub(super) struct Maintenance<'a> {
    lf: LogicalFile,
    pf: &'a PhysicalFile,
}
impl<'a> Maintenance<'a> {
    pub(super) fn open(path: &Path, pf: &'a PhysicalFile) -> Result<Self, DbError> {
        let lf = pf.with_lifetime(|| {
            require_data_authority(&pf.path, crate::auth::L400Authority::Change)?;
            LogicalFile::open_checked(path, Some(pf))
        })?;
        Ok(Self { lf, pf })
    }
    fn access<T>(
        &self,
        operation: impl FnOnce(&LogicalFile) -> Result<T, DbError>,
    ) -> Result<T, DbError> {
        self.pf.with_lifetime(|| {
            require_data_authority(&self.pf.path, crate::auth::L400Authority::Change)?;
            self.lf.with_original_resources(|| {
                if self.lf.lifetime.is_some() {
                    self.lf.require_lf_kind()?;
                }
                operation(&self.lf)
            })
        })
    }
    pub(super) fn insert(&self, key: &[u8], value: &[u8]) -> Result<(), DbError> {
        self.access(|lf| lf.insert_idx_scoped(key, value))
    }
    pub(super) fn delete(&self, key: &[u8]) -> Result<(), DbError> {
        #[cfg(test)]
        before_index_delete();
        self.access(|lf| lf.delete_idx_scoped(key))
    }
}

// Deterministic one-shot fixture metadata change after real index admission.
// Production authority/resources and error propagation are never substituted.
#[cfg(test)]
thread_local! {
    static INDEX_DELETE: std::cell::RefCell<Option<Box<dyn FnOnce()>>> = const { std::cell::RefCell::new(None) };
}
#[cfg(test)]
fn before_index_delete() {
    let callback = INDEX_DELETE.with(|slot| slot.borrow_mut().take());
    if let Some(callback) = callback {
        callback();
    }
}
#[cfg(test)]
pub(crate) fn with_index_delete_observer<T>(
    observer: impl FnOnce() + 'static,
    operation: impl FnOnce() -> T,
) -> T {
    struct Restore(Option<Box<dyn FnOnce()>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            INDEX_DELETE.with(|slot| *slot.borrow_mut() = self.0.take());
        }
    }
    let previous = INDEX_DELETE.with(|slot| slot.replace(Some(Box::new(observer))));
    let _restore = Restore(previous);
    operation()
}
