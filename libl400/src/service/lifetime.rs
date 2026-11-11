//! Original runtime ownership. Configuration and historical observations cannot
//! mint a lease. A lease retains the original lock, not permission to retire.
use std::{
    fs::{self, File, OpenOptions},
    io,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

fn denied(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, message)
}

struct Original {
    root: PathBuf,
    directory: File,
    lock: File,
    open: AtomicBool,
}

/// The sole producer, acquired at the actual Service root-lock boundary.
/// Deliberately neither Clone nor serializable.
pub(super) struct Owner {
    original: Arc<Original>,
}

/// Last field of its consumer, so that consumer state dies before the lock.
#[derive(Clone)]
pub(super) struct Lease {
    original: Arc<Original>,
}

impl Owner {
    pub(super) fn acquire(root: &Path) -> io::Result<Self> {
        let directory = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open(root)?;
        let lock = super::lock_catalog_root(root)?;
        let owner = Self {
            original: Arc::new(Original {
                root: root.into(),
                directory,
                lock,
                open: AtomicBool::new(true),
            }),
        };
        owner.lease()?;
        Ok(owner)
    }

    pub(super) fn lease(&self) -> io::Result<Lease> {
        let lease = Lease {
            original: self.original.clone(),
        };
        lease.check()?;
        Ok(lease)
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        // Never wait for callbacks, re-open admission or unlink a lock here.
        self.original.open.store(false, Ordering::Release);
    }
}

impl Lease {
    fn identity(&self) -> io::Result<()> {
        let root = self.original.directory.metadata()?;
        let current = fs::symlink_metadata(&self.original.root)?;
        if !current.is_dir()
            || current.file_type().is_symlink()
            || (current.dev(), current.ino(), current.uid()) != (root.dev(), root.ino(), root.uid())
            || current.uid() != unsafe { libc::geteuid() }
            || current.mode() & 0o022 != 0
        {
            return Err(denied("Original lifetime root changed"));
        }
        let lock = self.original.lock.metadata()?;
        let current = fs::symlink_metadata(self.original.root.join(".runtime.lock"))?;
        if !current.is_file()
            || current.file_type().is_symlink()
            || (current.dev(), current.ino(), current.uid()) != (lock.dev(), lock.ino(), lock.uid())
            || current.nlink() != 1
            || lock.nlink() != 1
            || current.mode() & 0o077 != 0
            || current.uid() != root.uid()
        {
            return Err(denied("Original lifetime lock changed"));
        }
        Ok(())
    }

    pub(super) fn check(&self) -> io::Result<()> {
        if !self.original.open.load(Ordering::Acquire) {
            return Err(denied("Original lifetime owner closed"));
        }
        if let Err(error) = self.identity() {
            // Restoring a pathname later must not revive a compromised owner.
            self.original.open.store(false, Ordering::Release);
            return Err(error);
        }
        if !self.original.open.load(Ordering::Acquire) {
            return Err(denied("Original lifetime owner closed"));
        }
        if crate::cancellation::requested() {
            // Per-job cancellation does not revoke the global owner.
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Lifetime operation cancelled",
            ));
        }
        Ok(())
    }

    pub(super) fn check_root(&self, root: &Path) -> io::Result<()> {
        self.check()?;
        if root != self.original.root {
            return Err(denied("Toolchain caller belongs to another lifetime root"));
        }
        Ok(())
    }
}
