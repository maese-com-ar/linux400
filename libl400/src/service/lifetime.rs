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
pub(crate) struct Lease {
    original: Arc<Original>,
    #[cfg(test)]
    _fixture_owner: Option<Arc<Owner>>,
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
            #[cfg(test)]
            _fixture_owner: None,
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
    pub(crate) fn same_original(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.original, &other.original)
    }

    pub(crate) fn storage_path(&self, path: &Path) -> io::Result<PathBuf> {
        self.check()?;
        let canonical = match fs::canonicalize(path) {
            Ok(path) => path,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let parent = path
                    .parent()
                    .ok_or_else(|| denied("Storage parent required"))?;
                let name = path
                    .file_name()
                    .ok_or_else(|| denied("Storage name required"))?;
                fs::canonicalize(parent)?.join(name)
            }
            Err(error) => return Err(error),
        };
        if !canonical.starts_with(&self.original.root) || canonical == self.original.root {
            return Err(denied("Storage belongs to another lifetime root"));
        }
        Ok(canonical)
    }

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

    pub(crate) fn check(&self) -> io::Result<()> {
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

// Compatibility for old isolated fixtures only. Always acquires a real owner
// and OS lock, and holds that owner for the fixture lease. This is unavailable
// in production; new contract tests use Service-issued leases instead.
#[cfg(test)]
pub(super) fn fixture_lease(root: &Path) -> io::Result<Lease> {
    use std::{
        collections::HashMap,
        sync::{Mutex, OnceLock, Weak},
    };
    static FIXTURES: OnceLock<Mutex<HashMap<PathBuf, Weak<Owner>>>> = OnceLock::new();
    let mut fixtures = FIXTURES
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .map_err(|_| denied("Fixture owner registry poisoned"))?;
    let owner = match fixtures.get(root).and_then(Weak::upgrade) {
        Some(owner) => owner,
        None => {
            let owner = Arc::new(Owner::acquire(root)?);
            fixtures.insert(root.into(), Arc::downgrade(&owner));
            owner
        }
    };
    let mut lease = owner.lease()?;
    lease._fixture_owner = Some(owner);
    Ok(lease)
}
