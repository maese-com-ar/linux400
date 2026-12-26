//! Original runtime ownership. Configuration and historical observations cannot
//! mint a lease. A lease retains the original lock, not permission to retire.
use std::{
    fs::{self, File, OpenOptions},
    io,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, OnceLock, Weak,
        atomic::{AtomicBool, Ordering},
    },
};

fn denied(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, message)
}

struct CatalogOrigins {
    text_gate: Mutex<()>,
    publications: Mutex<super::filesystem::PublicationRegistry>,
    pending: File,
    audit: File,
}

struct Original {
    root: PathBuf,
    directory: File,
    catalog: OnceLock<CatalogOrigins>,
    lock: File,
    open: AtomicBool,
    require_command_catalog: AtomicBool,
    selections: Mutex<Vec<Weak<Mutex<Vec<String>>>>>,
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

/// Non-owning identity only. It cannot be upgraded into authority and does not
/// keep descriptors/root locks alive. A live Lease must be checked separately.
pub(crate) struct WeakOriginal {
    original: Weak<Original>,
}
impl WeakOriginal {
    pub(crate) fn matches(&self, lease: &Lease) -> bool {
        self.original.ptr_eq(&Arc::downgrade(&lease.original))
    }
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
                catalog: OnceLock::new(),
                open: AtomicBool::new(true),
                require_command_catalog: AtomicBool::new(false),
                selections: Mutex::new(Vec::new()),
            }),
        };
        owner.lease()?;
        Ok(owner)
    }

    // Only the original service can opt in, before starting workers. Leases
    // for interactive jobs, native calls and scheduled work share this bit.
    pub(super) fn require_command_catalog(&self) {
        self.original
            .require_command_catalog
            .store(true, Ordering::Release);
    }

    /// Bound exactly once by real Service::bind after RetainOnly admission.
    pub(super) fn bind_catalog_origins(&self) -> io::Result<()> {
        self.lease()?.check()?;
        let open = |name| {
            OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
                .open(self.original.root.join(name))
        };
        let origins = CatalogOrigins {
            text_gate: Mutex::new(()),
            publications: Mutex::new(Default::default()),
            pending: open(".catalog-pending")?,
            audit: open(".catalog-audit")?,
        };
        self.original
            .catalog
            .set(origins)
            .map_err(|_| denied("Original catalog already bound"))?;
        self.lease()?.check_catalog_origins()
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

/// Non-owning service registry. A closed session cannot retain a library by
/// leaving a history record or its job directory behind.
pub(super) struct LibraryUse(Arc<Mutex<Vec<String>>>);

impl LibraryUse {
    pub(super) fn update(&self, context: &crate::context::ExecutionContext) {
        let mut selected = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        selected.clone_from(&context.library_list);
        selected.push(context.current_library.clone());
    }
}

impl Lease {
    pub(super) fn register_libraries(
        &self,
        context: &crate::context::ExecutionContext,
    ) -> io::Result<LibraryUse> {
        let selection = LibraryUse(Arc::default());
        selection.update(context);
        let mut registry = self
            .original
            .selections
            .lock()
            .map_err(|_| denied("Job library registry unavailable"))?;
        registry.retain(|selection| selection.strong_count() != 0);
        registry.push(Arc::downgrade(&selection.0));
        Ok(selection)
    }

    /// The caller holds the catalog write guard. Changes to a job's library
    /// context require catalog access and finish publishing under that guard.
    pub(super) fn library_in_use(&self, library: &str) -> io::Result<bool> {
        self.check()?;
        let registry = self
            .original
            .selections
            .lock()
            .map_err(|_| denied("Job library registry unavailable"))?;
        for selection in registry.iter().filter_map(Weak::upgrade) {
            let names = selection
                .try_lock()
                .map_err(|_| denied("Library context unavailable"))?;
            if names.iter().any(|s| s.eq_ignore_ascii_case(library)) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub(super) fn requires_command_catalog(&self) -> bool {
        self.original
            .require_command_catalog
            .load(Ordering::Acquire)
    }

    pub(crate) fn downgrade(&self) -> WeakOriginal {
        WeakOriginal {
            original: Arc::downgrade(&self.original),
        }
    }
    pub(super) fn check_catalog_origins(&self) -> io::Result<()> {
        self.check()?;
        let origins = self
            .original
            .catalog
            .get()
            .ok_or_else(|| denied("Original catalog not bound by Service"))?;
        for (name, held) in [
            (".catalog-pending", &origins.pending),
            (".catalog-audit", &origins.audit),
        ] {
            let identity = || {
                let original = held.metadata()?;
                let current = fs::symlink_metadata(self.original.root.join(name))?;
                if !current.is_dir()
                    || current.file_type().is_symlink()
                    || (original.dev(), original.ino(), original.uid())
                        != (current.dev(), current.ino(), current.uid())
                    || current.uid() != unsafe { libc::geteuid() }
                    || current.mode() & 0o077 != 0
                {
                    return Err(denied("Original catalog directory changed"));
                }
                Ok(())
            };
            if let Err(error) = identity() {
                self.original.open.store(false, Ordering::Release);
                return Err(error);
            }
        }
        self.check()
    }

    /// Descriptor observations only, never an importable ownership capability.
    pub(super) fn recorded_catalog_identity(&self) -> io::Result<[(u64, u64); 4]> {
        self.check_catalog_origins()?;
        let catalog = self
            .original
            .catalog
            .get()
            .ok_or_else(|| denied("Original catalog not bound"))?;
        let mut result = [(0, 0); 4];
        for (slot, file) in result.iter_mut().zip([
            &self.original.directory,
            &self.original.lock,
            &catalog.pending,
            &catalog.audit,
        ]) {
            let m = file.metadata()?;
            *slot = (m.dev(), m.ino());
        }
        self.check_catalog_origins()?;
        Ok(result)
    }

    pub(super) fn original_catalog_publications(
        &self,
    ) -> io::Result<&Mutex<super::filesystem::PublicationRegistry>> {
        self.check_catalog_origins()?;
        Ok(&self
            .original
            .catalog
            .get()
            .ok_or_else(|| denied("Original catalog not bound"))?
            .publications)
    }

    pub(super) fn original_catalog_text_gate(&self) -> io::Result<&Mutex<()>> {
        self.check_catalog_origins()?;
        Ok(&self
            .original
            .catalog
            .get()
            .ok_or_else(|| denied("Original catalog not bound"))?
            .text_gate)
    }

    pub(super) fn original_catalog_directory(&self, audit: bool) -> io::Result<&File> {
        self.check_catalog_origins()?;
        let catalog = self
            .original
            .catalog
            .get()
            .ok_or_else(|| denied("Original catalog not bound"))?;
        Ok(if audit {
            &catalog.audit
        } else {
            &catalog.pending
        })
    }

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

    pub(super) fn root_directory(&self) -> io::Result<&File> {
        self.check()?;
        Ok(&self.original.directory)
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
