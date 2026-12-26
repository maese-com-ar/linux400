//! Finite sled facade. No raw references, Deref, callbacks or importable authority.
use super::{lifetime_error, runtime_lifetime};
use crate::service::lifetime::Lease;
use sled::{IVec, Result};
use std::{
    fs::{self, File},
    os::unix::fs::MetadataExt,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

/// The same owner is held by the cache and every derived database/tree/iterator.
/// Backend and directory die before the genuine Lease, including during unwind.
pub(super) struct Backend {
    pub(super) db: sled::Db,
    pub(super) directory: Option<File>,
    pub(super) path: PathBuf,
    compromised: AtomicBool,
    pub(super) lifetime: Option<Lease>,
}
impl Backend {
    pub(super) fn new(
        db: sled::Db,
        directory: Option<File>,
        path: PathBuf,
        lifetime: Option<Lease>,
    ) -> Self {
        Self {
            db,
            directory,
            path,
            compromised: AtomicBool::new(false),
            lifetime,
        }
    }
    pub(super) fn check(&self) -> Result<()> {
        let Some(original) = &self.lifetime else {
            return super::ResourceLease::require_standalone_scope().map_err(lifetime_error);
        };
        original.check().map_err(lifetime_error)?;
        if runtime_lifetime().is_some_and(|caller| !original.same_original(&caller)) {
            return Err(lifetime_error(
                "Sled handle belongs to another original owner",
            ));
        }
        if self.compromised.load(Ordering::Acquire) {
            return Err(lifetime_error(
                "Sled handle directory identity was compromised",
            ));
        }
        let identity = || -> std::io::Result<()> {
            // Final inode equality alone misses replaced ancestors leading to an
            // original directory moved outside the root. No path-derived authority.
            if original.storage_path(&self.path)? != self.path {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "Bound sled path changed",
                ));
            }
            let held = self
                .directory
                .as_ref()
                .ok_or_else(|| {
                    std::io::Error::new(
                        std::io::ErrorKind::PermissionDenied,
                        "Bound sled directory missing",
                    )
                })?
                .metadata()?;
            let observed = fs::symlink_metadata(&self.path)?;
            if !held.is_dir()
                || !observed.is_dir()
                || observed.file_type().is_symlink()
                || (held.dev(), held.ino()) != (observed.dev(), observed.ino())
            {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "Bound sled directory changed",
                ));
            }
            Ok(())
        };
        if let Err(error) = identity() {
            // Per-job cancellation is not permanent revocation of shared state.
            if error.kind() != std::io::ErrorKind::Interrupted {
                self.compromised.store(true, Ordering::Release);
            }
            return Err(lifetime_error(error));
        }
        original.check().map_err(lifetime_error)
    }
    fn checked<T>(&self, operation: impl FnOnce() -> Result<T>) -> Result<T> {
        self.check()?;
        let value = operation()?;
        self.check().map_err(|error| {
            lifetime_error(format!(
                "Sled operation completed; final validation failed; no rollback or replay: {error}"
            ))
        })?;
        Ok(value)
    }
}

/// Clone retains real ownership, not permission to bypass current validation.
#[derive(Clone)]
pub struct SledDb {
    pub(super) owner: Arc<Backend>,
}
impl SledDb {
    pub fn open_tree(&self, name: impl AsRef<[u8]>) -> Result<SledTree> {
        let tree = self.owner.checked(|| self.owner.db.open_tree(name))?;
        Ok(SledTree {
            tree,
            owner: self.owner.clone(),
        })
    }
    pub fn get(&self, key: impl AsRef<[u8]>) -> Result<Option<IVec>> {
        self.owner.checked(|| self.owner.db.get(key))
    }
    pub fn insert(&self, key: impl AsRef<[u8]>, value: impl Into<IVec>) -> Result<Option<IVec>> {
        self.owner.checked(|| self.owner.db.insert(key, value))
    }
    pub fn remove(&self, key: impl AsRef<[u8]>) -> Result<Option<IVec>> {
        self.owner.checked(|| self.owner.db.remove(key))
    }
    pub fn flush(&self) -> Result<usize> {
        self.owner.checked(|| self.owner.db.flush())
    }
    pub fn generate_id(&self) -> Result<u64> {
        self.owner.checked(|| self.owner.db.generate_id())
    }
    pub fn tree_names(&self) -> Result<Vec<IVec>> {
        self.owner.checked(|| Ok(self.owner.db.tree_names()))
    }
    pub fn len(&self) -> Result<usize> {
        self.owner.checked(|| Ok(self.owner.db.len()))
    }
    pub fn is_empty(&self) -> Result<bool> {
        self.owner.checked(|| Ok(self.owner.db.is_empty()))
    }
}

