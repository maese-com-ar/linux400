//! Durable inquiry decisions for a trusted single-owner runtime.
//!
//! This core does not authenticate a caller, wait on a socket or resume a job.
//! The service must resolve a stable queue identity, bind actors to the peer,
//! and enforce send/reply/read authorities before exposing these operations.
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, OpenOptions},
    io::{self, Read},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};
const MAX_BYTES: u64 = 16 * 1024 * 1024;
const MAX_RECORDS: usize = 4096;
const QUEUE_CAPACITY: usize = 64;
fn invalid(message: impl ToString) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_string())
}
fn token(value: &str) -> io::Result<()> {
    if value.is_empty() || value.len() > 128 || !value.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(invalid("Invalid inquiry identity or idempotency key"));
    }
    Ok(())
}
fn text(value: &str, limit: usize) -> io::Result<()> {
    if value.is_empty()
        || value.len() > limit
        || value
            .chars()
            .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\t'))
    {
        return Err(invalid("Invalid message text"));
    }
    Ok(())
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Actor {
    pub uid: u32,
    pub profile: String,
    pub job: String,
}
impl Actor {
    fn validate(&self) -> io::Result<()> {
        token(&self.profile)?;
        token(&self.job)
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Reply {
    pub actor: Actor,
    pub key: String,
    pub text: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Inquiry {
    pub number: u64,
    pub queue_id: String,
    pub sender: Actor,
    pub key: String,
    pub text: String,
    pub reply: Option<Reply>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    version: u32,
    next_number: u64,
    inquiries: Vec<Inquiry>,
}
impl Default for Snapshot {
    fn default() -> Self {
        Self {
            version: 1,
            next_number: 1,
            inquiries: vec![],
        }
    }
}
impl Snapshot {
    fn validate(&self) -> io::Result<()> {
        if self.version != 1 || self.next_number == 0 || self.inquiries.len() > MAX_RECORDS {
            return Err(invalid("Invalid message snapshot version or capacity"));
        }
        let mut previous = 0;
        let mut keys = BTreeSet::new();
        let mut queues = BTreeMap::<&str, usize>::new();
        for message in &self.inquiries {
            if message.number <= previous || message.number >= self.next_number {
                return Err(invalid("Invalid or duplicate inquiry number"));
            }
            previous = message.number;
            token(&message.queue_id)?;
            token(&message.key)?;
            message.sender.validate()?;
            text(&message.text, 4096)?;
            if !keys.insert((&message.queue_id, message.sender.uid, &message.key)) {
                return Err(invalid("Duplicate inquiry idempotency key"));
            }
            let count = queues.entry(&message.queue_id).or_default();
            *count += 1;
            if *count > QUEUE_CAPACITY {
                return Err(invalid("Inquiry queue exceeds capacity"));
            }
            if let Some(reply) = &message.reply {
                reply.actor.validate()?;
                token(&reply.key)?;
                text(&reply.text, 2048)?;
            }
        }
        Ok(())
    }
}
pub struct Store {
    directory: PathBuf,
    _lease: File,
    state: Snapshot,
    poisoned: bool,
}
impl Store {
    pub fn open(directory: &Path) -> io::Result<Self> {
        match fs::DirBuilder::new().mode(0o700).create(directory) {
            Ok(()) => {
                File::open(
                    directory
                        .parent()
                        .ok_or_else(|| invalid("Missing parent"))?,
                )?
                .sync_all()?;
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
        let metadata = fs::symlink_metadata(directory)?;
        if !metadata.is_dir()
            || metadata.uid() != unsafe { libc::geteuid() }
            || metadata.mode() & 0o077 != 0
        {
            return Err(invalid(
                "Message directory must be private and service-owned",
            ));
        }
        let lease = crate::service::lock_catalog_root(directory)?;
        let path = directory.join("state.json");
        let state = match OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(&path)
        {
            Ok(file) => {
                let metadata = file.metadata()?;
                if !metadata.is_file()
                    || metadata.nlink() != 1
                    || metadata.uid() != unsafe { libc::geteuid() }
                    || metadata.mode() & 0o077 != 0
                    || metadata.len() > MAX_BYTES
                {
                    return Err(invalid("Unsafe or oversized message snapshot"));
                }
                let mut bytes = vec![];
                file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
                if bytes.len() as u64 > MAX_BYTES {
                    return Err(invalid("Oversized message snapshot"));
                }
                serde_json::from_slice(&bytes).map_err(invalid)?
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Snapshot::default(),
            Err(error) => return Err(error),
        };
        state.validate()?;
        let mut store = Self {
            directory: directory.into(),
            _lease: lease,
            state,
            poisoned: false,
        };
        if !path.exists() {
            store.install(store.state.clone())?;
        }
        Ok(store)
    }
    fn ready(&self) -> io::Result<()> {
        if self.poisoned {
            Err(invalid(
                "Uncertain message persistence; reopen after recovery",
            ))
        } else {
            Ok(())
        }
    }
    fn install_with(
        &mut self,
        candidate: Snapshot,
        writer: impl FnOnce(&Path, &[u8]) -> io::Result<()>,
    ) -> io::Result<()> {
        self.ready()?;
        candidate.validate()?;
        let bytes = serde_json::to_vec(&candidate).map_err(invalid)?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(invalid("Message snapshot capacity reached"));
        }
        if let Err(error) = writer(&self.directory.join("state.json"), &bytes) {
            self.poisoned = true;
            return Err(error);
        }
        self.state = candidate;
        Ok(())
    }
    fn install(&mut self, candidate: Snapshot) -> io::Result<()> {
        self.install_with(candidate, |path, bytes| {
            crate::persistence::atomic_write(path, bytes, 0o600)
        })
    }
    pub fn send(
        &mut self,
        queue_id: &str,
        sender: Actor,
        key: &str,
        body: &str,
    ) -> io::Result<Inquiry> {
        self.ready()?;
        token(queue_id)?;
        sender.validate()?;
        token(key)?;
        text(body, 4096)?;
        if let Some(existing) = self
            .state
            .inquiries
            .iter()
            .find(|m| m.queue_id == queue_id && m.sender.uid == sender.uid && m.key == key)
        {
            if existing.text != body || existing.sender.profile != sender.profile {
                return Err(invalid("Inquiry idempotency conflict"));
            }
            return Ok(existing.clone());
        }
        if self.state.inquiries.len() >= MAX_RECORDS
            || self
                .state
                .inquiries
                .iter()
                .filter(|m| m.queue_id == queue_id)
                .count()
                >= QUEUE_CAPACITY
        {
            return Err(invalid("Inquiry capacity reached; no automatic eviction"));
        }
        let next = self
            .state
            .next_number
            .checked_add(1)
            .ok_or_else(|| invalid("Inquiry number exhausted"))?;
        let inquiry = Inquiry {
            number: self.state.next_number,
            queue_id: queue_id.into(),
            sender,
            key: key.into(),
            text: body.into(),
            reply: None,
        };
        let mut candidate = self.state.clone();
        candidate.next_number = next;
        candidate.inquiries.push(inquiry.clone());
        self.install(candidate)?;
        Ok(inquiry)
    }
    pub fn answer(
        &mut self,
        number: u64,
        actor: Actor,
        key: &str,
        body: &str,
    ) -> io::Result<Inquiry> {
        self.ready()?;
        actor.validate()?;
        token(key)?;
        text(body, 2048)?;
        let index = self
            .state
            .inquiries
            .iter()
            .position(|m| m.number == number)
            .ok_or_else(|| invalid("Inquiry not found"))?;
        let current = &self.state.inquiries[index];
        if let Some(reply) = &current.reply {
            if reply.actor.uid == actor.uid
                && reply.actor.profile == actor.profile
                && reply.key == key
                && reply.text == body
            {
                return Ok(current.clone());
            }
            return Err(invalid("Inquiry already answered; reply is immutable"));
        }
        let mut candidate = self.state.clone();
        candidate.inquiries[index].reply = Some(Reply {
            actor,
            key: key.into(),
            text: body.into(),
        });
        let result = candidate.inquiries[index].clone();
        self.install(candidate)?;
        Ok(result)
    }
    pub fn get(&self, number: u64) -> io::Result<Option<&Inquiry>> {
        self.ready()?;
        Ok(self.state.inquiries.iter().find(|m| m.number == number))
    }
    pub fn queue(&self, queue_id: &str) -> io::Result<Vec<&Inquiry>> {
        self.ready()?;
        token(queue_id)?;
        Ok(self
            .state
            .inquiries
            .iter()
            .filter(|m| m.queue_id == queue_id)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn actor(uid: u32, job: &str) -> Actor {
        Actor {
            uid,
            profile: format!("USER{uid}"),
            job: job.into(),
        }
    }
    fn fixture() -> (tempfile::TempDir, Store) {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(&root.path().join("messages")).unwrap();
        (root, store)
    }
    #[test]
    fn send_retry_across_sessions_and_restart_preserves_original_identity() {
        let (root, mut store) = fixture();
        let message = store
            .send("queue-A", actor(1001, "job-A"), "request-A", "¿Continuar?")
            .unwrap();
        let retried = store
            .send("queue-A", actor(1001, "job-B"), "request-A", "¿Continuar?")
            .unwrap();
        assert_eq!(message, retried);
        drop(store);
        let mut reopened = Store::open(&root.path().join("messages")).unwrap();
        assert_eq!(
            reopened
                .send("queue-A", actor(1001, "job-C"), "request-A", "¿Continuar?")
                .unwrap(),
            message
        );
        assert_eq!(reopened.queue("queue-A").unwrap().len(), 1);
        assert!(
            reopened
                .get(message.number)
                .unwrap()
                .unwrap()
                .reply
                .is_none()
        );
    }
    #[test]
    fn reply_is_single_immutable_and_exact_retries_are_idempotent() {
        let (root, mut store) = fixture();
        let n = store
            .send("queue-A", actor(1001, "job-A"), "request-A", "Continue?")
            .unwrap()
            .number;
        let reply = store
            .answer(n, actor(1002, "operator-A"), "reply-A", "Yes")
            .unwrap();
        assert_eq!(
            store
                .answer(n, actor(1002, "operator-B"), "reply-A", "Yes")
                .unwrap(),
            reply
        );
        for (uid, key, body) in [
            (1003, "reply-A", "Yes"),
            (1002, "reply-B", "Yes"),
            (1002, "reply-A", "No"),
        ] {
            assert!(store.answer(n, actor(uid, "operator"), key, body).is_err());
        }
        drop(store);
        let mut reopened = Store::open(&root.path().join("messages")).unwrap();
        assert_eq!(reopened.get(n).unwrap().unwrap(), &reply);
        assert!(
            reopened
                .answer(n, actor(1002, "operator"), "reply-A", "No")
                .is_err()
        );
    }
    #[test]
    fn keys_are_scoped_to_uid_and_queue_identity_and_conflicts_do_not_mutate() {
        let (_root, mut store) = fixture();
        let first = store
            .send("queue-A", actor(1001, "job-A"), "key", "Original")
            .unwrap();
        assert!(
            store
                .send("queue-A", actor(1001, "job-B"), "key", "Changed")
                .is_err()
        );
        let second = store
            .send("queue-A", actor(1002, "job-B"), "key", "Original")
            .unwrap();
        let third = store
            .send("queue-B", actor(1001, "job-B"), "key", "Original")
            .unwrap();
        assert_eq!((first.number, second.number, third.number), (1, 2, 3));
        assert_eq!(store.get(1).unwrap().unwrap(), &first);
        assert_eq!(store.queue("queue-A").unwrap().len(), 2);
    }
    #[test]
    fn uncertain_persistence_stops_all_operations_and_recovery_deduplicates() {
        let (root, mut store) = fixture();
        let mut candidate = store.state.clone();
        candidate.next_number = 2;
        candidate.inquiries.push(Inquiry {
            number: 1,
            queue_id: "queue-A".into(),
            sender: actor(1001, "job-A"),
            key: "key".into(),
            text: "Continue?".into(),
            reply: None,
        });
        assert!(
            store
                .install_with(candidate, |path, bytes| {
                    crate::persistence::atomic_write(path, bytes, 0o600)?;
                    Err(io::Error::other(
                        "injected failure after durable replacement",
                    ))
                })
                .is_err()
        );
        assert!(store.get(1).is_err());
        assert!(store.queue("queue-A").is_err());
        assert!(
            store
                .send("queue-A", actor(1001, "job-A"), "other", "x")
                .is_err()
        );
        drop(store);
        let mut reopened = Store::open(&root.path().join("messages")).unwrap();
        assert_eq!(
            reopened
                .send("queue-A", actor(1001, "job-B"), "key", "Continue?")
                .unwrap()
                .number,
            1
        );
        assert_eq!(reopened.queue("queue-A").unwrap().len(), 1);
    }
    #[test]
    fn exclusive_owner_private_files_and_corrupt_snapshot_fail_closed() {
        let (root, store) = fixture();
        let path = root.path().join("messages");
        assert_eq!(
            fs::metadata(path.join("state.json")).unwrap().mode() & 0o777,
            0o600
        );
        assert!(Store::open(&path).is_err());
        drop(store);
        fs::write(path.join("state.json"), b"corrupt").unwrap();
        assert!(Store::open(&path).is_err());
        assert_eq!(fs::read(path.join("state.json")).unwrap(), b"corrupt");
    }
    #[test]
    fn capacity_validation_and_sequence_exhaustion_preserve_existing_messages() {
        let (_root, mut store) = fixture();
        for index in 0..QUEUE_CAPACITY {
            store
                .send(
                    "queue-A",
                    actor(1001, "job-A"),
                    &format!("key-{index}"),
                    "Pending",
                )
                .unwrap();
        }
        assert!(
            store
                .send("queue-A", actor(1001, "job-A"), "overflow", "Pending")
                .is_err()
        );
        assert_eq!(store.queue("queue-A").unwrap().len(), QUEUE_CAPACITY);
        assert!(
            store
                .send("queue-B", actor(1001, "job-A"), "overflow", "Pending")
                .is_ok()
        );
        store.state.next_number = u64::MAX;
        assert!(
            store
                .send("queue-B", actor(1001, "job-A"), "exhausted", "Pending")
                .is_err()
        );
        for (key, body) in [
            ("", "x"),
            ("has space", "x"),
            ("key", "\0"),
            ("key", "\u{1b}evil"),
        ] {
            assert!(
                store
                    .send("queue-B", actor(1001, "job-A"), key, body)
                    .is_err()
            );
        }
    }
    #[test]
    fn duplicate_records_keys_unknown_version_and_invalid_reply_are_rejected() {
        let (_root, mut store) = fixture();
        store
            .send("queue-A", actor(1001, "job-A"), "key", "Pending")
            .unwrap();
        let state = store.state.clone();
        let mut bad = state.clone();
        bad.inquiries.push(bad.inquiries[0].clone());
        assert!(bad.validate().is_err());
        let mut bad = state.clone();
        let mut duplicate_key = bad.inquiries[0].clone();
        duplicate_key.number = 2;
        bad.inquiries.push(duplicate_key);
        bad.next_number = 3;
        assert!(bad.validate().is_err());
        let mut bad = state.clone();
        bad.version = 2;
        assert!(bad.validate().is_err());
        let mut bad = state.clone();
        bad.next_number = 1;
        assert!(bad.validate().is_err());
        let mut bad = state;
        bad.inquiries[0].reply = Some(Reply {
            actor: actor(1002, "op"),
            key: "reply".into(),
            text: "\0".into(),
        });
        assert!(bad.validate().is_err());
    }
}
