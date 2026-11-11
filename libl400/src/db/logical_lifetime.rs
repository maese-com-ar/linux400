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
