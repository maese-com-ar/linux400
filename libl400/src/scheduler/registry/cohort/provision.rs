//! Durable **candidate package** provisioning, not installed scheduler activation.
//! Three immutable canonical documents become visible through one selector. No
//! journal, migration/recovery, process observation, rollback or replay exists.
use super::capture::{Archive, Capture, Inventory};
use super::{Candidate, Directory, Input};
use crate::scheduler::registry::{Registry, unique};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::{
        fd::AsRawFd,
        unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
};
const KIND: &str = "L400_COHORT17_CANDIDATE";
const MAX_DOCUMENT: u64 = 16 * 1024 * 1024;
const MAX_MANIFEST: u64 = 64 * 1024;
const FILES: [&str; 4] = [
    "manifest.json",
    "scheduler.json",
    "sessions.json",
    "pools.json",
];
fn invalid(message: impl ToString) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_string())
}
fn hash(bytes: &[u8]) -> String {
    crate::spool::digest(bytes)
}
fn digest(value: &str) -> io::Result<()> {
    if value.len() != 64
        || !value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(invalid("Canonical SHA256 required"));
    }
    Ok(())
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Digests {
    scheduler: String,
    sessions: String,
    pools: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    catalog: Option<String>,
}
impl Digests {
    fn validate(&self) -> io::Result<()> {
        digest(&self.scheduler)?;
        digest(&self.sessions)?;
        digest(&self.pools)
            .and_then(|()| self.catalog.as_deref().map(digest).transpose().map(|_| ()))
    }
    fn of(candidate: &Candidate) -> Self {
        Self {
            scheduler: hash(candidate.scheduler.as_bytes()),
            sessions: hash(candidate.sessions.as_bytes()),
            pools: hash(candidate.pools.as_bytes()),
            catalog: candidate.catalog.as_deref().map(|s| hash(s.as_bytes())),
        }
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: u32,
    kind: String,
    directory: Directory,
    input_sha256: Digests,
    output_sha256: Digests,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source: Option<Inventory>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    pub revision: u64,
    pub generation: String,
}
impl Choice {
    fn validate(&self) -> io::Result<()> {
        if self.revision == 0 {
            return Err(invalid("Positive selection revision required"));
        }
        digest(&self.generation)
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Selector {
    version: u32,
    kind: String,
    choice: Choice,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Marker {
    version: u32,
    kind: String,
}

/// Fully validated canonical data. This is never Approval, provenance, authority
/// or evidence that the source runtime was physically cold.
pub struct Prepared {
    candidate: Candidate,
    manifest: Vec<u8>,
    generation: String,
    source: Option<Capture>,
}
impl Prepared {
    pub fn from_input(input: Input) -> io::Result<Self> {
        let candidate = Candidate::convert(input)?;
        Self::prepare(candidate, None)
    }
    pub fn from_capture(source: Capture) -> io::Result<Self> {
        source.revalidate()?;
        let candidate = source.candidate.clone();
        Self::prepare(candidate, Some(source))
    }
    fn prepare(candidate: Candidate, source: Option<Capture>) -> io::Result<Self> {
        if let Some(s) = &source {
            s.archive.validate(&candidate)?;
        }
        let manifest = Manifest {
            version: if source.is_some() {
                3
            } else {
                candidate.candidate_version
            },
            kind: KIND.into(),
            directory: candidate.directory.clone(),
            input_sha256: Digests {
                scheduler: candidate.input_sha256.scheduler.clone(),
                sessions: candidate.input_sha256.sessions.clone(),
                pools: candidate.input_sha256.pools.clone(),
                catalog: candidate.input_sha256.catalog.clone(),
            },
            output_sha256: Digests::of(&candidate),
            source: source.as_ref().map(|s| s.archive.inventory.clone()),
        };
        let bytes = serde_json::to_vec(&manifest).map_err(invalid)?;
        if bytes.len() as u64 > MAX_MANIFEST {
            return Err(invalid("Cohort manifest capacity exceeded"));
        }
        Ok(Self {
            candidate,
            generation: hash(&bytes),
            manifest: bytes,
            source,
        })
    }
    pub fn generation(&self) -> &str {
        &self.generation
    }
    pub fn candidate(&self) -> &Candidate {
        &self.candidate
    }
    pub fn check_destination(&self, path: &Path) -> io::Result<()> {
        if let Some(source) = &self.source
            && (!path.is_absolute()
                || path.components().any(|c| {
                    !matches!(
                        c,
                        std::path::Component::RootDir | std::path::Component::Normal(_)
                    )
                })
                || path.starts_with(&source.archive.inventory.root))
        {
            return Err(invalid(
                "Absolute normalized artifact destination outside captured source required",
            ));
        }
        Ok(())
    }
}
/// Coherent data consumer; it cannot open a Scheduler or adopt a job/session.
pub struct Selected {
    pub choice: Choice,
    candidate: Candidate,
    registry: Registry,
    source: Option<Inventory>,
}
impl Selected {
    pub fn candidate(&self) -> &Candidate {
        &self.candidate
    }
    pub fn registry(&self) -> &Registry {
        &self.registry
    }
    pub fn source(&self) -> Option<&Inventory> {
        self.source.as_ref()
    }
}

/// Single-owner private artifact container. Only newly created package roots or
/// existing roots bearing this exact marker are accepted. No installed paths,
/// L400_ROOT/environment defaults, permissions changes or automatic activation.
pub struct Store {
    root: PathBuf,
    directory: File,
    lock: File,
    stamp: (u64, u64),
    current: Option<Choice>,
    poisoned: bool,
}
fn private_directory(path: &Path) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(path)?;
    let m = file.metadata()?;
    if !m.is_dir() || m.uid() != unsafe { libc::geteuid() } || m.mode() & 0o7077 != 0 {
        return Err(invalid("Private owned candidate directory required"));
    }
    Ok(file)
}
fn package_entries(root: &Path) -> io::Result<()> {
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name
            .to_str()
            .ok_or_else(|| invalid("Invalid candidate entry name"))?;
        if ["package.json", ".cohort.lock", "selected.json"].contains(&name) {
            if !entry.file_type()?.is_file() {
                return Err(invalid("Candidate metadata alias/type invalid"));
            }
        } else {
            digest(name)?;
            if !entry.file_type()?.is_dir() {
                return Err(invalid("Candidate generation alias/type invalid"));
            }
        }
    }
    Ok(())
}
fn read(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    let f = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(path)?;
    let m = f.metadata()?;
    if !m.is_file()
        || m.nlink() != 1
        || m.uid() != unsafe { libc::geteuid() }
        || m.mode() & 0o7077 != 0
        || m.len() > limit
    {
        return Err(invalid("Unsafe or oversized candidate file"));
    }
    crate::persistence::read_bounded(f, limit)
}
fn decode<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> io::Result<T> {
    unique::document(bytes)?;
    serde_json::from_slice(bytes).map_err(invalid)
}
fn create_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(path)?;
    f.write_all(bytes)?;
    f.sync_all()
}
impl Store {
    /// Creates a new empty artifact container only; existing directories are not
    /// adopted. Validate Prepared first when provisioning a complete package.
    pub fn create(root: &Path) -> io::Result<Self> {
        fs::DirBuilder::new().mode(0o700).create(root)?;
        let directory = private_directory(root)?;
        create_file(
            &root.join("package.json"),
            &serde_json::to_vec(&Marker {
                version: 1,
                kind: KIND.into(),
            })
            .map_err(invalid)?,
        )?;
        directory.sync_all()?;
        // Persist the newly created directory entry before claiming success.
        let parent = root
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        File::open(parent)?.sync_all()?;
        Self::open(root)
    }
    pub fn open(root: &Path) -> io::Result<Self> {
        let directory = private_directory(root)?;
        let marker: Marker = decode(&read(&root.join("package.json"), MAX_MANIFEST)?)?;
        if marker.version != 1 || marker.kind != KIND {
            return Err(invalid("Not a cohort17 candidate package"));
        }
        package_entries(root)?;
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
            .open(root.join(".cohort.lock"))?;
        let lm = lock.metadata()?;
        if !lm.is_file()
            || lm.nlink() != 1
            || lm.uid() != unsafe { libc::geteuid() }
            || lm.mode() & 0o7077 != 0
        {
            return Err(invalid("Unsafe candidate lock"));
        }
        if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
            return Err(io::Error::last_os_error());
        }
        let m = directory.metadata()?;
        let stamp = (m.dev(), m.ino());
        let mut store = Self {
            root: root.into(),
            directory,
            lock,
            stamp,
            current: None,
            poisoned: false,
        };
        store.check_root()?;
        store.current = store.read_choice()?;
        if let Some(choice) = &store.current {
            store.read_generation(choice)?;
        }
        Ok(store)
    }
    fn check_root(&self) -> io::Result<()> {
        if self.poisoned {
            return Err(invalid(
                "Candidate package outcome uncertain; no retry/adoption/replay",
            ));
        }
        let current = private_directory(&self.root)?.metadata()?;
        if (current.dev(), current.ino()) != self.stamp {
            return Err(invalid("Candidate package root changed"));
        }
        package_entries(&self.root)?;
        let lm = fs::symlink_metadata(self.root.join(".cohort.lock"))?;
        let held = self.lock.metadata()?;
        if (lm.dev(), lm.ino(), lm.nlink()) != (held.dev(), held.ino(), 1) {
            return Err(invalid("Candidate lock changed"));
        }
        let marker: Marker = decode(&read(&self.root.join("package.json"), MAX_MANIFEST)?)?;
        if marker.version != 1 || marker.kind != KIND {
            return Err(invalid("Candidate marker changed"));
        }
        Ok(())
    }
    fn read_choice(&self) -> io::Result<Option<Choice>> {
        let bytes = match read(&self.root.join("selected.json"), MAX_MANIFEST) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let s: Selector = decode(&bytes)?;
        if s.version != 1 || s.kind != KIND {
            return Err(invalid("Unsupported candidate selector"));
        }
        s.choice.validate()?;
        Ok(Some(s.choice))
    }
    fn healthy(&mut self) -> io::Result<()> {
        let result = (|| {
            self.check_root()?;
            if self.read_choice()? != self.current {
                return Err(invalid(
                    "Candidate selector changed outside owner; no adoption",
                ));
            }
            Ok(())
        })();
        if result.is_err() {
            self.poisoned = true;
        }
        result
    }
    pub fn choice(&mut self) -> io::Result<Option<Choice>> {
        self.healthy()?;
        Ok(self.current.clone())
    }
    fn read_generation(&self, choice: &Choice) -> io::Result<Selected> {
        choice.validate()?;
        let path = self.root.join(&choice.generation);
        private_directory(&path)?;
        let bytes = read(&path.join("manifest.json"), MAX_MANIFEST)?;
        if hash(&bytes) != choice.generation {
            return Err(invalid("Candidate generation manifest digest differs"));
        }
        let manifest: Manifest = decode(&bytes)?;
        let has_catalog = manifest.output_sha256.catalog.is_some();
        if manifest.kind != KIND
            || !matches!(manifest.version, 1..=3)
            || (manifest.version >= 2) != has_catalog
            || manifest.input_sha256.catalog.is_some() != has_catalog
            || (manifest.version == 3) != manifest.source.is_some()
        {
            return Err(invalid("Unsupported candidate manifest/catalog scope"));
        }
        let mut names = fs::read_dir(&path)?
            .map(|e| e.map(|e| e.file_name()))
            .collect::<io::Result<Vec<_>>>()?;
        names.sort();
        let mut expected = FILES.map(std::ffi::OsString::from).to_vec();
        if has_catalog {
            expected.push("catalog.json".into());
        }
        if manifest.source.is_some() {
            expected.push("source-blobs".into());
        }
        expected.sort();
        if names != expected {
            return Err(invalid("Candidate generation has missing or extra files"));
        }
        manifest.input_sha256.validate()?;
        manifest.output_sha256.validate()?;
        let text = |name| String::from_utf8(read(&path.join(name), MAX_DOCUMENT)?).map_err(invalid);
        let scheduler = text("scheduler.json")?;
        let sessions = text("sessions.json")?;
        let pools = text("pools.json")?;
        let catalog = if has_catalog {
            Some(text("catalog.json")?)
        } else {
            None
        };
        let registry = Registry::read(scheduler.as_bytes())?;
        if registry.snapshot().version != super::super::VERSION {
            return Err(invalid("Selected generation must use registry17"));
        }
        let mut candidate = Candidate::convert(Input {
            directory: manifest.directory,
            scheduler: scheduler.clone(),
            sessions: sessions.clone(),
            pools: pools.clone(),
            catalog: catalog.clone(),
        })?;
        if candidate.scheduler != scheduler
            || candidate.sessions != sessions
            || candidate.pools != pools
            || candidate.catalog != catalog
            || Digests::of(&candidate) != manifest.output_sha256
        {
            return Err(invalid("Candidate bytes/canonical form/digests differ"));
        }
        candidate.input_sha256.scheduler = manifest.input_sha256.scheduler;
        candidate.input_sha256.sessions = manifest.input_sha256.sessions;
        candidate.input_sha256.pools = manifest.input_sha256.pools;
        candidate.input_sha256.catalog = manifest.input_sha256.catalog;
        if let Some(inventory) = &manifest.source {
            let source_root = path.join("source-blobs");
            private_directory(&source_root)?;
            let expected = inventory
                .entries
                .values()
                .filter_map(|m| m.sha256.as_ref())
                .collect::<std::collections::BTreeSet<_>>();
            let names = fs::read_dir(&source_root)?
                .map(|e| {
                    e.and_then(|e| {
                        e.file_name()
                            .into_string()
                            .map_err(|_| invalid("Invalid source blob name"))
                    })
                })
                .collect::<io::Result<std::collections::BTreeSet<_>>>()?;
            if names != expected.iter().map(|s| (*s).clone()).collect() {
                return Err(invalid("Missing/extra source blobs"));
            }
            let mut blobs = std::collections::BTreeMap::new();
            let mut total = 0usize;
            for name in expected {
                digest(name)?;
                let bytes = read(&source_root.join(name), MAX_DOCUMENT)?;
                total = total
                    .checked_add(bytes.len())
                    .ok_or_else(|| invalid("Source byte overflow"))?;
                if total > MAX_DOCUMENT as usize {
                    return Err(invalid("Source blob capacity exceeded"));
                }
                blobs.insert(name.clone(), bytes);
            }
            Archive {
                inventory: inventory.clone(),
                blobs,
            }
            .validate(&candidate)?;
        }
        Ok(Selected {
            choice: choice.clone(),
            candidate,
            registry,
            source: manifest.source,
        })
    }
    pub fn selected(&mut self) -> io::Result<Option<Selected>> {
        self.healthy()?;
        let result = self
            .current
            .as_ref()
            .map(|c| self.read_generation(c))
            .transpose();
        if result.is_err() {
            self.poisoned = true;
        }
        result
    }
    pub fn provision(
        &mut self,
        prepared: &Prepared,
        expected: Option<&Choice>,
    ) -> io::Result<Choice> {
        self.provision_with(prepared, expected, |path, bytes| {
            crate::persistence::atomic_write(path, bytes, 0o600)
        })
    }
    fn provision_with(
        &mut self,
        prepared: &Prepared,
        expected: Option<&Choice>,
        commit: impl FnOnce(&Path, &[u8]) -> io::Result<()>,
    ) -> io::Result<Choice> {
        self.healthy()?;
        if self.current.as_ref() != expected {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "Reviewed candidate selection is stale",
            ));
        }
        let current = self.selected()?;
        if current
            .as_ref()
            .is_some_and(|s| s.candidate.catalog.is_some())
            && prepared.candidate.catalog.is_none()
        {
            return Err(invalid("Selected catalog scope cannot be silently dropped"));
        }
        if current.as_ref().is_some_and(|s| s.source.is_some()) && prepared.source.is_none() {
            return Err(invalid("Selected complete source scope cannot be dropped"));
        }
        if let Some(source) = &prepared.source {
            prepared.check_destination(&self.root)?;
            source.revalidate()?;
        }
        let revision = self
            .current
            .as_ref()
            .map_or(Some(1), |c| c.revision.checked_add(1))
            .ok_or_else(|| invalid("Candidate selection revision exhausted"))?;
        let choice = Choice {
            revision,
            generation: prepared.generation.clone(),
        };
        if crate::cancellation::requested() {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Candidate provisioning cancelled before writes",
            ));
        }
        let result = (|| {
            let path = self.root.join(&choice.generation);
            match fs::DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => {
                    for (name, bytes) in [
                        ("scheduler.json", prepared.candidate.scheduler.as_bytes()),
                        ("sessions.json", prepared.candidate.sessions.as_bytes()),
                        ("pools.json", prepared.candidate.pools.as_bytes()),
                        ("manifest.json", prepared.manifest.as_slice()),
                    ] {
                        if crate::cancellation::requested() {
                            return Err(io::Error::new(
                                io::ErrorKind::Interrupted,
                                "Candidate provisioning cancelled; selector not written",
                            ));
                        }
                        create_file(&path.join(name), bytes)?;
                    }
                    if let Some(catalog) = &prepared.candidate.catalog {
                        create_file(&path.join("catalog.json"), catalog.as_bytes())?;
                    }
                    if let Some(source) = &prepared.source {
                        let blobs = path.join("source-blobs");
                        fs::DirBuilder::new().mode(0o700).create(&blobs)?;
                        for (hash, bytes) in &source.archive.blobs {
                            create_file(&blobs.join(hash), bytes)?;
                        }
                        private_directory(&blobs)?.sync_all()?;
                    }
                    private_directory(&path)?.sync_all()?;
                    self.directory.sync_all()?;
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
            let selected = self.read_generation(&choice)?;
            if selected.candidate.scheduler != prepared.candidate.scheduler
                || selected.candidate.sessions != prepared.candidate.sessions
                || selected.candidate.pools != prepared.candidate.pools
                || selected.candidate.catalog != prepared.candidate.catalog
                || selected.source
                    != prepared
                        .source
                        .as_ref()
                        .map(|s| s.archive.inventory.clone())
            {
                return Err(invalid(
                    "Prepared generation differs from retained artifact",
                ));
            }
            self.check_root()?;
            if let Some(source) = &prepared.source {
                source.revalidate()?;
            }
            if self.read_choice()? != self.current {
                return Err(invalid("Candidate selection changed before commit"));
            }
            if crate::cancellation::requested() {
                return Err(io::Error::new(
                    io::ErrorKind::Interrupted,
                    "Candidate provisioning cancelled before selector",
                ));
            }
            let bytes = serde_json::to_vec(&Selector {
                version: 1,
                kind: KIND.into(),
                choice: choice.clone(),
            })
            .map_err(invalid)?;
            commit(&self.root.join("selected.json"), &bytes)?;
            Ok(choice.clone())
        })();
        match result {
            Ok(choice) => {
                self.current = Some(choice.clone());
                Ok(choice)
            }
            Err(e) => {
                self.poisoned = true;
                Err(e)
            }
        }
    }
}
#[cfg(test)]
mod tests;
