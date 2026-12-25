//! Issued storage capabilities, never reconstructed from persisted paths.
use super::StorageBackend;
use crate::service::lifetime::Lease;
use std::{
    fs::{self, File, OpenOptions},
    io,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

fn denied(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, message)
}

/// Holds original authority before a constructor can create backend state.
pub(crate) struct Reservation {
    path: PathBuf,
    lifetime: Lease,
}

/// The consumer places this after its backend. No Clone, import or serialization.
pub(crate) struct ResourceLease {
    resource: File,
    backend: StorageBackend,
    path: PathBuf,
    compromised: AtomicBool,
    lifetime: Lease,
}

pub(crate) fn reserve_resource(path: &Path) -> io::Result<Option<Reservation>> {
    let scope = super::RUNTIME_LIFETIME.with(|scope| scope.borrow().clone());
    scope
        .map(|lease| {
            Ok(Reservation {
                path: lease.storage_path(path)?,
                lifetime: lease,
            })
        })
        .transpose()
}

impl Reservation {
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn bind(self, backend: StorageBackend) -> io::Result<ResourceLease> {
        self.lifetime.check()?;
        let flags = libc::O_NOFOLLOW
            | libc::O_CLOEXEC
            | libc::O_NONBLOCK
            | if backend == StorageBackend::Sled {
                libc::O_DIRECTORY
            } else {
                0
            };
        let resource = OpenOptions::new()
            .read(true)
            .custom_flags(flags)
            .open(&self.path)?;
        let bound = ResourceLease {
            resource,
            backend,
            path: self.path,
            compromised: AtomicBool::new(false),
            lifetime: self.lifetime,
        };
        bound.check(&bound.path)?;
        Ok(bound)
    }
}

impl ResourceLease {
    pub(crate) fn backend(&self) -> StorageBackend {
        self.backend
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn require_standalone_scope() -> io::Result<()> {
        super::RUNTIME_LIFETIME.with(|scope| {
            if scope.borrow().is_some() {
                Err(denied(
                    "Standalone PF cannot enter an original runtime scope",
                ))
            } else {
                Ok(())
            }
        })
    }

    pub(crate) fn with_scope<T>(
        &self,
        path: &Path,
        operation: impl FnOnce() -> T,
    ) -> io::Result<T> {
        self.check(path)?;
        super::with_runtime_lifetime(&self.lifetime, operation)
    }

    pub(crate) fn check(&self, path: &Path) -> io::Result<()> {
        self.lifetime.check()?;
        // A surviving handle does not acquire a different scope's authority.
        super::RUNTIME_LIFETIME.with(|scope| {
            if scope
                .borrow()
                .as_ref()
                .is_some_and(|caller| !self.lifetime.same_original(caller))
            {
                return Err(denied("Storage handle belongs to another original owner"));
            }
            Ok(())
        })?;
        if self.compromised.load(Ordering::Acquire) {
            return Err(denied("Storage handle identity was compromised"));
        }
        let identity = || {
            let held = self.resource.metadata()?;
            let observed = fs::symlink_metadata(&self.path)?;
            let kind_matches = match self.backend {
                StorageBackend::Sled => held.is_dir() && observed.is_dir(),
                StorageBackend::BerkeleyDb => held.is_file() && observed.is_file(),
            };
            if !kind_matches
                || observed.file_type().is_symlink()
                || (held.dev(), held.ino()) != (observed.dev(), observed.ino())
            {
                return Err(denied("Storage handle resource changed"));
            }
            Ok(())
        };
        if let Err(error) = identity() {
            self.compromised.store(true, Ordering::Release);
            return Err(error);
        }
        if self.lifetime.storage_path(path)? != self.path {
            return Err(denied("Storage handle path changed"));
        }
        self.lifetime.check()
    }
}
