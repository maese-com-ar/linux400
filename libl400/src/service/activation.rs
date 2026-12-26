//! A3/E2 in-process residence for trusted, explicitly supplied providers.
//! Optional reviewed C image loading is isolated in binder::image.
//! No command dispatch, history, credentials or installed job execution.
pub mod binder;
use crate::{
    auth::{self, L400Authority, L400Identity},
    object,
    scheduler::SessionId,
};
use std::{
    collections::BTreeMap,
    fmt,
    fs::{self, File, OpenOptions},
    io::{self, Read},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, TryLockError, Weak,
        atomic::{AtomicBool, Ordering},
    },
};
use xattr::FileExt;
pub const MAX_COPY_OUT: usize = 65536;
#[derive(Debug)]
pub enum Error {
    Invalid(&'static str),
    Io(io::Error),
    Denied,
    OwnerChanged,
    VersionChanged,
    Busy,
    Closing,
    Closed,
    Capacity,
    Unavailable,
    Provider(String),
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(s) => write!(f, "Activation contract: {s}"),
            Self::Io(e) => write!(f, "Activation catalog: {e}"),
            Self::Denied => f.write_str("Service authority denied"),
            Self::OwnerChanged => {
                f.write_str("Job identity/namespace changed; no context adoption")
            }
            Self::VersionChanged => f.write_str("Service identity/image changed; bind explicitly"),
            Self::Busy => f.write_str("Activation busy; no wait or replay"),
            Self::Closing => f.write_str("Activation/job closing"),
            Self::Closed => f.write_str("Activation/job closed"),
            Self::Capacity => f.write_str("Activation/output capacity exceeded"),
            Self::Unavailable => f.write_str("Activation unusable; explicit reclamation required"),
            Self::Provider(s) => write!(f, "Service provider: {s}"),
        }
    }
}
impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        if let Self::Io(e) = self {
            Some(e)
        } else {
            None
        }
    }
}
impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}
fn lock<T>(m: &Mutex<T>) -> Result<MutexGuard<'_, T>, Error> {
    m.try_lock().map_err(|e| match e {
        TryLockError::WouldBlock => Error::Busy,
        TryLockError::Poisoned(_) => Error::Unavailable,
    })
}
fn directory(path: &Path) -> Result<File, Error> {
    Ok(OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(path)?)
}
fn stamp(m: &fs::Metadata) -> (u64, u64, u32, u32, u32, u64, u64, i64, i64, i64, i64) {
    (
        m.dev(),
        m.ino(),
        m.mode(),
        m.uid(),
        m.gid(),
        m.len(),
        m.nlink(),
        m.mtime(),
        m.mtime_nsec(),
        m.ctime(),
        m.ctime_nsec(),
    )
}
/// Server-owned identity copied from the existing authenticated Session/peer.
/// This trusted-core constructor is not authentication and must never be exposed
/// as client-supplied wire credentials. No environment identity/path discovery.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Owner {
    root: PathBuf,
    namespace: (u64, u64),
    job: SessionId,
    uid: u32,
    gid: u32,
    identity: L400Identity,
}
impl Owner {
    pub fn from_authenticated_parts(
        root: PathBuf,
        job: SessionId,
        peer: super::PeerCredentials,
        identity: L400Identity,
    ) -> Result<Self, Error> {
        if !root.is_absolute()
            || identity.uid != peer.uid
            || object::validate_object_name(&identity.profile).is_err()
            || identity.profile != identity.profile.to_ascii_uppercase()
        {
            return Err(Error::OwnerChanged);
        }
        let m = directory(&root)?.metadata()?;
        let owner = Self {
            root,
            namespace: (m.dev(), m.ino()),
            job,
            uid: peer.uid,
            gid: peer.gid,
            identity,
        };
        owner.fresh()?;
        Ok(owner)
    }
    pub fn job(&self) -> &SessionId {
        &self.job
    }
    fn fresh(&self) -> Result<(), Error> {
        let fresh = crate::identity::account_identity(self.uid, self.gid)?;
        if fresh.uid != self.identity.uid
            || fresh.profile != self.identity.profile
            || fresh.groups != self.identity.groups
            || fresh.group_ids != self.identity.group_ids
        {
            return Err(Error::OwnerChanged);
        }
        let m = directory(&self.root)?.metadata()?;
        if (m.dev(), m.ino()) != self.namespace {
            return Err(Error::OwnerChanged);
        }
        Ok(())
    }
    fn image(&self, reference: &str) -> Result<Image, Error> {
        self.fresh()?;
        let (library, name) = reference
            .split_once('/')
            .ok_or(Error::Invalid("Explicit LIB/SRVPGM required"))?;
        let checked = l400_format_file::FileName::new(library, name)
            .map_err(|_| Error::Invalid("Explicit canonical LIB/SRVPGM required"))?;
        if checked.library() == "QTEMP" {
            return Err(Error::Invalid("QTEMP service unsupported"));
        }
        let root = directory(&self.root)?;
        let root_before = root.metadata()?;
        if (root_before.dev(), root_before.ino()) != self.namespace {
            return Err(Error::OwnerChanged);
        }
        let libpath = self.root.join(library);
        let lib = directory(&libpath)?;
        let lib_before = lib.metadata()?;
        let path = libpath.join(name);
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
            .open(&path)?;
        let before = file.metadata()?;
        if !before.is_file()
            || before.nlink() != 1
            || before.mode() & 0o6000 != 0
            || before.len() > crate::compiler::MAX_NATIVE_MODULE as u64
            || lib.get_xattr("user.l400.objtype")?.as_deref() != Some(b"*LIB")
            || file.get_xattr("user.l400.objtype")?.as_deref() != Some(b"*SRVPGM")
        {
            return Err(Error::Invalid("Unaliased catalog LIB/SRVPGM required"));
        }
        for p in [&libpath, &path] {
            if !auth::check_authority_for_identity(p, &self.identity, L400Authority::Use)
                .map_err(|e| Error::Io(io::Error::other(e)))?
            {
                return Err(Error::Denied);
            }
        }
        if !super::authority::permits(
            &path,
            &self.identity,
            crate::auth_granular::Operation::Execute,
        )
        .map_err(|e| Error::Io(io::Error::other(e)))?
        {
            return Err(Error::Denied);
        }
        let id = String::from_utf8(
            file.get_xattr(object::L400_ID_ATTR)?
                .ok_or(Error::Invalid("Service ID missing"))?,
        )
        .map_err(|_| Error::Invalid("Service ID encoding"))?;
        if id.is_empty() || id.len() > 128 || !id.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(Error::Invalid("Service ID bounds"));
        }
        let mut bytes = Vec::new();
        (&file)
            .take(crate::compiler::MAX_NATIVE_MODULE as u64 + 1)
            .read_to_end(&mut bytes)?;
        let after = file.metadata()?;
        if bytes.len() > crate::compiler::MAX_NATIVE_MODULE
            || bytes.len() as u64 != before.len()
            || stamp(&before) != stamp(&after)
            || stamp(&after) != stamp(&fs::symlink_metadata(&path)?)
            || stamp(&lib_before) != stamp(&lib.metadata()?)
            || stamp(&lib_before) != stamp(&fs::symlink_metadata(&libpath)?)
            || stamp(&root_before) != stamp(&root.metadata()?)
            || stamp(&root_before) != stamp(&fs::symlink_metadata(&self.root)?)
            || file.get_xattr(object::L400_ID_ATTR)?.as_deref() != Some(id.as_bytes())
            || file.get_xattr("user.l400.objtype")?.as_deref() != Some(b"*SRVPGM")
        {
            return Err(Error::VersionChanged);
        }
        Ok(Image {
            version: Version {
                reference: reference.into(),
                object_id: id,
                digest: crate::spool::digest(&bytes),
            },
            bytes,
        })
    }
    fn verify(&self, version: &Version) -> Result<(), Error> {
        if self.image(&version.reference)?.version != *version {
            return Err(Error::VersionChanged);
        }
        Ok(())
    }
}
/// Identify an exact catalog image. This identity alone cannot authenticate its provider.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    reference: String,
    object_id: String,
    digest: String,
}
impl Version {
    pub fn reference(&self) -> &str {
        &self.reference
    }
    pub fn object_id(&self) -> &str {
        &self.object_id
    }
    pub fn digest(&self) -> &str {
        &self.digest
    }
}
pub struct Image {
    version: Version,
    bytes: Vec<u8>,
}
impl Image {
    pub fn version(&self) -> &Version {
        &self.version
    }
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}
enum State<S> {
    Initializing,
    Ready(S),
    Failed,
}
struct Slot<S> {
    closing: AtomicBool,
    state: Mutex<State<S>>,
}
fn revalidate<S>(owner: &Owner, version: &Version, slot: &Slot<S>) -> Result<(), Error> {
    let result = owner.verify(version);
    if matches!(result, Err(Error::VersionChanged)) {
        // Once replacement was observed, an old ticket cannot silently revive
        // after byte-for-byte rollback. State remains available for reclamation.
        slot.closing.store(true, Ordering::Release);
    }
    result
}
struct Job<S> {
    owner: Owner,
    resource_identity: Arc<()>,
    closing: AtomicBool,
    slots: Mutex<BTreeMap<Version, Arc<Slot<S>>>>,
}
pub struct JobHandle<S> {
    job: Weak<Job<S>>,
}
impl<S> Clone for JobHandle<S> {
    fn clone(&self) -> Self {
        Self {
            job: self.job.clone(),
        }
    }
}
pub struct Binding<S> {
    job: Weak<Job<S>>,
    slot: Weak<Slot<S>>,
    version: Version,
}
impl<S> Clone for Binding<S> {
    fn clone(&self) -> Self {
        Self {
            job: self.job.clone(),
            slot: self.slot.clone(),
            version: self.version.clone(),
        }
    }
}
impl<S> Binding<S> {
    pub fn version(&self) -> &Version {
        &self.version
    }
}
/// Bounded resident state. Provider S stays in this manager until explicitly
/// reclaimed; callbacks own their side effects and may not retain borrowed state.
pub struct Manager<S> {
    jobs: Mutex<BTreeMap<String, Arc<Job<S>>>>,
    max_jobs: usize,
    max_services: usize,
}
impl<S> Manager<S> {
    pub fn new(max_jobs: usize, max_services: usize) -> Result<Self, Error> {
        if !(1..=128).contains(&max_jobs) || !(1..=8).contains(&max_services) {
            return Err(Error::Invalid("Jobs1..128, versions per job1..8"));
        }
        Ok(Self {
            jobs: Mutex::new(BTreeMap::new()),
            max_jobs,
            max_services,
        })
    }
    pub fn open(&self, owner: &Owner) -> Result<JobHandle<S>, Error> {
        owner.fresh()?;
        let mut jobs = lock(&self.jobs)?;
        let job = if let Some(j) = jobs.get(owner.job.as_str()) {
            if j.owner != *owner {
                return Err(Error::OwnerChanged);
            }
            if j.closing.load(Ordering::Acquire) {
                return Err(Error::Closing);
            }
            j.clone()
        } else {
            if jobs.len() == self.max_jobs {
                return Err(Error::Capacity);
            }
            let j = Arc::new(Job {
                owner: owner.clone(),
                resource_identity: Arc::new(()),
                closing: AtomicBool::new(false),
                slots: Mutex::new(BTreeMap::new()),
            });
            jobs.insert(owner.job.as_str().into(), j.clone());
            j
        };
        Ok(JobHandle {
            job: Arc::downgrade(&job),
        })
    }
    fn job(
        &self,
        owner: &Owner,
        handle: &JobHandle<S>,
        allow_closing: bool,
    ) -> Result<Arc<Job<S>>, Error> {
        let job = handle.job.upgrade().ok_or(Error::Closed)?;
        if job.owner != *owner {
            return Err(Error::OwnerChanged);
        }
        let jobs = lock(&self.jobs)?;
        if !jobs
            .get(owner.job.as_str())
            .is_some_and(|j| Arc::ptr_eq(j, &job))
        {
            return Err(Error::Closed);
        }
        if !allow_closing && job.closing.load(Ordering::Acquire) {
            return Err(Error::Closing);
        }
        Ok(job)
    }
    pub fn bind(
        &self,
        owner: &Owner,
        handle: &JobHandle<S>,
        reference: &str,
        factory: impl FnOnce(&Image) -> Result<S, String>,
    ) -> Result<Binding<S>, Error> {
        let job = self.job(owner, handle, false)?;
        let image = owner.image(reference)?;
        let mut slots = lock(&job.slots)?;
        if job.closing.load(Ordering::Acquire) {
            return Err(Error::Closing);
        }
        if let Some(slot) = slots.get(&image.version) {
            if slot.closing.load(Ordering::Acquire) {
                return Err(Error::Closing);
            }
            let state = lock(&slot.state)?;
            if !matches!(*state, State::Ready(_)) {
                return Err(Error::Unavailable);
            }
            return Ok(Binding {
                job: Arc::downgrade(&job),
                slot: Arc::downgrade(slot),
                version: image.version,
            });
        }
        if slots.len() == self.max_services {
            return Err(Error::Capacity);
        }
        let slot = Arc::new(Slot {
            closing: AtomicBool::new(false),
            state: Mutex::new(State::Initializing),
        });
        let mut state = lock(&slot.state)?;
        slots.insert(image.version.clone(), slot.clone());
        drop(slots);
        let failure = match factory(&image) {
            Ok(s) => {
                *state = State::Ready(s);
                None
            }
            Err(e) => {
                *state = State::Failed;
                Some(e)
            }
        };
        // Construction may itself change authorities or the catalog. Retain its
        // state/effects, but do not expose its result or diagnostic unchecked.
        revalidate(owner, &image.version, &slot)?;
        if job.closing.load(Ordering::Acquire) || slot.closing.load(Ordering::Acquire) {
            return Err(Error::Closing);
        }
        if let Some(e) = failure {
            return Err(Error::Provider(e));
        }
        Ok(Binding {
            job: Arc::downgrade(&job),
            slot: Arc::downgrade(&slot),
            version: image.version,
        })
    }
    /// Read-only ticket/closing/authority boundary without locking provider state.
    /// Used while an ancestor instance is exclusively borrowed. This never replaces
    /// invoke/accept's exclusive guard for the actual callee or caller copy-out.
    pub(crate) fn check_binding(
        &self,
        owner: &Owner,
        handle: &JobHandle<S>,
        binding: &Binding<S>,
    ) -> Result<(), Error> {
        let job = self.job(owner, handle, false)?;
        let bound = binding.job.upgrade().ok_or(Error::Closed)?;
        if !Arc::ptr_eq(&job, &bound) {
            return Err(Error::OwnerChanged);
        }
        let slot = binding.slot.upgrade().ok_or(Error::Closed)?;
        {
            let slots = lock(&job.slots)?;
            if !slots
                .get(&binding.version)
                .is_some_and(|s| Arc::ptr_eq(s, &slot))
            {
                return Err(Error::Closed);
            }
        }
        revalidate(owner, &binding.version, &slot)?;
        if job.closing.load(Ordering::Acquire) || slot.closing.load(Ordering::Acquire) {
            return Err(Error::Closing);
        }
        Ok(())
    }
    pub fn versions(&self, owner: &Owner, handle: &JobHandle<S>) -> Result<Vec<Version>, Error> {
        let job = self.job(owner, handle, true)?;
        let slots = lock(&job.slots)?;
        Ok(slots.keys().cloned().collect())
    }
    pub fn invoke(
        &self,
        owner: &Owner,
        handle: &JobHandle<S>,
        binding: &Binding<S>,
        output: &mut [u8],
        call: impl FnOnce(&mut S) -> Result<Vec<u8>, String>,
    ) -> Result<usize, Error> {
        if output.len() > MAX_COPY_OUT {
            return Err(Error::Capacity);
        }
        let job = self.job(owner, handle, false)?;
        let bound = binding.job.upgrade().ok_or(Error::Closed)?;
        if !Arc::ptr_eq(&job, &bound) {
            return Err(Error::OwnerChanged);
        }
        let slot = binding.slot.upgrade().ok_or(Error::Closed)?;
        {
            let slots = lock(&job.slots)?;
            if !slots
                .get(&binding.version)
                .is_some_and(|s| Arc::ptr_eq(s, &slot))
            {
                return Err(Error::Closed);
            }
        }
        let mut state = lock(&slot.state)?;
        if job.closing.load(Ordering::Acquire) || slot.closing.load(Ordering::Acquire) {
            return Err(Error::Closing);
        }
        revalidate(owner, &binding.version, &slot)?;
        let State::Ready(provider) = &mut *state else {
            return Err(Error::Unavailable);
        };
        let outcome = call(provider);
        // A provider error can contain private result data too. Check every
        // normal return before exposing a diagnostic, capacity result or output.
        revalidate(owner, &binding.version, &slot)?;
        if job.closing.load(Ordering::Acquire) || slot.closing.load(Ordering::Acquire) {
            return Err(Error::Closing);
        }
        let staged = outcome.map_err(Error::Provider)?;
        if staged.len() > MAX_COPY_OUT || staged.len() > output.len() {
            return Err(Error::Capacity);
        }
        output[..staged.len()].copy_from_slice(&staged);
        Ok(staged.len())
    }
    /// Additional final boundary for an adapter's staged caller buffers. No
    /// provider reentry/replay; the exclusive residence guard spans acceptance.
    pub(crate) fn accept<R>(
        &self,
        owner: &Owner,
        handle: &JobHandle<S>,
        binding: &Binding<S>,
        copy: impl FnOnce() -> R,
    ) -> Result<R, Error> {
        let job = self.job(owner, handle, false)?;
        let bound = binding.job.upgrade().ok_or(Error::Closed)?;
        if !Arc::ptr_eq(&job, &bound) {
            return Err(Error::OwnerChanged);
        }
        let slot = binding.slot.upgrade().ok_or(Error::Closed)?;
        {
            let slots = lock(&job.slots)?;
            if !slots
                .get(&binding.version)
                .is_some_and(|s| Arc::ptr_eq(s, &slot))
            {
                return Err(Error::Closed);
            }
        }
        let state = lock(&slot.state)?;
        if !matches!(*state, State::Ready(_)) {
            return Err(Error::Unavailable);
        }
        revalidate(owner, &binding.version, &slot)?;
        if job.closing.load(Ordering::Acquire) || slot.closing.load(Ordering::Acquire) {
            return Err(Error::Closing);
        }
        Ok(copy())
    }
    /// Drain starts even when busy: new calls/binds stop. Retry only this explicit
    /// reclamation once callers have finished; no native interruption or replay.
    /// Returned state belongs to the trusted host for explicit resource disposal.
    pub fn reclaim(
        &self,
        owner: &Owner,
        handle: &JobHandle<S>,
        version: &Version,
    ) -> Result<Option<S>, Error> {
        let job = self.job(owner, handle, true)?;
        let mut slots = lock(&job.slots)?;
        let slot = slots.get(version).ok_or(Error::Closed)?.clone();
        slot.closing.store(true, Ordering::Release);
        let mut state = lock(&slot.state)?;
        let old = std::mem::replace(&mut *state, State::Failed);
        slots.remove(version);
        Ok(match old {
            State::Ready(s) => Some(s),
            _ => None,
        })
    }
    /// Close the entire job atomically with respect to residence ownership. Busy
    /// retains all instances in closing state; no provider or external cleanup runs.
    pub fn close(&self, owner: &Owner, handle: &JobHandle<S>) -> Result<Vec<S>, Error> {
        let job = self.job(owner, handle, true)?;
        job.closing.store(true, Ordering::Release);
        let mut jobs = lock(&self.jobs)?;
        if !jobs
            .get(owner.job.as_str())
            .is_some_and(|j| Arc::ptr_eq(j, &job))
        {
            return Err(Error::Closed);
        }
        let mut slots = lock(&job.slots)?;
        let entries = slots.values().cloned().collect::<Vec<_>>();
        let mut guards = Vec::new();
        for slot in &entries {
            guards.push(lock(&slot.state)?)
        }
        let mut released = Vec::new();
        for state in &mut guards {
            if let State::Ready(s) = std::mem::replace(&mut **state, State::Failed) {
                released.push(s)
            }
        }
        slots.clear();
        drop(guards);
        drop(slots);
        jobs.remove(owner.job.as_str());
        Ok(released)
    }
}

#[cfg(test)]
#[path = "activation/tests.rs"]
mod tests;
