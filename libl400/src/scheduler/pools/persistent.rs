//! Versioned pool configuration only, not job/history recovery or kernel state.
use super::*;
use serde::{Deserialize, Serialize};
use std::{
    cell::Cell,
    fs::{self, File, OpenOptions},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    path::Path,
};
const MAX_BYTES: u64 = 16 * 1024 * 1024;
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stored {
    version: u32,
    revision: u64,
    domain: Option<PathBuf>,
    pools: Vec<Pool>,
    routes: Vec<Route>,
    members: Vec<Membership>,
}
impl Stored {
    fn from_state(state: &State) -> Self {
        Self {
            version: 1,
            revision: state.revision,
            domain: state.domain.clone(),
            pools: state.pools.values().cloned().collect(),
            routes: state.routes.values().cloned().collect(),
            members: state.members.values().cloned().collect(),
        }
    }
    fn state(self) -> io::Result<State> {
        if self.version != 1 {
            return Err(invalid("Unsupported pool store version"));
        }
        let mut state = State {
            revision: self.revision,
            domain: self.domain,
            ..State::default()
        };
        for pool in self.pools {
            if state
                .pools
                .insert(pool.identity.name.clone(), pool)
                .is_some()
            {
                return Err(invalid("Duplicate persisted pool"));
            }
        }
        for route in self.routes {
            if state
                .routes
                .insert(route.binding.queue.clone(), route)
                .is_some()
            {
                return Err(invalid("Duplicate persisted pool route"));
            }
        }
        for member in self.members {
            if state.members.insert(member.job_number, member).is_some() {
                return Err(invalid("Duplicate persisted pool membership"));
            }
        }
        state.validate()?;
        Ok(state)
    }
}
// Byte-only counterparts of the existing file codec; no backend is opened.
pub(in crate::scheduler) fn decode(bytes: &[u8]) -> io::Result<State> {
    if bytes.len() as u64 > MAX_BYTES {
        return Err(invalid("Pool input capacity exceeded"));
    }
    serde_json::from_slice::<Stored>(bytes)
        .map_err(invalid)?
        .state()
}
pub(in crate::scheduler) fn encode(state: &State) -> io::Result<Vec<u8>> {
    state.validate()?;
    let bytes = serde_json::to_vec(&Stored::from_state(state)).map_err(invalid)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(invalid("Pool output capacity exceeded"));
    }
    Ok(bytes)
}

/// Single locked metadata store. No replay, reset or inferred release on open.
pub struct FileBackend {
    directory: PathBuf,
    _lock: File,
    state: State,
    poisoned: Cell<bool>,
}
impl FileBackend {
    pub fn open(directory: &Path) -> io::Result<Self> {
        let created = match fs::DirBuilder::new().mode(0o700).create(directory) {
            Ok(()) => true,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => false,
            Err(e) => return Err(e),
        };
        let metadata = fs::symlink_metadata(directory)?;
        if !metadata.is_dir()
            || metadata.uid() != unsafe { libc::geteuid() }
            || metadata.mode() & 0o077 != 0
        {
            return Err(invalid(
                "Pool store directory must be private and owned by service",
            ));
        }
        let lock = crate::service::lock_catalog_root(directory)?;
        let state = Self::read(directory, created)?;
        Ok(Self {
            directory: directory.into(),
            _lock: lock,
            state,
            poisoned: Cell::new(false),
        })
    }
    fn read(directory: &Path, allow_missing: bool) -> io::Result<State> {
        let file = match OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(directory.join("state.json"))
        {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound && allow_missing => {
                return Ok(State::default());
            }
            Err(e) => return Err(e),
        };
        let metadata = file.metadata()?;
        if !metadata.is_file()
            || metadata.nlink() != 1
            || metadata.uid() != unsafe { libc::geteuid() }
            || metadata.mode() & 0o077 != 0
            || metadata.len() > MAX_BYTES
        {
            return Err(invalid("Unsafe or oversized pool metadata"));
        }
        let bytes = crate::persistence::read_bounded(file, MAX_BYTES)?;
        serde_json::from_slice::<Stored>(&bytes)
            .map_err(invalid)?
            .state()
    }
    fn healthy(&self) -> io::Result<()> {
        if self.poisoned.get() {
            return Err(invalid(
                "Pool store uncertain/changed; inspection required, no retry",
            ));
        }
        Ok(())
    }
}
impl Backend for FileBackend {
    fn load(&self) -> io::Result<State> {
        self.healthy()?;
        match Self::read(
            &self.directory,
            self.state.revision == 0 && self.state.domain.is_none(),
        ) {
            Ok(current) if current == self.state => Ok(current),
            Ok(_) => {
                self.poisoned.set(true);
                Err(invalid(
                    "Pool metadata changed outside its owner; no adoption",
                ))
            }
            Err(e) => {
                self.poisoned.set(true);
                Err(e)
            }
        }
    }
    fn compare_exchange(&mut self, expected_revision: u64, next: State) -> io::Result<()> {
        let current = self.load()?;
        if current.revision != expected_revision {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "Pool metadata revision changed",
            ));
        }
        next.validate()?;
        if expected_revision.checked_add(1) != Some(next.revision)
            || (current.domain.is_some() && current.domain != next.domain)
        {
            return Err(invalid("Invalid persisted pool domain/revision transition"));
        }
        let bytes = serde_json::to_vec(&Stored::from_state(&next)).map_err(invalid)?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(invalid("Pool state exceeds16MiB"));
        }
        if let Err(e) =
            crate::persistence::atomic_write(&self.directory.join("state.json"), &bytes, 0o600)
        {
            self.poisoned.set(true);
            return Err(io::Error::new(
                e.kind(),
                format!("Pool commit outcome uncertain; access stopped: {e}"),
            ));
        }
        self.state = next;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