/// A returned tree cannot outlive its backend's original authority ownership.
#[derive(Clone)]
pub struct SledTree {
    tree: sled::Tree,
    owner: Arc<Backend>,
}
impl SledTree {
    pub fn get(&self, key: impl AsRef<[u8]>) -> Result<Option<IVec>> {
        self.owner.checked(|| self.tree.get(key))
    }
    pub fn insert(&self, key: impl AsRef<[u8]>, value: impl Into<IVec>) -> Result<Option<IVec>> {
        self.owner.checked(|| self.tree.insert(key, value))
    }
    pub fn remove(&self, key: impl AsRef<[u8]>) -> Result<Option<IVec>> {
        self.owner.checked(|| self.tree.remove(key))
    }
    pub fn clear(&self) -> Result<()> {
        self.owner.checked(|| self.tree.clear())
    }
    pub fn first(&self) -> Result<Option<(IVec, IVec)>> {
        self.owner.checked(|| self.tree.first())
    }
    pub fn len(&self) -> Result<usize> {
        self.owner.checked(|| Ok(self.tree.len()))
    }
    pub fn is_empty(&self) -> Result<bool> {
        self.owner.checked(|| Ok(self.tree.is_empty()))
    }
    pub fn compare_and_swap<K, OV, NV>(
        &self,
        key: K,
        old: Option<OV>,
        new: Option<NV>,
    ) -> Result<std::result::Result<(), sled::CompareAndSwapError>>
    where
        K: AsRef<[u8]>,
        OV: AsRef<[u8]>,
        NV: Into<IVec>,
    {
        self.owner
            .checked(|| self.tree.compare_and_swap(key, old, new))
    }
    pub fn iter(&self) -> SledIter {
        SledIter::new(self.owner.clone(), || self.tree.iter())
    }
    pub fn scan_prefix(&self, prefix: impl AsRef<[u8]>) -> SledIter {
        SledIter::new(self.owner.clone(), || self.tree.scan_prefix(prefix))
    }
}

/// Error is an explicit row, never a false EOF. No exact-size backend bypass.
pub struct SledIter {
    inner: Option<sled::Iter>,
    pending_error: Option<sled::Error>,
    done: bool,
    owner: Arc<Backend>,
}
impl SledIter {
    fn new(owner: Arc<Backend>, make: impl FnOnce() -> sled::Iter) -> Self {
        match owner.check() {
            Ok(()) => Self {
                inner: Some(make()),
                pending_error: None,
                done: false,
                owner,
            },
            Err(error) => Self {
                inner: None,
                pending_error: Some(error),
                done: false,
                owner,
            },
        }
    }
    fn step(&mut self, backward: bool) -> Option<Result<(IVec, IVec)>> {
        if self.done {
            return None;
        }
        if let Some(error) = self.pending_error.take() {
            self.done = true;
            return Some(Err(error));
        }
        let result = self.owner.check().and_then(|()| {
            let inner = self
                .inner
                .as_mut()
                .expect("live iterator owns backend iterator");
            let row = if backward {
                inner.next_back()
            } else {
                inner.next()
            };
            self.owner.checked(|| row.transpose())
        });
        match result {
            Ok(Some(row)) => Some(Ok(row)),
            Ok(None) => {
                self.done = true;
                self.inner.take();
                None
            }
            Err(error) => {
                self.done = true;
                self.inner.take();
                Some(Err(error))
            }
        }
    }
}
impl Iterator for SledIter {
    type Item = Result<(IVec, IVec)>;
    fn next(&mut self) -> Option<Self::Item> {
        self.step(false)
    }
}
impl DoubleEndedIterator for SledIter {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.step(true)
    }
}
impl std::iter::FusedIterator for SledIter {}
