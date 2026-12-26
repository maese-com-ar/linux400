//! A standalone Berkeley DB handle owns its page cache. Two independent
//! caches can miss each other's commits, even after DB->sync. Serialize
//! opens and share one tree per inode, only within the original lifetime.
use super::*;
use crate::service::lifetime::Lease;
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::sync::{Arc, Mutex, OnceLock, Weak};

type Key = (u64, u64);
type Registry = HashMap<Key, Weak<Owner>>;

pub(super) struct Owner {
    // Close the tree while still holding both locks. Weak registry entries
    // cannot extend the life of a database or of its original Service.
    pub(super) tree: Mutex<Tree>,
    _file: File,
    writable: bool,
    lifetime: Option<Lease>,
}

impl Owner {
    fn compatible(&self, caller: &Option<Lease>, writable: bool) -> bool {
        self.writable == writable
            && match (&self.lifetime, caller) {
                (None, None) => true,
                (Some(original), Some(caller)) => original.same_original(caller),
                _ => false,
            }
    }
}

fn pin(path: &Path) -> Result<(File, Key, bool), BdbError> {
    let mut opts = OpenOptions::new();
    opts.read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    let (file, writable) = match opts.write(true).open(path) {
        Ok(file) => (file, true),
        Err(e) if matches!(e.raw_os_error(), Some(libc::EACCES | libc::EROFS)) => {
            (opts.write(false).open(path)?, false)
        }
        Err(e) => return Err(e.into()),
    };
    let stat = file.metadata()?;
    if !stat.is_file() {
        return Err(BdbError::InvalidPath);
    }
    Ok((file, (stat.dev(), stat.ino()), writable))
}

fn open_tree(path: &CString, create: bool) -> Result<Tree, BdbError> {
    let mut raw = ptr::null_mut();
    check(unsafe { l400_bdb_open(path.as_ptr(), create.into(), &mut raw) })?;
    Ok(Tree { raw })
}

impl BdbHandle {
    pub fn open(path: &Path, create: bool) -> Result<Self, BdbError> {
        static LIVE: OnceLock<Mutex<Registry>> = OnceLock::new();
        let lifetime = crate::storage::runtime_lifetime();
        let path = match &lifetime {
            Some(lease) => lease.storage_path(path)?,
            None => path.to_owned(),
        };
        let name = CString::new(path.as_os_str().as_bytes()).map_err(|_| BdbError::InvalidPath)?;
        let mut live = LIVE
            .get_or_init(Default::default)
            .lock()
            .map_err(|_| BdbError::Poisoned)?;
        live.retain(|_, v| v.strong_count() != 0);
        if let Some(lease) = &lifetime {
            lease.check()?;
        }
        // Creation uses DB_EXCL. Never pass DB_CREATE for existing objects,
        // including a concurrent open or the read-only path.
        let created = create.then(|| open_tree(&name, true)).transpose()?;
        let (file, key, writable) = pin(&path)?;
        if let Some(owner) = live.get(&key).and_then(Weak::upgrade) {
            if create || !owner.compatible(&lifetime, writable) {
                return Err(BdbError::Owner);
            }
            return Ok(Self(owner));
        }
        // A different Linux/400 process must fail before loading private
        // pages. Open existing files via the locked inode, not a new lookup.
        file.try_lock().map_err(|e| match e {
            std::fs::TryLockError::WouldBlock => BdbError::Owner,
            std::fs::TryLockError::Error(e) => e.into(),
        })?;
        let tree = match created {
            Some(tree) => tree,
            None => {
                let fd = CString::new(format!("/proc/self/fd/{}", file.as_raw_fd())).unwrap();
                open_tree(&fd, false)?
            }
        };
        check(unsafe { l400_bdb_matches(tree.raw, file.as_raw_fd()) })?;
        if let Some(lease) = &lifetime {
            lease.check()?;
        }
        let owner = Arc::new(Owner {
            tree: Mutex::new(tree),
            _file: file,
            writable,
            lifetime,
        });
        live.insert(key, Arc::downgrade(&owner));
        Ok(Self(owner))
    }
}
