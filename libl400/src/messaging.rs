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
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub enum Source {
    #[default]
    Inline,
    Definition {
        file_id: String,
        message_id: String,
    },
}
impl Source {
    fn validate(&self) -> io::Result<()> {
        if let Self::Definition {
            file_id,
            message_id,
        } = self
            && (file_id.len() != 32
                || !file_id
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
                || message_id.len() != 7
                || !message_id.as_bytes()[..3]
                    .iter()
                    .all(u8::is_ascii_uppercase)
                || !message_id.as_bytes()[3..].iter().all(u8::is_ascii_digit))
        {
            return Err(invalid("Invalid durable message definition source"));
        }
        Ok(())
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Inquiry {
    #[serde(default)]
    pub source: Source,
    #[serde(default)]
    pub kind: Kind,
    pub number: u64,
    pub queue_id: String,
    pub sender: Actor,
    pub key: String,
    pub text: String,
    pub reply: Option<Reply>,
}
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Inquiry,
    Informational,
    Diagnostic,
}
impl Inquiry {
    pub fn state(&self) -> &'static str {
        match self.kind {
            Kind::Informational => "INFO",
            Kind::Diagnostic => "DIAGNOSTIC",
            Kind::Inquiry if self.reply.is_some() => "ANSWERED",
            Kind::Inquiry => "PENDING",
        }
    }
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
            version: 3,
            next_number: 1,
            inquiries: vec![],
        }
    }
}
impl Snapshot {
    fn validate(&self) -> io::Result<()> {
        if !matches!(self.version, 1..=3)
            || self.next_number == 0
            || self.inquiries.len() > MAX_RECORDS
        {
            return Err(invalid("Invalid message snapshot version or capacity"));
        }
        let mut previous = 0;
        let mut keys = BTreeSet::new();
        let mut queues = BTreeMap::<&str, usize>::new();
        for message in &self.inquiries {
            message.source.validate()?;
            if (self.version < 3 && message.source != Source::Inline)
                || (self.version == 1 && message.kind != Kind::Inquiry)
                || (message.kind != Kind::Inquiry && message.reply.is_some())
            {
                return Err(invalid("Invalid message kind/version or reply"));
            }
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
fn decode_snapshot(bytes: &[u8]) -> io::Result<Snapshot> {
    // Check presence separately: the legacy serde default must never repair
    // a missing v2 kind into an inquiry. The final strict decode still rejects
    // duplicate/unknown fields; this small header ignores payload allocation.
    #[derive(Deserialize)]
    struct Header {
        version: u32,
        inquiries: Vec<KindHeader>,
    }
    #[derive(Deserialize)]
    struct KindHeader {
        kind: Option<Kind>,
        source: Option<Source>,
    }
    let header: Header = serde_json::from_slice(bytes).map_err(invalid)?;
    if header.inquiries.len() > MAX_RECORDS
        || (header.version >= 2 && header.inquiries.iter().any(|m| m.kind.is_none()))
        || (header.version == 3 && header.inquiries.iter().any(|m| m.source.is_none()))
    {
        return Err(invalid(
            "Message schema requires explicit kind/source within capacity",
        ));
    }
    serde_json::from_slice(bytes).map_err(invalid)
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
                decode_snapshot(&bytes)?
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
        if !path.exists() || store.state.version < 3 {
            store.state.version = 3;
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
        self.send_typed(queue_id, sender, key, body, Kind::Inquiry)
    }
    pub fn send_typed(
        &mut self,
        queue_id: &str,
        sender: Actor,
        key: &str,
        body: &str,
        kind: Kind,
    ) -> io::Result<Inquiry> {
        self.send_sourced(queue_id, sender, key, body, kind, Source::Inline)
    }
    pub fn send_sourced(
        &mut self,
        queue_id: &str,
        sender: Actor,
        key: &str,
        body: &str,
        kind: Kind,
        source: Source,
    ) -> io::Result<Inquiry> {
        self.ready()?;
        source.validate()?;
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
            if existing.text != body
                || existing.sender.profile != sender.profile
                || existing.kind != kind
                || existing.source != source
            {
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
            source,
            kind,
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
        if current.kind != Kind::Inquiry {
            return Err(invalid("Only inquiries accept replies"));
        }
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
    fn definition_provenance_recovers_and_replacement_retry_cannot_adopt() {
        let (root, mut store) = fixture();
        let source = Source::Definition {
            file_id: "a".repeat(32),
            message_id: "APP0001".into(),
        };
        let original = store
            .send_sourced(
                "queue-A",
                actor(1001, "old-job"),
                "definition",
                "Same body",
                Kind::Inquiry,
                source.clone(),
            )
            .unwrap();
        store
            .answer(original.number, actor(1002, "operator"), "reply", "Yes")
            .unwrap();
        let saved = store.get(original.number).unwrap().unwrap().clone();
        drop(store);
        let mut store = Store::open(&root.path().join("messages")).unwrap();
        assert_eq!(
            store
                .send_sourced(
                    "queue-A",
                    actor(1001, "new-job"),
                    "definition",
                    "Same body",
                    Kind::Inquiry,
                    source
                )
                .unwrap(),
            saved
        );
        for source in [
            Source::Inline,
            Source::Definition {
                file_id: "b".repeat(32),
                message_id: "APP0001".into(),
            },
            Source::Definition {
                file_id: "a".repeat(32),
                message_id: "APP0002".into(),
            },
        ] {
            assert!(
                store
                    .send_sourced(
                        "queue-A",
                        actor(1001, "new-job"),
                        "definition",
                        "Same body",
                        Kind::Inquiry,
                        source
                    )
                    .is_err()
            );
        }
        assert_eq!(store.queue("queue-A").unwrap(), vec![&saved]);
    }
    #[test]
    fn schema2_migration_preserves_typed_history_and_requires_explicit_schema3_source() {
        let (root, mut store) = fixture();
        for (key, kind) in [
            ("inquiry", Kind::Inquiry),
            ("info", Kind::Informational),
            ("diag", Kind::Diagnostic),
        ] {
            store
                .send_typed("queue-A", actor(1001, "old-job"), key, "Preserved", kind)
                .unwrap();
        }
        store
            .answer(1, actor(1002, "operator"), "reply", "Yes")
            .unwrap();
        let original = store.state.clone();
        let path = root.path().join("messages/state.json");
        let mut legacy = serde_json::to_value(&store.state).unwrap();
        legacy["version"] = serde_json::json!(2);
        for message in legacy["inquiries"].as_array_mut().unwrap() {
            message.as_object_mut().unwrap().remove("source");
        }
        drop(store);
        crate::persistence::atomic_write(&path, &serde_json::to_vec(&legacy).unwrap(), 0o600)
            .unwrap();
        let store = Store::open(&root.path().join("messages")).unwrap();
        assert_eq!(store.state.version, 3);
        assert_eq!(store.state.next_number, original.next_number);
        assert_eq!(store.state.inquiries, original.inquiries);
        let mut damaged = serde_json::to_value(&store.state).unwrap();
        damaged["inquiries"][0]
            .as_object_mut()
            .unwrap()
            .remove("source");
        assert!(decode_snapshot(&serde_json::to_vec(&damaged).unwrap()).is_err());
        damaged["inquiries"][0]["source"] = serde_json::Value::Null;
        assert!(decode_snapshot(&serde_json::to_vec(&damaged).unwrap()).is_err());
        for source in [
            Source::Definition {
                file_id: "FS:1:2".into(),
                message_id: "APP0001".into(),
            },
            Source::Definition {
                file_id: "a".repeat(32),
                message_id: "bad".into(),
            },
        ] {
            assert!(source.validate().is_err());
        }
        let encoded = serde_json::to_string(&store.state).unwrap();
        assert!(
            decode_snapshot(
                encoded
                    .replacen(
                        "\"source\":\"Inline\"",
                        "\"source\":\"Inline\",\"source\":\"Inline\"",
                        1
                    )
                    .as_bytes()
            )
            .is_err()
        );
    }
    #[test]
    fn schema2_missing_kind_is_corruption_and_duplicate_fields_still_fail() {
        let (_root, mut store) = fixture();
        store
            .send_typed(
                "queue-A",
                actor(1001, "job-A"),
                "info",
                "Notice",
                Kind::Informational,
            )
            .unwrap();
        let mut value = serde_json::to_value(&store.state).unwrap();
        value["version"] = serde_json::json!(2);
        value["inquiries"][0]
            .as_object_mut()
            .unwrap()
            .remove("kind");
        assert!(decode_snapshot(&serde_json::to_vec(&value).unwrap()).is_err());
        let valid = serde_json::to_string(&store.state).unwrap();
        assert!(
            decode_snapshot(
                valid
                    .replacen(
                        "\"kind\":\"Informational\"",
                        "\"kind\":\"Informational\",\"kind\":\"Inquiry\"",
                        1
                    )
                    .as_bytes()
            )
            .is_err()
        );
        assert_eq!(
            decode_snapshot(valid.as_bytes()).unwrap().inquiries,
            store.state.inquiries
        );
    }
    #[test]
    fn typed_messages_recover_without_reply_and_conflicting_retry_has_no_effect() {
        let (root, mut store) = fixture();
        for (key, kind, state) in [
            ("info", Kind::Informational, "INFO"),
            ("diag", Kind::Diagnostic, "DIAGNOSTIC"),
        ] {
            let message = store
                .send_typed("queue-A", actor(1001, "job-A"), key, "Preserved", kind)
                .unwrap();
            assert_eq!(message.state(), state);
            assert!(
                store
                    .answer(message.number, actor(1002, "operator"), "reply", "Yes")
                    .is_err()
            );
            assert!(
                store
                    .send("queue-A", actor(1001, "job-B"), key, "Preserved")
                    .is_err()
            );
            assert_eq!(
                store
                    .send_typed("queue-A", actor(1001, "job-B"), key, "Preserved", kind)
                    .unwrap(),
                message
            );
        }
        let records = store.state.inquiries.clone();
        drop(store);
        let recovered = Store::open(&root.path().join("messages")).unwrap();
        assert_eq!(recovered.state.inquiries, records);
        assert!(recovered.state.inquiries.iter().all(|m| m.reply.is_none()));
    }
    #[test]
    fn legacy_migration_preserves_inquiries_and_rejects_typed_legacy_or_impossible_reply() {
        let (root, mut store) = fixture();
        let original = store
            .send("queue-A", actor(1001, "job-A"), "legacy", "Pending")
            .unwrap();
        let path = root.path().join("messages/state.json");
        let mut legacy = serde_json::to_value(&store.state).unwrap();
        legacy["version"] = serde_json::json!(1);
        legacy["inquiries"][0]
            .as_object_mut()
            .unwrap()
            .remove("kind");
        drop(store);
        crate::persistence::atomic_write(&path, &serde_json::to_vec(&legacy).unwrap(), 0o600)
            .unwrap();
        let recovered = Store::open(&root.path().join("messages")).unwrap();
        assert_eq!(recovered.state.version, 3);
        assert_eq!(recovered.get(original.number).unwrap(), Some(&original));
        let mut invalid_legacy = recovered.state.clone();
        invalid_legacy.version = 1;
        invalid_legacy.inquiries[0].kind = Kind::Informational;
        assert!(invalid_legacy.validate().is_err());
        let mut invalid_reply = recovered.state.clone();
        invalid_reply.inquiries[0].kind = Kind::Diagnostic;
        invalid_reply.inquiries[0].reply = Some(Reply {
            actor: actor(1002, "operator"),
            key: "reply".into(),
            text: "Yes".into(),
        });
        assert!(invalid_reply.validate().is_err());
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
            source: Source::Inline,
            kind: Kind::Inquiry,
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
    fn full_mixed_history_retains_answers_sources_and_retries_after_reopen() {
        let (root, mut store) = fixture();
        let source = Source::Definition {
            file_id: "a".repeat(32),
            message_id: "APP0001".into(),
        };
        for index in 0..QUEUE_CAPACITY {
            let kind = [Kind::Inquiry, Kind::Informational, Kind::Diagnostic][index % 3];
            let message = store
                .send_sourced(
                    "queue-A",
                    actor(1001, "original-job"),
                    &format!("retained-{index}"),
                    "Retained history",
                    kind,
                    source.clone(),
                )
                .unwrap();
            if kind == Kind::Inquiry && index % 2 == 0 {
                store
                    .answer(
                        message.number,
                        actor(1002, "original-operator"),
                        &format!("answer-{index}"),
                        "Retained reply",
                    )
                    .unwrap();
            }
        }
        let history = store.state.inquiries.clone();
        let bytes = fs::read(root.path().join("messages/state.json")).unwrap();
        drop(store);
        let mut store = Store::open(&root.path().join("messages")).unwrap();
        assert_eq!(store.state.inquiries, history);
        for message in &history {
            assert_eq!(
                store
                    .send_sourced(
                        "queue-A",
                        actor(1001, "new-job"),
                        &message.key,
                        &message.text,
                        message.kind,
                        message.source.clone()
                    )
                    .unwrap(),
                *message
            );
            if let Some(reply) = &message.reply {
                assert_eq!(
                    store
                        .answer(
                            message.number,
                            actor(1002, "new-operator"),
                            &reply.key,
                            &reply.text
                        )
                        .unwrap(),
                    *message
                );
            }
        }
        assert!(
            store
                .send("queue-A", actor(1001, "new-job"), "overflow", "No eviction")
                .is_err()
        );
        assert!(
            store
                .send_sourced(
                    "queue-A",
                    actor(1001, "new-job"),
                    &history[0].key,
                    &history[0].text,
                    history[0].kind,
                    Source::Inline
                )
                .is_err()
        );
        assert_eq!(
            store
                .queue("queue-A")
                .unwrap()
                .into_iter()
                .cloned()
                .collect::<Vec<_>>(),
            history
        );
        assert_eq!(
            fs::read(root.path().join("messages/state.json")).unwrap(),
            bytes
        );
        let other = store
            .send(
                "queue-B",
                actor(1001, "new-job"),
                "other",
                "Independent queue",
            )
            .unwrap();
        assert_eq!(other.number, QUEUE_CAPACITY as u64 + 1);
        assert_eq!(store.queue("queue-A").unwrap().len(), QUEUE_CAPACITY);
    }

    fn retained_snapshot(body: &str) -> Snapshot {
        Snapshot {
            version: 3,
            next_number: MAX_RECORDS as u64 + 1,
            inquiries: (0..MAX_RECORDS)
                .map(|index| Inquiry {
                    source: Source::Inline,
                    kind: [Kind::Inquiry, Kind::Informational, Kind::Diagnostic][index % 3],
                    number: index as u64 + 1,
                    queue_id: format!("retained-queue-{}", index / QUEUE_CAPACITY),
                    sender: actor(1001, "original-job"),
                    key: format!("retained-{index}"),
                    text: body.into(),
                    reply: None,
                })
                .collect(),
        }
    }

    #[test]
    fn global_retained_history_limit_allows_reply_and_retry_without_eviction() {
        let (root, mut store) = fixture();
        let snapshot = retained_snapshot("Retained");
        snapshot.validate().unwrap();
        store.install(snapshot).unwrap();
        let original = store.get(1).unwrap().unwrap().clone();
        let before = fs::read(root.path().join("messages/state.json")).unwrap();
        assert!(
            store
                .send(
                    "new-empty-queue",
                    actor(1001, "new-job"),
                    "overflow",
                    "No eviction"
                )
                .is_err()
        );
        assert_eq!(
            store
                .send_typed(
                    &original.queue_id,
                    actor(1001, "new-job"),
                    &original.key,
                    &original.text,
                    original.kind
                )
                .unwrap(),
            original
        );
        assert_eq!(
            fs::read(root.path().join("messages/state.json")).unwrap(),
            before
        );
        let answered = store
            .answer(1, actor(1002, "operator"), "answer", "Still answerable")
            .unwrap();
        assert_eq!(answered.state(), "ANSWERED");
        let history = store.state.inquiries.clone();
        drop(store);
        let mut store = Store::open(&root.path().join("messages")).unwrap();
        assert_eq!(store.state.inquiries, history);
        assert_eq!(store.state.next_number, MAX_RECORDS as u64 + 1);
        assert!(store.queue("new-empty-queue").unwrap().is_empty());
        assert_eq!(
            store
                .answer(1, actor(1002, "new-operator"), "answer", "Still answerable")
                .unwrap(),
            answered
        );
        assert!(
            store
                .send(
                    "new-empty-queue",
                    actor(1001, "new-job"),
                    "overflow",
                    "No eviction"
                )
                .is_err()
        );
        assert_eq!(store.state.inquiries.len(), MAX_RECORDS);
    }

    #[test]
    fn encoded_history_limit_rejects_before_write_without_poison_or_sequence_loss() {
        let (root, mut store) = fixture();
        let original = store
            .send(
                "queue-A",
                actor(1001, "original-job"),
                "original",
                "Retained",
            )
            .unwrap();
        let bytes = fs::read(root.path().join("messages/state.json")).unwrap();
        // Legal text expands during JSON encoding; count/character limits alone
        // cannot guarantee the documented 16 MiB durable snapshot limit.
        let candidate = retained_snapshot(&"\t".repeat(4096));
        candidate.validate().unwrap();
        assert!(serde_json::to_vec(&candidate).unwrap().len() as u64 > MAX_BYTES);
        let error = store
            .install_with(candidate, |_, _| {
                panic!("Oversized history reached disk writer")
            })
            .unwrap_err();
        assert!(error.to_string().contains("snapshot capacity"));
        assert_eq!(
            fs::read(root.path().join("messages/state.json")).unwrap(),
            bytes
        );
        assert_eq!(
            store
                .send("queue-A", actor(1001, "new-job"), "original", "Retained")
                .unwrap(),
            original
        );
        let next = store
            .send("queue-A", actor(1001, "new-job"), "next", "Still writable")
            .unwrap();
        assert_eq!(next.number, original.number + 1);
        drop(store);
        let store = Store::open(&root.path().join("messages")).unwrap();
        assert_eq!(store.get(original.number).unwrap(), Some(&original));
        assert_eq!(store.get(next.number).unwrap(), Some(&next));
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
        bad.version = 4;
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
