//! Issued storage capabilities, never reconstructed from persisted paths.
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
    directory: File,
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
    pub(crate) fn bind(self) -> io::Result<ResourceLease> {
        self.lifetime.check()?;
        let directory = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open(&self.path)?;
        let bound = ResourceLease {
            directory,
            path: self.path,
            compromised: AtomicBool::new(false),
            lifetime: self.lifetime,
        };
        bound.check(&bound.path)?;
        Ok(bound)
    }
}

impl ResourceLease {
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
        if self.lifetime.storage_path(path)? != self.path {
            return Err(denied("Storage handle path changed"));
        }
        let identity = || {
            let held = self.directory.metadata()?;
            let observed = fs::symlink_metadata(&self.path)?;
            if !observed.is_dir()
                || observed.file_type().is_symlink()
                || (held.dev(), held.ino()) != (observed.dev(), observed.ino())
            {
                return Err(denied("Storage handle directory changed"));
            }
            Ok(())
        };
        if let Err(error) = identity() {
            self.compromised.store(true, Ordering::Release);
            return Err(error);
        }
        self.lifetime.check()
    }
}
