//! Trusted single-owner spool decisions. This core does not authenticate,
//! print, export, run a writer or create PRTF reports.
//! The service must revalidate producer/queue identity and rights per operation.
use crate::scheduler::SessionId;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs, io,
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};
pub mod backup;
const MAX_BYTES: u64 = 16 * 1024 * 1024;
fn invalid(s: impl ToString) -> io::Error {
    io::Error::other(s.to_string())
}
fn name(s: &str) -> io::Result<()> {
    crate::object::validate_object_name(s).map_err(invalid)
}
fn token(s: &str) -> io::Result<()> {
    if s.is_empty() || s.len() > 128 || !s.bytes().all(|b| b.is_ascii_graphic()) {
        Err(invalid("Invalid spool key/identity"))
    } else {
        Ok(())
    }
}
fn payload(s: &str) -> io::Result<()> {
    if s.is_empty()
        || s.len() > 65536
        || s.chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\t' | '\u{c}'))
    {
        Err(invalid(
            "Spool requires 1..65536 UTF-8 bytes, no unsupported controls",
        ))
    } else {
        Ok(())
    }
}
pub fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Actor {
    pub uid: u32,
    pub profile: String,
    pub session: SessionId,
    pub job: Option<u64>,
}
impl Actor {
    fn validate(&self) -> io::Result<()> {
        name(&self.profile)?;
        if self.job == Some(0) {
            return Err(invalid("Invalid spool job number"));
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QueueRef {
    pub object_id: String,
    pub library: String,
    pub name: String,
}
impl QueueRef {
    fn validate(&self) -> io::Result<()> {
        token(&self.object_id)?;
        name(&self.library)?;
        name(&self.name)
    }
    pub fn spec(&self) -> String {
        format!("{}/{}", self.library, self.name)
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Queue {
    pub identity: QueueRef,
    pub held: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum State {
    Ready,
    Held,
    Writing,
    Delivered,
    Cancelled,
    Interrupted,
    /// Reconciled without a delivery receipt during mandatory retention.
    /// Readable, but never claimable or eligible for another submission.
    Retained,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spool {
    pub number: u64,
    pub name: String,
    pub source: Actor,
    pub admission_queue: String,
    pub queue: String,
    pub key: String,
    pub content: String,
    pub digest: String,
    pub state: State,
    pub receipt: Option<Receipt>,
    /// Minimum preservation deadline in UTC Unix seconds. Legacy entries
    /// have no deadline. Expiry only permits an explicit deletion.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retain_until_utc: Option<i64>,
}
impl Spool {
    pub fn protected(&self) -> io::Result<bool> {
        match self.retain_until_utc {
            Some(until) => Ok(crate::scheduler::calendar::utc_now()? < until),
            None => Ok(false),
        }
    }
    fn retire(&mut self) {
        self.content.clear();
        self.retain_until_utc = None;
        self.state = State::Cancelled;
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Destination {
    Synthetic { name: String },
}
impl Destination {
    fn validate(&self) -> io::Result<()> {
        match self {
            Self::Synthetic { name: target } => name(target),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WriterState {
    Stopped,
    Running,
    Interrupted,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Claim {
    pub number: u64,
    pub spool: u64,
    pub digest: String,
    pub destination: Destination,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Writer {
    pub name: String,
    pub queue: String,
    pub owner: Actor,
    pub destination: Destination,
    pub state: WriterState,
    pub claim: Option<Claim>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    pub writer: String,
    pub claim: Claim,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    version: u32,
    device: u64,
    inode: u64,
    next: u64,
    next_claim: u64,
    queues: Vec<Queue>,
    files: Vec<Spool>,
    writers: Vec<Writer>,
}
pub struct Store {
    directory: PathBuf,
    mount_device: u64,
    _lease: fs::File,
    state: Snapshot,
    poisoned: bool,
}
impl Store {
    pub fn open(directory: &Path) -> io::Result<Self> {
        Self::open_with(directory, true)
    }
    pub(crate) fn open_for_catalog_recovery(directory: &Path) -> io::Result<Self> {
        if !directory.join("state.json").exists() {
            return Err(invalid(
                "Catalog rename requires original registered snapshot",
            ));
        }
        Self::open_with(directory, false)
    }
    fn open_with(directory: &Path, reconcile: bool) -> io::Result<Self> {
        match fs::DirBuilder::new().mode(0o700).create(directory) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
        let m = fs::symlink_metadata(directory)?;
        if !m.is_dir() || m.uid() != unsafe { libc::geteuid() } || m.mode() & 0o077 != 0 {
            return Err(invalid("Private service-owned spool directory required"));
        }
        let lease = crate::service::lock_catalog_root(directory)?;
        let device = crate::persistence::directory_device(directory, &m)?;
        let state = match fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(directory.join("state.json"))
        {
            Ok(file) => {
                let f = file.metadata()?;
                if !f.is_file()
                    || f.nlink() != 1
                    || f.uid() != m.uid()
                    || f.mode() & 0o077 != 0
                    || f.len() > MAX_BYTES
                {
                    return Err(invalid("Unsafe spool snapshot"));
                }
                let b = crate::persistence::read_bounded(file, MAX_BYTES)?;
                serde_json::from_slice(&b).map_err(invalid)?
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Snapshot {
                version: 1,
                device,
                inode: m.ino(),
                next: 1,
                next_claim: 1,
                queues: vec![],
                files: vec![],
                writers: vec![],
            },
            Err(e) => return Err(e),
        };
        if state.device != device {
            return Err(invalid("Spool catalog device changed"));
        }
        let mut store = Self {
            directory: directory.into(),
            mount_device: m.dev(),
            _lease: lease,
            state,
            poisoned: false,
        };
        store.healthy()?;
        store.validate(&store.state)?;
        if reconcile
            && store
                .state
                .writers
                .iter()
                .any(|w| w.state == WriterState::Running)
        {
            store.change(|s| {
                for w in &mut s.writers {
                    if w.state == WriterState::Running {
                        w.state = WriterState::Interrupted;
                        if let Some(c) = &w.claim {
                            let file = s.files.iter_mut().find(|f| f.number == c.spool).unwrap();
                            file.state = State::Interrupted;
                        }
                    }
                }
                Ok(())
            })?;
        }
        Ok(store)
    }
    fn validate(&self, s: &Snapshot) -> io::Result<()> {
        Self::validate_anchored(s, self.state.device, self.state.inode)
    }
    fn validate_anchored(s: &Snapshot, device: u64, inode: u64) -> io::Result<()> {
        if s.version != 1
            || s.device != device
            || s.inode != inode
            || s.next == 0
            || s.next_claim == 0
            || s.files.len() > 4096
            || s.queues.len() > 1024
            || s.writers.len() > 1024
        {
            return Err(invalid("Invalid spool version/catalog/capacity"));
        }
        let mut queues = BTreeSet::new();
        for q in &s.queues {
            q.identity.validate()?;
            if !queues.insert(&q.identity.object_id) {
                return Err(invalid("Duplicate spool queue identity"));
            }
        }
        let mut keys = BTreeSet::new();
        let mut previous = 0;
        for f in &s.files {
            f.source.validate()?;
            name(&f.name)?;
            token(&f.key)?;
            if f.number <= previous
                || f.number >= s.next
                || f.retain_until_utc
                    .is_some_and(|t| t <= 0 || f.state == State::Cancelled)
                || (f.state == State::Retained && f.retain_until_utc.is_none())
                || !queues.contains(&f.queue)
                || !queues.contains(&f.admission_queue)
                || !keys.insert((&f.admission_queue, f.source.uid, &f.source.profile, &f.key))
                || f.digest.len() != 64
                || !f
                    .digest
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            {
                return Err(invalid("Invalid/duplicate spool identity"));
            }
            if f.state == State::Cancelled {
                if !f.content.is_empty() {
                    return Err(invalid("Cancelled spool retained payload"));
                }
            } else {
                payload(&f.content)?;
                if digest(f.content.as_bytes()) != f.digest {
                    return Err(invalid("Spool payload checksum differs"));
                }
            }
            previous = f.number;
        }
        let mut writers = BTreeSet::new();
        let mut claims = BTreeSet::new();
        let mut outputs = BTreeSet::new();
        for w in &s.writers {
            name(&w.name)?;
            w.owner.validate()?;
            w.destination.validate()?;
            if !writers.insert(&w.name)
                || !queues.contains(&w.queue)
                || w.state == WriterState::Stopped && w.claim.is_some()
            {
                return Err(invalid("Invalid writer identity/state"));
            }
            if let Some(c) = &w.claim {
                let f = s
                    .files
                    .iter()
                    .find(|f| f.number == c.spool)
                    .ok_or_else(|| invalid("Claim has no spool"))?;
                if c.number == 0
                    || c.number >= s.next_claim
                    || !claims.insert(c.number)
                    || !outputs.insert(c.spool)
                    || f.queue != w.queue
                    || c.digest != f.digest
                    || c.destination != w.destination
                    || !matches!(
                        (w.state, f.state),
                        (WriterState::Running, State::Writing)
                            | (WriterState::Interrupted, State::Interrupted)
                    )
                {
                    return Err(invalid("Inconsistent writer claim"));
                }
            }
        }
        for f in &s.files {
            if (f.state == State::Delivered && f.receipt.is_none())
                || (!matches!(f.state, State::Delivered | State::Cancelled) && f.receipt.is_some())
            {
                return Err(invalid("Inconsistent durable delivery receipt"));
            }
            if let Some(r) = &f.receipt {
                let w = s
                    .writers
                    .iter()
                    .find(|w| w.name == r.writer)
                    .ok_or_else(|| invalid("Receipt writer unknown"))?;
                r.claim.destination.validate()?;
                if r.claim.spool != f.number
                    || r.claim.digest != f.digest
                    || r.claim.number == 0
                    || r.claim.number >= s.next_claim
                    || !claims.insert(r.claim.number)
                    || w.queue != f.queue
                    || w.destination != r.claim.destination
                {
                    return Err(invalid("Receipt not bound to spool/writer/destination"));
                }
            }
        }
        if s.files.iter().any(|f| {
            matches!(f.state, State::Writing | State::Interrupted) && !outputs.contains(&f.number)
        }) {
            return Err(invalid("Unowned in-flight spool"));
        }
        Ok(())
    }
    fn healthy(&self) -> io::Result<()> {
        let m = fs::symlink_metadata(&self.directory)?;
        if self.poisoned
            || !m.is_dir()
            || m.uid() != unsafe { libc::geteuid() }
            || m.mode() & 0o077 != 0
            || m.dev() != self.mount_device
            || m.ino() != self.state.inode
        {
            return Err(invalid(
                "Spool unavailable/persistence uncertain; reopen explicitly",
            ));
        }
        Ok(())
    }
    fn change<T>(&mut self, op: impl FnOnce(&mut Snapshot) -> io::Result<T>) -> io::Result<T> {
        self.change_with(op, |p, b| crate::persistence::atomic_write(p, b, 0o600))
    }
    fn change_with<T>(
        &mut self,
        op: impl FnOnce(&mut Snapshot) -> io::Result<T>,
        write: impl FnOnce(&Path, &[u8]) -> io::Result<()>,
    ) -> io::Result<T> {
        self.healthy()?;
        let mut next = self.state.clone();
        let result = op(&mut next)?;
        self.validate(&next)?;
        let bytes = serde_json::to_vec(&next).map_err(invalid)?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(invalid("Spool storage capacity exceeded"));
        }
        if let Err(e) = write(&self.directory.join("state.json"), &bytes) {
            self.poisoned = true;
            return Err(e);
        }
        self.state = next;
        Ok(result)
    }
    pub(crate) fn directory(&self) -> io::Result<&Path> {
        self.healthy()?;
        Ok(&self.directory)
    }
    pub(crate) fn check_queue_rename(
        &self,
        previous: &QueueRef,
        next: &QueueRef,
    ) -> io::Result<()> {
        self.healthy()?;
        previous.validate()?;
        next.validate()?;
        if previous.object_id != next.object_id
            || previous.library != next.library
            || previous.name == next.name
        {
            return Err(invalid(
                "OUTQ rename preserves ID/library and requires a different name",
            ));
        }
        let q = self
            .queue(&previous.object_id)?
            .ok_or_else(|| invalid("Registered OUTQ required"))?;
        if q.identity != *previous {
            return Err(invalid("OUTQ binding changed before rename"));
        }
        if self
            .state
            .files
            .iter()
            .any(|f| f.queue == previous.object_id && f.state != State::Cancelled)
        {
            return Err(invalid("IBM RNMOBJ requires an empty output queue"));
        }
        if self.state.writers.iter().any(|w| {
            w.queue == previous.object_id && (w.state != WriterState::Stopped || w.claim.is_some())
        }) {
            return Err(invalid("OUTQ is in use or has an uncertain writer/claim"));
        }
        Ok(())
    }
    pub(crate) fn prepare_queue_rename(
        &self,
        previous: &QueueRef,
        next: &QueueRef,
    ) -> io::Result<(String, String)> {
        self.check_queue_rename(previous, next)?;
        let mut candidate = self.state.clone();
        candidate
            .queues
            .iter_mut()
            .find(|q| q.identity.object_id == previous.object_id)
            .unwrap()
            .identity = next.clone();
        self.validate(&candidate)?;
        Ok((
            digest(&serde_json::to_vec(&self.state)?),
            digest(&serde_json::to_vec(&candidate)?),
        ))
    }
    pub(crate) fn recover_queue_rename(
        &mut self,
        previous: &QueueRef,
        next: &QueueRef,
        before: &str,
        after: &str,
    ) -> io::Result<()> {
        self.healthy()?;
        if [before, after].iter().any(|v| {
            v.len() != 64
                || !v
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        }) {
            return Err(invalid("Invalid catalog spool hash"));
        }
        let current = digest(&serde_json::to_vec(&self.state)?);
        if current == after {
            // Revalidate the operation even if snapshot replacement preceded checkpoint.
            let mut original = self.state.clone();
            let q = original
                .queues
                .iter_mut()
                .find(|q| q.identity.object_id == previous.object_id)
                .ok_or_else(|| invalid("Missing renamed queue"))?;
            if q.identity != *next {
                return Err(invalid("Renamed queue identity mismatch"));
            }
            q.identity = previous.clone();
            if digest(&serde_json::to_vec(&original)?) != before {
                return Err(invalid("Spool history changed during catalog recovery"));
            }
            let saved = std::mem::replace(&mut self.state, original);
            let valid = self.check_queue_rename(previous, next);
            self.state = saved;
            return valid;
        }
        let prepared = self.prepare_queue_rename(previous, next)?;
        if prepared != (before.to_string(), after.to_string()) {
            return Err(invalid("Spool snapshot changed during catalog recovery"));
        }
        self.change(|s| {
            s.queues
                .iter_mut()
                .find(|q| q.identity.object_id == previous.object_id)
                .unwrap()
                .identity = next.clone();
            Ok(())
        })
    }
    pub fn files(&self) -> io::Result<&[Spool]> {
        self.healthy()?;
        Ok(&self.state.files)
    }
    pub fn file(&self, n: u64) -> io::Result<&Spool> {
        self.healthy()?;
        self.state
            .files
            .iter()
            .find(|f| f.number == n)
            .ok_or_else(|| invalid("Spool unavailable"))
    }
    pub fn queue(&self, id: &str) -> io::Result<Option<&Queue>> {
        self.healthy()?;
        Ok(self
            .state
            .queues
            .iter()
            .find(|q| q.identity.object_id == id))
    }
    pub fn writers(&self) -> io::Result<&[Writer]> {
        self.healthy()?;
        Ok(&self.state.writers)
    }
    pub fn admit(
        &mut self,
        queue: QueueRef,
        source: Actor,
        key: &str,
        label: &str,
        content: &str,
        held: bool,
    ) -> io::Result<Spool> {
        self.healthy()?;
        queue.validate()?;
        source.validate()?;
        token(key)?;
        name(label)?;
        payload(content)?;
        let hash = digest(content.as_bytes());
        if let Some(old) = self.state.files.iter().find(|f| {
            f.admission_queue == queue.object_id
                && f.source.uid == source.uid
                && f.source.profile == source.profile
                && f.key == key
        }) {
            if old.name != label || old.digest != hash {
                return Err(invalid("Conflicting spool admission key"));
            }
            if self
                .queue(&queue.object_id)?
                .is_none_or(|q| q.identity != queue)
            {
                return Err(invalid("Admission queue binding changed"));
            }
            return Ok(old.clone());
        }
        self.change(|s| {
            ensure_queue(s, &queue)?;
            let number = s.next;
            s.next = s
                .next
                .checked_add(1)
                .ok_or_else(|| invalid("Spool number exhausted"))?;
            let f = Spool {
                number,
                name: label.into(),
                source,
                admission_queue: queue.object_id.clone(),
                queue: queue.object_id,
                key: key.into(),
                content: content.into(),
                digest: hash,
                state: if held { State::Held } else { State::Ready },
                receipt: None,
                retain_until_utc: None,
            };
            s.files.push(f.clone());
            Ok(f)
        })
    }
    pub fn hold_queue(&mut self, queue: QueueRef, held: bool) -> io::Result<()> {
        self.change(|s| {
            ensure_queue(s, &queue)?;
            s.queues
                .iter_mut()
                .find(|q| q.identity == queue)
                .unwrap()
                .held = held;
            Ok(())
        })
    }
    pub fn hold(&mut self, n: u64, held: bool) -> io::Result<()> {
        self.change(|s| {
            let f = get_file(s, n)?;
            if !matches!(f.state, State::Ready | State::Held) {
                return Err(invalid("Spool is not ready/held"));
            }
            f.state = if held { State::Held } else { State::Ready };
            Ok(())
        })
    }
    /// Move only a pending output. Original admission/deduplication identity,
    /// producer, payload and per-file hold remain immutable. No writer is run.
    pub fn route(&mut self, n: u64, destination: QueueRef) -> io::Result<Spool> {
        destination.validate()?;
        self.change(|s| {
            if !matches!(get_file(s, n)?.state, State::Ready | State::Held) {
                return Err(invalid(
                    "Only ready/held spool can be routed; in-flight/final output is unchanged",
                ));
            }
            ensure_queue(s, &destination)?;
            let file = get_file(s, n)?;
            file.queue = destination.object_id;
            Ok(file.clone())
        })
    }
    /// Set or extend a per-file deletion floor. Holds, routing and successful
    /// writer delivery leave the absolute UTC deadline unchanged.
    pub fn retain(&mut self, n: u64, days: u16) -> io::Result<i64> {
        if !(1..=3650).contains(&days) {
            return Err(invalid("RTNDAYS requires 1..3650 days"));
        }
        self.change(|s| {
            let f = get_file(s, n)?;
            let until = crate::scheduler::calendar::utc_now()?
                .checked_add(i64::from(days) * 86_400)
                .ok_or_else(|| invalid("Spool retention deadline exceeds clock range"))?;
            if f.state == State::Cancelled || f.retain_until_utc.is_some_and(|old| until < old) {
                return Err(invalid(
                    "Cannot retain cancelled output or shorten its retention",
                ));
            }
            f.retain_until_utc = Some(until);
            Ok(until)
        })
    }
    pub fn cancel(&mut self, n: u64) -> io::Result<()> {
        self.change(|s| {
            let f = get_file(s, n)?;
            if matches!(f.state, State::Writing | State::Interrupted) {
                return Err(invalid(
                    "In-flight spool requires explicit writer reconciliation",
                ));
            }
            if f.protected()? {
                return Err(invalid(
                    "Spool retention is active; inspect DSPSPLF DETAIL(*RETENTION) before deletion",
                ));
            }
            f.retire();
            Ok(())
        })
    }
    pub fn configure_writer(
        &mut self,
        label: &str,
        queue: &str,
        owner: Actor,
        destination: Destination,
    ) -> io::Result<()> {
        name(label)?;
        owner.validate()?;
        destination.validate()?;
        self.change(|s| {
            if !s.queues.iter().any(|q| q.identity.object_id == queue)
                || s.writers.iter().any(|w| w.name == label)
            {
                return Err(invalid("Unknown queue or immutable writer already exists"));
            }
            s.writers.push(Writer {
                name: label.into(),
                queue: queue.into(),
                owner,
                destination,
                state: WriterState::Stopped,
                claim: None,
            });
            Ok(())
        })
    }
    /// Register the stable queue and writer in one durable decision.
    pub fn configure_writer_for_queue(
        &mut self,
        label: &str,
        queue: QueueRef,
        owner: Actor,
        destination: Destination,
    ) -> io::Result<()> {
        name(label)?;
        queue.validate()?;
        owner.validate()?;
        destination.validate()?;
        self.change(|s| {
            if s.writers.iter().any(|w| w.name == label) {
                return Err(invalid("Immutable writer already exists"));
            }
            ensure_queue(s, &queue)?;
            s.writers.push(Writer {
                name: label.into(),
                queue: queue.object_id,
                owner,
                destination,
                state: WriterState::Stopped,
                claim: None,
            });
            Ok(())
        })
    }
    pub fn start_writer(&mut self, label: &str) -> io::Result<()> {
        self.change(|s| {
            let w = get_writer(s, label)?;
            if w.state != WriterState::Stopped {
                return Err(invalid("Writer requires reconciliation before restart"));
            }
            w.state = WriterState::Running;
            Ok(())
        })
    }
    pub fn claim(&mut self, label: &str) -> io::Result<Option<(Claim, Spool)>> {
        self.healthy()?;
        let w = self
            .state
            .writers
            .iter()
            .find(|w| w.name == label)
            .ok_or_else(|| invalid("Unknown writer"))?;
        if w.state != WriterState::Running || w.claim.is_some() {
            return Err(invalid("Writer is not idle/running"));
        }
        let q = self
            .queue(&w.queue)?
            .ok_or_else(|| invalid("Unknown writer queue"))?;
        if q.held {
            return Ok(None);
        }
        if self
            .state
            .files
            .iter()
            .any(|f| f.queue == w.queue && f.state == State::Interrupted)
        {
            return Err(invalid(
                "Queue has uncertain output; reconcile before dispatch",
            ));
        }
        let n = self
            .state
            .files
            .iter()
            .find(|f| f.queue == w.queue && f.state == State::Ready)
            .map(|f| f.number);
        let Some(n) = n else {
            return Ok(None);
        };
        self.change(|s| {
            let number = s.next_claim;
            s.next_claim = number
                .checked_add(1)
                .ok_or_else(|| invalid("Writer sequence exhausted"))?;
            let f = get_file(s, n)?;
            f.state = State::Writing;
            let file = f.clone();
            let w = get_writer(s, label)?;
            let claim = Claim {
                number,
                spool: n,
                digest: file.digest.clone(),
                destination: w.destination.clone(),
            };
            w.claim = Some(claim.clone());
            Ok(Some((claim, file)))
        })
    }
    pub fn complete(&mut self, label: &str, receipt: Receipt) -> io::Result<()> {
        self.settle(label, Some(receipt), false, false)
    }
    /// Bounded dispatch: acknowledgement and stopped state commit together.
    pub fn complete_and_stop(&mut self, label: &str, receipt: Receipt) -> io::Result<()> {
        self.settle(label, Some(receipt), false, true)
    }
    pub fn stop_idle_writer(&mut self, label: &str) -> io::Result<()> {
        self.change(|s| {
            let w = get_writer(s, label)?;
            if w.state != WriterState::Running || w.claim.is_some() {
                return Err(invalid("Writer is not idle/running"));
            }
            w.state = WriterState::Stopped;
            Ok(())
        })
    }
    /// Conservatively retain an uncertain attempt; never release it for replay.
    pub fn interrupt_writer(&mut self, label: &str) -> io::Result<()> {
        self.change(|s| {
            let w = get_writer(s, label)?;
            if w.state != WriterState::Running {
                return Err(invalid("Only running writer may be interrupted"));
            }
            w.state = WriterState::Interrupted;
            let claim = w.claim.clone();
            if let Some(c) = claim {
                get_file(s, c.spool)?.state = State::Interrupted;
            }
            Ok(())
        })
    }
    /// Trusted operator decision only; no reprint, automatic retry or destination IO.
    pub fn reconcile(&mut self, label: &str, receipt: Option<Receipt>) -> io::Result<()> {
        self.settle(label, receipt, true, true)
    }
    fn settle(
        &mut self,
        label: &str,
        receipt: Option<Receipt>,
        recovery: bool,
        stop: bool,
    ) -> io::Result<()> {
        self.change(|s| {
            let w = get_writer(s, label)?;
            if w.state
                != if recovery {
                    WriterState::Interrupted
                } else {
                    WriterState::Running
                }
            {
                return Err(invalid("Writer state does not match acknowledgement"));
            }
            let Some(claim) = w.claim.clone() else {
                if recovery && receipt.is_none() {
                    w.state = WriterState::Stopped;
                    return Ok(());
                }
                return Err(invalid("Writer has no claim"));
            };
            if receipt
                .as_ref()
                .is_some_and(|r| r.claim != claim || r.writer != label)
                || !recovery && receipt.is_none()
            {
                return Err(invalid("Receipt differs from exact durable claim"));
            }
            let f = get_file(s, claim.spool)?;
            if receipt.is_some() {
                f.state = State::Delivered;
            } else if f.protected()? {
                f.state = State::Retained;
            } else {
                f.retire();
            }
            f.receipt = receipt;
            let w = get_writer(s, label)?;
            w.claim = None;
            if recovery || stop {
                w.state = WriterState::Stopped;
            }
            Ok(())
        })
    }
}
fn ensure_queue(s: &mut Snapshot, q: &QueueRef) -> io::Result<()> {
    if let Some(old) = s
        .queues
        .iter()
        .find(|v| v.identity.object_id == q.object_id)
    {
        if old.identity != *q {
            return Err(invalid("Queue identity rebound to another name"));
        }
    } else {
        s.queues.push(Queue {
            identity: q.clone(),
            held: false,
        });
    }
    Ok(())
}
fn get_file(s: &mut Snapshot, n: u64) -> io::Result<&mut Spool> {
    s.files
        .iter_mut()
        .find(|f| f.number == n)
        .ok_or_else(|| invalid("Unknown spool"))
}
fn get_writer<'a>(s: &'a mut Snapshot, name: &str) -> io::Result<&'a mut Writer> {
    s.writers
        .iter_mut()
        .find(|w| w.name == name)
        .ok_or_else(|| invalid("Unknown writer"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    fn actor(n: u32) -> Actor {
        Actor {
            uid: n,
            profile: format!("USER{n}"),
            session: SessionId::try_from(format!("{n:032x}")).unwrap(),
            job: Some(n as u64),
        }
    }
    fn queue(n: u32) -> QueueRef {
        QueueRef {
            object_id: format!("synthetic-queue-{n}"),
            library: "QSYS".into(),
            name: format!("OUT{n}"),
        }
    }
    fn fixture() -> (tempfile::TempDir, Store) {
        let r = tempfile::tempdir().unwrap();
        let s = Store::open(&r.path().join("spool")).unwrap();
        (r, s)
    }
    fn file(s: &mut Store, key: &str) -> Spool {
        s.admit(
            queue(1),
            actor(1),
            key,
            "REPORT",
            "page one\npage two\u{c}end ✓",
            false,
        )
        .unwrap()
    }
    fn writer(s: &mut Store) {
        s.configure_writer(
            "W1",
            &queue(1).object_id,
            actor(7),
            Destination::Synthetic {
                name: "SINK".into(),
            },
        )
        .unwrap();
        s.start_writer("W1").unwrap();
    }
    #[test]
    fn admission_idempotence_preserves_origin_and_survives_reopen() {
        let (r, mut s) = fixture();
        let first = file(&mut s, "key");
        let bytes = fs::read(r.path().join("spool/state.json")).unwrap();
        let mut new_actor = actor(1);
        new_actor.session = actor(2).session;
        new_actor.job = Some(2);
        let repeated = s
            .admit(queue(1), new_actor, "key", "REPORT", &first.content, false)
            .unwrap();
        assert_eq!(first, repeated);
        assert_eq!(fs::read(r.path().join("spool/state.json")).unwrap(), bytes);
        assert!(
            s.admit(queue(1), actor(1), "key", "REPORT", "changed", false)
                .is_err()
        );
        drop(s);
        let s = Store::open(&r.path().join("spool")).unwrap();
        assert_eq!(s.file(first.number).unwrap(), &first);
    }
    #[test]
    fn hold_queue_and_file_prevent_writer_claim_and_payload_is_exact() {
        let (_r, mut s) = fixture();
        let first = file(&mut s, "one");
        writer(&mut s);
        s.hold_queue(queue(1), true).unwrap();
        assert!(s.claim("W1").unwrap().is_none());
        s.hold_queue(queue(1), false).unwrap();
        s.hold(first.number, true).unwrap();
        assert!(s.claim("W1").unwrap().is_none());
        s.hold(first.number, false).unwrap();
        let (c, f) = s.claim("W1").unwrap().unwrap();
        assert_eq!(f.content, first.content);
        assert_eq!(c.digest, digest(f.content.as_bytes()));
        assert_eq!(s.file(f.number).unwrap().state, State::Writing);
        assert!(s.hold(f.number, true).is_err());
        assert!(s.cancel(f.number).is_err());
        assert!(s.claim("W1").is_err());
    }
    #[test]
    fn exact_receipt_commits_once_without_replay_or_truncation() {
        let (_r, mut s) = fixture();
        let f = file(&mut s, "one");
        writer(&mut s);
        let (c, _) = s.claim("W1").unwrap().unwrap();
        let mut bad = c.clone();
        bad.digest = "a".repeat(64);
        assert!(
            s.complete(
                "W1",
                Receipt {
                    writer: "W1".into(),
                    claim: bad
                }
            )
            .is_err()
        );
        let receipt = Receipt {
            writer: "W1".into(),
            claim: c,
        };
        s.complete("W1", receipt.clone()).unwrap();
        assert_eq!(s.file(f.number).unwrap().receipt, Some(receipt.clone()));
        assert!(s.complete("W1", receipt).is_err());
        assert!(s.claim("W1").unwrap().is_none());
        assert_eq!(s.file(f.number).unwrap().content, f.content);
    }
    #[test]
    fn crash_after_synthetic_effect_preserves_uncertain_claim_and_never_reprints() {
        let (r, mut s) = fixture();
        let f = file(&mut s, "one");
        writer(&mut s);
        let (c, body) = s.claim("W1").unwrap().unwrap();
        let sink = r.path().join("synthetic-output");
        crate::persistence::atomic_write(&sink, body.content.as_bytes(), 0o600).unwrap();
        let bytes = fs::read(&sink).unwrap();
        drop(s);
        let mut s = Store::open(&r.path().join("spool")).unwrap();
        assert_eq!(s.file(f.number).unwrap().state, State::Interrupted);
        assert!(s.start_writer("W1").is_err());
        assert!(s.claim("W1").is_err());
        s.configure_writer(
            "W2",
            &queue(1).object_id,
            actor(7),
            Destination::Synthetic {
                name: "OTHER".into(),
            },
        )
        .unwrap();
        s.start_writer("W2").unwrap();
        assert!(s.claim("W2").is_err());
        assert_eq!(digest(&fs::read(&sink).unwrap()), c.digest);
        s.reconcile(
            "W1",
            Some(Receipt {
                writer: "W1".into(),
                claim: c,
            }),
        )
        .unwrap();
        assert_eq!(fs::read(&sink).unwrap(), bytes);
        assert_eq!(s.file(f.number).unwrap().state, State::Delivered);
        assert_eq!(s.writers().unwrap()[0].state, WriterState::Stopped);
    }
    #[test]
    fn retention_survives_reopen_routing_and_writer_reconciliation_without_requeue() {
        let (root, mut store) = fixture();
        let first = file(&mut store, "protected");
        // Existing snapshots are stable when no retention was requested.
        assert!(
            !serde_json::to_string(&first)
                .unwrap()
                .contains("retain_until_utc")
        );
        assert!(store.retain(first.number, 0).is_err());
        assert!(store.retain(first.number, 3651).is_err());
        let until = store.retain(first.number, 7).unwrap();
        assert!(store.retain(first.number, 6).is_err());
        assert!(store.cancel(first.number).is_err());
        store.hold(first.number, true).unwrap();
        store.route(first.number, queue(2)).unwrap();
        store.route(first.number, queue(1)).unwrap();
        store.hold(first.number, false).unwrap();
        writer(&mut store);
        store.claim("W1").unwrap().unwrap();
        drop(store);
        let mut store = Store::open(&root.path().join("spool")).unwrap();
        store.reconcile("W1", None).unwrap();
        let retained = store.file(first.number).unwrap();
        assert_eq!(retained.state, State::Retained);
        assert_eq!(retained.retain_until_utc, Some(until));
        assert_eq!(retained.content, first.content);
        assert!(store.cancel(first.number).is_err());
        assert!(store.hold(first.number, false).is_err());
        store.start_writer("W1").unwrap();
        assert!(store.claim("W1").unwrap().is_none());
        // A historical deadline allows deletion, never automatic dispatch.
        store
            .change(|s| {
                get_file(s, first.number)?.retain_until_utc = Some(1);
                Ok(())
            })
            .unwrap();
        assert_eq!(store.file(first.number).unwrap().content, first.content);
        store.cancel(first.number).unwrap();
        assert!(store.retain(first.number, 1).is_err());
        let retired = store.file(first.number).unwrap();
        assert_eq!(retired.state, State::Cancelled);
        assert!(retired.content.is_empty() && retired.retain_until_utc.is_none());
    }
    #[test]
    fn interrupted_reconciliation_can_cancel_but_never_automatically_requeue() {
        let (r, mut s) = fixture();
        let f = file(&mut s, "one");
        writer(&mut s);
        s.claim("W1").unwrap().unwrap();
        drop(s);
        let mut s = Store::open(&r.path().join("spool")).unwrap();
        s.reconcile("W1", None).unwrap();
        assert_eq!(s.file(f.number).unwrap().state, State::Cancelled);
        assert!(s.file(f.number).unwrap().content.is_empty());
        s.start_writer("W1").unwrap();
        assert!(s.claim("W1").unwrap().is_none());
        let repeat = file(&mut s, "one");
        assert_eq!(repeat.number, f.number);
        assert_eq!(repeat.state, State::Cancelled);
    }
    #[test]
    fn persistence_uncertainty_blocks_reads_dispatch_and_mutation() {
        let (r, mut s) = fixture();
        let f = file(&mut s, "one");
        let error = s.change_with(
            |next| {
                next.files[0].state = State::Held;
                Ok(())
            },
            |path, bytes| {
                crate::persistence::atomic_write(path, bytes, 0o600)?;
                Err(invalid("injected after replace"))
            },
        );
        assert!(error.is_err());
        assert!(s.file(f.number).is_err());
        assert!(s.hold(f.number, false).is_err());
        assert!(s.files().is_err());
        drop(s);
        let s = Store::open(&r.path().join("spool")).unwrap();
        assert_eq!(s.file(f.number).unwrap().state, State::Held);
    }
    #[test]
    fn corruption_duplicate_ids_cross_catalog_aliases_and_future_versions_fail_closed() {
        let (r, mut s) = fixture();
        file(&mut s, "one");
        drop(s);
        let path = r.path().join("spool/state.json");
        let bytes = fs::read(&path).unwrap();
        let original: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        for variant in 0..4 {
            let mut value = original.clone();
            match variant {
                0 => value["version"] = 99.into(),
                1 => {
                    let row = value["files"][0].clone();
                    value["files"].as_array_mut().unwrap().push(row);
                }
                2 => value["files"][0]["content"] = "corrupt".into(),
                _ => value["files"][0]["state"] = "Delivered".into(),
            };
            let bad = serde_json::to_vec(&value).unwrap();
            fs::write(&path, &bad).unwrap();
            assert!(Store::open(&r.path().join("spool")).is_err());
            assert_eq!(fs::read(&path).unwrap(), bad);
        }
        fs::write(&path, &bytes).unwrap();
        fs::hard_link(&path, r.path().join("alias")).unwrap();
        assert!(Store::open(&r.path().join("spool")).is_err());
        fs::remove_file(r.path().join("alias")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(Store::open(&r.path().join("spool")).is_err());
        let (other, other_store) = fixture();
        drop(other_store);
        fs::write(other.path().join("spool/state.json"), &bytes).unwrap();
        assert!(Store::open(&other.path().join("spool")).is_err());
    }
    #[test]
    fn identity_queue_rebinding_and_invalid_payloads_do_not_mutate() {
        let (r, mut s) = fixture();
        file(&mut s, "one");
        let bytes = fs::read(r.path().join("spool/state.json")).unwrap();
        let mut other = queue(1);
        other.name = "OTHER".into();
        assert!(
            s.admit(other, actor(1), "two", "REPORT", "valid", false)
                .is_err()
        );
        for text in ["", "bad\0text"] {
            assert!(
                s.admit(queue(1), actor(1), "two", "REPORT", text, false)
                    .is_err()
            );
        }
        assert!(
            s.admit(
                queue(1),
                actor(1),
                "two",
                "REPORT",
                &"x".repeat(65537),
                false
            )
            .is_err()
        );
        assert_eq!(fs::read(r.path().join("spool/state.json")).unwrap(), bytes);
        assert!(Store::open(&r.path().join("spool")).is_err());
    }
    #[test]
    fn registered_rename_requires_empty_stopped_queue_and_exact_history_hashes() {
        let (r, mut s) = fixture();
        let f = file(&mut s, "first");
        let previous = queue(1);
        let next = QueueRef {
            name: "RENAMED".into(),
            ..previous.clone()
        };
        let original = fs::read(r.path().join("spool/state.json")).unwrap();
        assert!(s.prepare_queue_rename(&previous, &next).is_err());
        s.cancel(f.number).unwrap();
        writer(&mut s);
        assert!(s.prepare_queue_rename(&previous, &next).is_err());
        s.stop_idle_writer("W1").unwrap();
        let (before, after) = s.prepare_queue_rename(&previous, &next).unwrap();
        assert!(
            s.recover_queue_rename(&previous, &next, &"0".repeat(64), &after)
                .is_err()
        );
        s.recover_queue_rename(&previous, &next, &before, &after)
            .unwrap();
        s.recover_queue_rename(&previous, &next, &before, &after)
            .unwrap();
        assert_eq!(
            s.queue(&previous.object_id).unwrap().unwrap().identity,
            next
        );
        assert_eq!(s.file(f.number).unwrap().state, State::Cancelled);
        assert!(Store::open_for_catalog_recovery(&r.path().join("spool")).is_err());
        drop(s);
        let mut s = Store::open_for_catalog_recovery(&r.path().join("spool")).unwrap();
        s.recover_queue_rename(&previous, &next, &before, &after)
            .unwrap();
        assert_ne!(
            fs::read(r.path().join("spool/state.json")).unwrap(),
            original
        );
        s.hold_queue(next.clone(), true).unwrap();
        assert!(
            s.recover_queue_rename(&previous, &next, &before, &after)
                .is_err()
        );
    }
    #[test]
    fn catalog_recovery_preserves_unrelated_running_writer_until_runtime_reconciliation() {
        let (r, mut s) = fixture();
        s.hold_queue(queue(1), false).unwrap();
        let other = queue(2);
        s.configure_writer_for_queue(
            "OTHER",
            other.clone(),
            actor(7),
            Destination::Synthetic {
                name: "SINK".into(),
            },
        )
        .unwrap();
        s.start_writer("OTHER").unwrap();
        let next = QueueRef {
            name: "RENAMED".into(),
            ..queue(1)
        };
        let (before, after) = s.prepare_queue_rename(&queue(1), &next).unwrap();
        drop(s);
        let mut s = Store::open_for_catalog_recovery(&r.path().join("spool")).unwrap();
        s.recover_queue_rename(&queue(1), &next, &before, &after)
            .unwrap();
        assert_eq!(s.writers().unwrap()[0].state, WriterState::Running);
        drop(s);
        let s = Store::open(&r.path().join("spool")).unwrap();
        assert_eq!(s.writers().unwrap()[0].state, WriterState::Interrupted);
    }
}

#[cfg(test)]
mod routing_tests;
