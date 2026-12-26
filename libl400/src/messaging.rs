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
pub mod backup;
mod queue_references;
mod retention;
mod retired;
mod selection;
mod severity;
mod timing;
pub use retention::{RetentionDecision, RetentionPlan, RetentionPolicy};
pub use retired::{Retired, RetiredReply};
pub use selection::Selection;
const MAX_RETIRED: usize = 4096;
const MAX_BYTES: u64 = 16 * 1024 * 1024;
const MAX_RECORDS: usize = 4096;
const QUEUE_CAPACITY: usize = 64;
const VERSION: u32 = 9;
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
pub struct Acknowledgement {
    pub actor: Actor,
    pub key: String,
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
    DefinitionArguments {
        file_id: String,
        message_id: String,
        arguments: Vec<String>,
    },
}
impl Source {
    fn validate(&self) -> io::Result<()> {
        if let Self::Definition {
            file_id,
            message_id,
        }
        | Self::DefinitionArguments {
            file_id,
            message_id,
            ..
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
        if let Self::DefinitionArguments { arguments, .. } = self {
            crate::message_parameters::validate_arguments(arguments).map_err(invalid)?;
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
    #[serde(default, skip_serializing_if = "severity::is_zero")]
    pub severity: u8,
    pub number: u64,
    pub queue_id: String,
    pub sender: Actor,
    pub key: String,
    pub text: String,
    pub reply: Option<Reply>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acknowledgement: Option<Acknowledgement>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "timing::optional_millis"
    )]
    pub acknowledged_at_ms: Option<u64>,
}
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Inquiry,
    Informational,
    Diagnostic,
}
/// Typed message data; existing submission methods keep severity zero.
#[derive(Clone, Debug)]
pub struct MessageData {
    pub kind: Kind,
    pub source: Source,
    pub severity: u8,
}
impl MessageData {
    fn validate(&self) -> io::Result<()> {
        severity::validate(self.severity)?;
        self.source.validate()
    }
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    retired: Vec<Retired>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    retention: Vec<RetentionDecision>,
}
impl Default for Snapshot {
    fn default() -> Self {
        Self {
            version: VERSION,
            next_number: 1,
            inquiries: vec![],
            retired: vec![],
            retention: vec![],
        }
    }
}
impl Snapshot {
    fn validate(&self) -> io::Result<()> {
        retention::validate(self)?;
        if !matches!(self.version, 1..=VERSION)
            || self.next_number == 0
            || self.inquiries.len() > MAX_RECORDS
            || self.retired.len() > MAX_RETIRED
            || (self.version < 6 && !self.retired.is_empty())
        {
            return Err(invalid("Invalid message snapshot version or capacity"));
        }
        let mut previous = 0;
        let mut keys = BTreeSet::new();
        let mut queues = BTreeMap::<&str, usize>::new();
        for message in &self.inquiries {
            if message.acknowledged_at_ms.is_some()
                && (self.version < 8 || message.acknowledgement.is_none())
            {
                return Err(invalid("ACK time requires schema8 and an attended message"));
            }
            message.source.validate()?;
            severity::validate(message.severity)?;
            if self.version < 9 && message.severity != 0 {
                return Err(invalid("Message severity requires schema9"));
            }
            if (self.version < 4 && matches!(message.source, Source::DefinitionArguments { .. }))
                || (self.version < 3 && message.source != Source::Inline)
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
            if let Some(ack) = &message.acknowledgement {
                if self.version < 5 || (message.kind == Kind::Inquiry && message.reply.is_none()) {
                    return Err(invalid("Pending inquiries cannot be marked attended"));
                }
                ack.actor.validate()?;
                token(&ack.key)?;
            }
            if let Some(reply) = &message.reply {
                reply.actor.validate()?;
                token(&reply.key)?;
                text(&reply.text, 2048)?;
            }
        }
        let live_numbers: BTreeSet<_> = self.inquiries.iter().map(|m| m.number).collect();
        previous = 0;
        for message in &self.retired {
            if self.version < 9 && message.severity != 0 {
                return Err(invalid("Retired severity requires schema9"));
            }
            if self.version < 8 && message.acknowledged_at_ms.is_some() {
                return Err(invalid("Retired ACK time requires schema8"));
            }
            message.validate()?;
            if message.number <= previous
                || message.number >= self.next_number
                || live_numbers.contains(&message.number)
                || !keys.insert((&message.queue_id, message.sender.uid, &message.key))
            {
                return Err(invalid("Duplicate or invalid retired message identity"));
            }
            previous = message.number;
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
        #[serde(default, deserialize_with = "present")]
        retired: bool,
        #[serde(default, deserialize_with = "present")]
        retention: bool,
    }
    #[derive(Deserialize)]
    struct KindHeader {
        kind: Option<Kind>,
        source: Option<Source>,
        #[serde(default, deserialize_with = "present")]
        acknowledgement: bool,
    }
    fn present<'de, D: serde::Deserializer<'de>>(decoder: D) -> Result<bool, D::Error> {
        serde::de::IgnoredAny::deserialize(decoder).map(|_| true)
    }
    let header: Header = serde_json::from_slice(bytes).map_err(invalid)?;
    if (header.version < 7 && header.retention)
        || (header.version < 6 && header.retired)
        || (header.version < 5 && header.inquiries.iter().any(|m| m.acknowledgement))
        || header.inquiries.len() > MAX_RECORDS
        || (header.version >= 2 && header.inquiries.iter().any(|m| m.kind.is_none()))
        || (header.version >= 3 && header.inquiries.iter().any(|m| m.source.is_none()))
    {
        return Err(invalid(
            "Message schema requires explicit kind/source within capacity",
        ));
    }
    timing::validate_version(bytes, header.version)?;
    severity::validate_version(bytes, header.version)?;
    let snapshot: Snapshot = serde_json::from_slice(bytes).map_err(invalid)?;
    snapshot.validate()?;
    Ok(snapshot)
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
        if !path.exists() || store.state.version < VERSION {
            store.state.version = VERSION;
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
        self.send_classified(
            queue_id,
            sender,
            key,
            body,
            MessageData {
                kind,
                source,
                severity: 0,
            },
        )
    }
    pub fn send_classified(
        &mut self,
        queue_id: &str,
        sender: Actor,
        key: &str,
        body: &str,
        data: MessageData,
    ) -> io::Result<Inquiry> {
        self.ready()?;
        data.validate()?;
        let MessageData {
            kind,
            source,
            severity,
        } = data;

        token(queue_id)?;
        sender.validate()?;
        token(key)?;
        text(body, 4096)?;
        if self
            .retired_classified_submission(
                queue_id,
                &sender,
                key,
                body,
                &MessageData {
                    kind,
                    source: source.clone(),
                    severity,
                },
            )?
            .is_some()
        {
            return Err(invalid(
                "Message history removed; previous submission remains recorded",
            ));
        }
        if let Some(existing) = self
            .state
            .inquiries
            .iter()
            .find(|m| m.queue_id == queue_id && m.sender.uid == sender.uid && m.key == key)
        {
            if existing.text != body
                || existing.sender.profile != sender.profile
                || existing.kind != kind
                || existing.severity != severity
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
            severity,
            number: self.state.next_number,
            queue_id: queue_id.into(),
            sender,
            key: key.into(),
            text: body.into(),
            reply: None,
            acknowledgement: None,
            acknowledged_at_ms: None,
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
    pub fn acknowledge(
        &mut self,
        queue_id: &str,
        number: u64,
        actor: Actor,
        key: &str,
    ) -> io::Result<Inquiry> {
        self.acknowledge_with_clock(queue_id, number, actor, key, timing::unix_millis)
    }
    fn acknowledge_with_clock(
        &mut self,
        queue_id: &str,
        number: u64,
        actor: Actor,
        key: &str,
        clock: impl FnOnce() -> io::Result<u64>,
    ) -> io::Result<Inquiry> {
        self.ready()?;
        token(queue_id)?;
        actor.validate()?;
        token(key)?;
        let index = self
            .state
            .inquiries
            .iter()
            .position(|m| m.number == number)
            .ok_or_else(|| invalid("Message not found"))?;
        let current = &self.state.inquiries[index];
        if current.queue_id != queue_id {
            return Err(invalid("Message destination changed"));
        }
        if current.kind == Kind::Inquiry && current.reply.is_none() {
            return Err(invalid(
                "Reply to the pending inquiry before confirming receipt",
            ));
        }
        if let Some(ack) = &current.acknowledgement {
            if ack.actor.uid == actor.uid && ack.actor.profile == actor.profile && ack.key == key {
                return Ok(current.clone());
            }
            return Err(invalid(
                "Message already attended; original confirmation is preserved",
            ));
        }
        let mut candidate = self.state.clone();
        candidate.version = VERSION;
        candidate.inquiries[index].acknowledgement = Some(Acknowledgement {
            actor,
            key: key.into(),
        });
        candidate.inquiries[index].acknowledged_at_ms = Some(clock()?);
        let result = candidate.inquiries[index].clone();
        self.install(candidate)?;
        Ok(result)
    }
    pub fn retired(&self, number: u64) -> io::Result<Option<&Retired>> {
        self.ready()?;
        Ok(self.state.retired.iter().find(|m| m.number == number))
    }
    pub fn retired_submission(
        &self,
        queue_id: &str,
        actor: &Actor,
        key: &str,
        body: &str,
        kind: Kind,
        source: &Source,
    ) -> io::Result<Option<&Retired>> {
        self.retired_classified_submission(
            queue_id,
            actor,
            key,
            body,
            &MessageData {
                kind,
                source: source.clone(),
                severity: 0,
            },
        )
    }
    pub fn retired_classified_submission(
        &self,
        queue_id: &str,
        actor: &Actor,
        key: &str,
        body: &str,
        data: &MessageData,
    ) -> io::Result<Option<&Retired>> {
        self.ready()?;
        data.validate()?;
        token(queue_id)?;
        actor.validate()?;
        token(key)?;
        let hash = retired::classified_digest(body, data.kind, &data.source, data.severity)?;
        if let Some(message) = self
            .state
            .retired
            .iter()
            .find(|m| m.queue_id == queue_id && m.sender.uid == actor.uid && m.key == key)
        {
            if message.sender.profile != actor.profile
                || message.submission_digest != hash
                || message.severity != data.severity
            {
                return Err(invalid("Retired message submission conflict"));
            }
            return Ok(Some(message));
        }
        Ok(None)
    }
    pub fn retire(
        &mut self,
        queue_id: &str,
        number: u64,
        actor: Actor,
        key: &str,
    ) -> io::Result<Retired> {
        self.ready()?;
        token(queue_id)?;
        actor.validate()?;
        token(key)?;
        if let Some(message) = self.retired(number)? {
            if message.queue_id == queue_id
                && message.removal.actor.uid == actor.uid
                && message.removal.actor.profile == actor.profile
                && message.removal.key == key
            {
                return Ok(message.clone());
            }
            return Err(invalid(
                "Message already removed; original administrative decision is preserved",
            ));
        }
        if self.state.retired.len() >= MAX_RETIRED {
            return Err(invalid(
                "Administrative history capacity reached; no automatic forgetting",
            ));
        }
        let index = self
            .state
            .inquiries
            .iter()
            .position(|m| m.number == number)
            .ok_or_else(|| invalid("Message not found"))?;
        let current = &self.state.inquiries[index];
        if current.queue_id != queue_id {
            return Err(invalid("Message destination changed"));
        }
        let retired = Retired::from_message(current, actor, key)?;
        let mut candidate = self.state.clone();
        candidate.version = VERSION;
        candidate.inquiries.remove(index);
        candidate.retired.push(retired.clone());
        candidate.retired.sort_by_key(|m| m.number);
        self.install(candidate)?;
        Ok(retired)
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
    #[test]
    fn administrative_removal_discards_content_preserves_audit_and_retries_after_restart() {
        let (root, mut store) = fixture();
        for (index, kind) in [Kind::Informational, Kind::Diagnostic, Kind::Inquiry]
            .into_iter()
            .enumerate()
        {
            let original = store
                .send_typed(
                    "queue",
                    actor(1001, "sender-original"),
                    &format!("send-{index}"),
                    "private-body-José",
                    kind,
                )
                .unwrap();
            if kind == Kind::Inquiry {
                store
                    .answer(
                        original.number,
                        actor(1002, "reply-original"),
                        "reply",
                        "private-reply-東京",
                    )
                    .unwrap();
            }
            store
                .acknowledge("queue", original.number, actor(1002, "ack-original"), "ack")
                .unwrap();
            let removed = store
                .retire(
                    "queue",
                    original.number,
                    actor(1003, "admin-original"),
                    "remove",
                )
                .unwrap();
            assert_eq!(removed.removal.actor.job, "admin-original");
            assert_eq!(removed.acknowledgement.actor.job, "ack-original");
            assert!(store.get(original.number).unwrap().is_none());
            assert_eq!(
                store
                    .retired_submission(
                        "queue",
                        &actor(1001, "new-job"),
                        &format!("send-{index}"),
                        "private-body-José",
                        kind,
                        &Source::Inline
                    )
                    .unwrap(),
                Some(&removed)
            );
            assert!(
                removed
                    .acknowledges(&actor(1002, "new-job"), "ack")
                    .unwrap()
            );
            if kind == Kind::Inquiry {
                assert!(
                    removed
                        .replies(&actor(1002, "new-job"), "reply", "private-reply-東京")
                        .unwrap()
                );
                assert!(
                    !removed
                        .replies(&actor(1002, "new-job"), "reply", "different")
                        .unwrap()
                );
            }
        }
        let bytes = fs::read(root.path().join("messages/state.json")).unwrap();
        let json = String::from_utf8(bytes).unwrap();
        assert!(!json.contains("private-body-José") && !json.contains("private-reply-東京"));
        drop(store);
        let mut recovered = Store::open(&root.path().join("messages")).unwrap();
        assert!(recovered.queue("queue").unwrap().is_empty());
        for number in 1..=3 {
            assert_eq!(
                recovered
                    .retire("queue", number, actor(1003, "restart"), "remove")
                    .unwrap()
                    .removal
                    .actor
                    .job,
                "admin-original"
            );
        }
    }
    #[test]
    fn retired_submission_hash_keeps_argument_vectors_distinct_and_never_readmits_key() {
        let (root, mut store) = fixture();
        let source = Source::DefinitionArguments {
            file_id: "a".repeat(32),
            message_id: "APP0001".into(),
            arguments: vec!["a".into(), "bc".into()],
        };
        store
            .send_sourced(
                "queue",
                actor(1001, "original"),
                "send",
                "abc",
                Kind::Informational,
                source.clone(),
            )
            .unwrap();
        store
            .acknowledge("queue", 1, actor(1002, "op"), "ack")
            .unwrap();
        store
            .retire("queue", 1, actor(1003, "admin"), "remove")
            .unwrap();
        let changed = Source::DefinitionArguments {
            file_id: "a".repeat(32),
            message_id: "APP0001".into(),
            arguments: vec!["ab".into(), "c".into()],
        };
        let before = fs::read(root.path().join("messages/state.json")).unwrap();
        assert!(
            store
                .retired_submission(
                    "queue",
                    &actor(1001, "retry"),
                    "send",
                    "abc",
                    Kind::Informational,
                    &source
                )
                .unwrap()
                .is_some()
        );
        assert!(
            store
                .retired_submission(
                    "queue",
                    &actor(1001, "retry"),
                    "send",
                    "abc",
                    Kind::Informational,
                    &changed
                )
                .is_err()
        );
        assert!(
            store
                .send_sourced(
                    "queue",
                    actor(1001, "retry"),
                    "send",
                    "abc",
                    Kind::Informational,
                    source
                )
                .is_err()
        );
        assert_eq!(
            fs::read(root.path().join("messages/state.json")).unwrap(),
            before
        );
    }
    #[test]
    fn removal_rejects_unattended_and_conflicting_actor_key_or_destination_without_effect() {
        let (root, mut store) = fixture();
        store
            .send_typed(
                "queue",
                actor(1001, "sender"),
                "send",
                "Info",
                Kind::Informational,
            )
            .unwrap();
        let path = root.path().join("messages/state.json");
        let before = fs::read(&path).unwrap();
        assert!(
            store
                .retire("queue", 1, actor(1003, "admin"), "remove")
                .is_err()
        );
        assert_eq!(fs::read(&path).unwrap(), before);
        store
            .acknowledge("queue", 1, actor(1002, "op"), "ack")
            .unwrap();
        assert!(
            store
                .retire("replacement", 1, actor(1003, "admin"), "remove")
                .is_err()
        );
        store
            .retire("queue", 1, actor(1003, "admin"), "remove")
            .unwrap();
        let before = fs::read(&path).unwrap();
        for (queue, uid, key) in [
            ("replacement", 1003, "remove"),
            ("queue", 1004, "remove"),
            ("queue", 1003, "different"),
        ] {
            assert!(store.retire(queue, 1, actor(uid, "new-job"), key).is_err());
            assert_eq!(fs::read(&path).unwrap(), before);
        }
    }
    #[test]
    fn removal_releases_one_live_slot_without_reusing_number_or_forgetting_old_submission() {
        let (_root, mut store) = fixture();
        for index in 0..QUEUE_CAPACITY {
            store
                .send_typed(
                    "queue",
                    actor(1001, "sender"),
                    &format!("send-{index}"),
                    "Info",
                    Kind::Informational,
                )
                .unwrap();
        }
        store
            .acknowledge("queue", 1, actor(1002, "op"), "ack")
            .unwrap();
        store
            .retire("queue", 1, actor(1003, "admin"), "remove")
            .unwrap();
        let new = store
            .send_typed(
                "queue",
                actor(1001, "sender"),
                "new",
                "Info",
                Kind::Informational,
            )
            .unwrap();
        assert_eq!(new.number, QUEUE_CAPACITY as u64 + 1);
        assert_eq!(store.queue("queue").unwrap().len(), QUEUE_CAPACITY);
        assert!(
            store
                .retired_submission(
                    "queue",
                    &actor(1001, "retry"),
                    "send-0",
                    "Info",
                    Kind::Informational,
                    &Source::Inline
                )
                .unwrap()
                .is_some()
        );
    }
    #[test]
    fn tombstone_capacity_rejects_removal_without_forgetting_or_poisoning() {
        let (root, mut store) = fixture();
        store
            .send_typed(
                "queue",
                actor(1001, "sender"),
                "base",
                "Info",
                Kind::Informational,
            )
            .unwrap();
        store
            .acknowledge("queue", 1, actor(1002, "op"), "ack")
            .unwrap();
        let template = Retired::from_message(
            store.get(1).unwrap().unwrap(),
            actor(1003, "admin"),
            "remove",
        )
        .unwrap();
        let mut candidate = store.state.clone();
        candidate.inquiries[0].number = MAX_RETIRED as u64 + 1;
        candidate.inquiries[0].key = "remaining".into();
        candidate.next_number = MAX_RETIRED as u64 + 2;
        candidate.retired = (0..MAX_RETIRED)
            .map(|i| Retired {
                number: i as u64 + 1,
                key: format!("retired-{i}"),
                ..template.clone()
            })
            .collect();
        store.install(candidate).unwrap();
        let before = fs::read(root.path().join("messages/state.json")).unwrap();
        assert!(
            store
                .retire(
                    "queue",
                    MAX_RETIRED as u64 + 1,
                    actor(1003, "admin"),
                    "remove"
                )
                .is_err()
        );
        assert_eq!(
            fs::read(root.path().join("messages/state.json")).unwrap(),
            before
        );
        assert_eq!(store.queue("queue").unwrap().len(), 1);
    }
    #[test]
    fn schema6_migrates_v5_and_rejects_duplicate_cross_state_identity_and_bad_digest() {
        let (root, mut store) = fixture();
        store
            .send_typed(
                "queue",
                actor(1001, "sender"),
                "send",
                "Info",
                Kind::Informational,
            )
            .unwrap();
        store
            .acknowledge("queue", 1, actor(1002, "op"), "ack")
            .unwrap();
        let path = root.path().join("messages/state.json");
        let mut old: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        old["version"] = serde_json::json!(5);
        old["inquiries"][0]
            .as_object_mut()
            .unwrap()
            .remove("acknowledged_at_ms");
        drop(store);
        crate::persistence::atomic_write(&path, &serde_json::to_vec(&old).unwrap(), 0o600).unwrap();
        let mut store = Store::open(&root.path().join("messages")).unwrap();
        assert_eq!(store.state.version, VERSION);
        old["retired"] = serde_json::json!([]);
        assert!(decode_snapshot(&serde_json::to_vec(&old).unwrap()).is_err());
        let original = store.get(1).unwrap().unwrap().clone();
        store
            .retire("queue", 1, actor(1003, "admin"), "remove")
            .unwrap();
        let mut bad = store.state.clone();
        bad.inquiries.push(original);
        assert!(bad.validate().is_err());
        let mut bad = store.state.clone();
        bad.retired[0].submission_digest = "G".repeat(64);
        assert!(bad.validate().is_err());
        let mut bad = store.state.clone();
        bad.next_number = 1;
        assert!(bad.validate().is_err());
    }
    #[test]
    fn uncertain_removal_recovery_deduplicates_administrative_decision() {
        let (root, mut store) = fixture();
        store
            .send_typed(
                "queue",
                actor(1001, "sender"),
                "send",
                "private-payload",
                Kind::Informational,
            )
            .unwrap();
        store
            .acknowledge("queue", 1, actor(1002, "op"), "ack")
            .unwrap();
        let retired = Retired::from_message(
            store.get(1).unwrap().unwrap(),
            actor(1003, "original-admin"),
            "remove",
        )
        .unwrap();
        let mut candidate = store.state.clone();
        candidate.inquiries.clear();
        candidate.retired.push(retired.clone());
        assert!(
            store
                .install_with(candidate, |path, bytes| {
                    crate::persistence::atomic_write(path, bytes, 0o600)?;
                    Err(io::Error::other(
                        "injected failure after retirement replacement",
                    ))
                })
                .is_err()
        );
        assert!(store.retired(1).is_err());
        assert!(
            store
                .retire("queue", 1, actor(1003, "retry"), "remove")
                .is_err()
        );
        drop(store);
        let mut recovered = Store::open(&root.path().join("messages")).unwrap();
        assert_eq!(
            recovered
                .retire("queue", 1, actor(1003, "retry"), "remove")
                .unwrap(),
            retired
        );
    }
    #[test]
    fn receipt_confirmation_preserves_history_original_actor_and_retries_after_restart() {
        let (root, mut store) = fixture();
        for (index, kind) in [Kind::Informational, Kind::Diagnostic, Kind::Inquiry]
            .into_iter()
            .enumerate()
        {
            let key = format!("send-{index}");
            let original = store
                .send_typed("queue", actor(1001, "original"), &key, "José 東京", kind)
                .unwrap();
            if kind == Kind::Inquiry {
                store
                    .answer(
                        original.number,
                        actor(1002, "reply-original"),
                        "reply",
                        "Proceed ✓",
                    )
                    .unwrap();
            }
            let attended = store
                .acknowledge("queue", original.number, actor(1002, "ack-original"), "ack")
                .unwrap();
            assert_eq!(attended.text, original.text);
            assert_eq!(attended.sender, original.sender);
            assert_eq!(attended.source, original.source);
            assert_eq!(
                store
                    .acknowledge("queue", original.number, actor(1002, "new-session"), "ack")
                    .unwrap(),
                attended
            );
            assert_eq!(
                store
                    .send_typed("queue", actor(1001, "new-session"), &key, "José 東京", kind)
                    .unwrap(),
                attended
            );
            if kind == Kind::Inquiry {
                assert_eq!(
                    store
                        .answer(
                            original.number,
                            actor(1002, "new-session"),
                            "reply",
                            "Proceed ✓"
                        )
                        .unwrap()
                        .reply,
                    attended.reply
                );
            }
        }
        drop(store);
        let mut recovered = Store::open(&root.path().join("messages")).unwrap();
        assert_eq!(recovered.queue("queue").unwrap().len(), 3);
        for number in 1..=3 {
            let message = recovered
                .acknowledge("queue", number, actor(1002, "restart"), "ack")
                .unwrap();
            assert_eq!(message.acknowledgement.unwrap().actor.job, "ack-original");
        }
    }
    #[test]
    fn pending_wrong_destination_and_conflicting_confirmations_leave_bytes_unchanged() {
        let (root, mut store) = fixture();
        let message = store
            .send("queue", actor(1001, "sender"), "send", "Pending")
            .unwrap();
        let path = root.path().join("messages/state.json");
        let before = fs::read(&path).unwrap();
        assert!(
            store
                .acknowledge("queue", message.number, actor(1002, "op"), "ack")
                .is_err()
        );
        assert_eq!(fs::read(&path).unwrap(), before);
        store
            .answer(message.number, actor(1002, "op"), "reply", "Yes")
            .unwrap();
        store
            .acknowledge("queue", message.number, actor(1002, "op"), "ack")
            .unwrap();
        let before = fs::read(&path).unwrap();
        for (queue, uid, key) in [
            ("replaced", 1002, "ack"),
            ("queue", 1003, "ack"),
            ("queue", 1002, "different"),
            ("queue", 1002, ""),
        ] {
            assert!(
                store
                    .acknowledge(queue, message.number, actor(uid, "new"), key)
                    .is_err()
            );
            assert_eq!(fs::read(&path).unwrap(), before);
        }
    }
    #[test]
    fn acknowledgement_schema_migrates_v4_but_rejects_downgrade_and_pending_forgery() {
        let (root, mut store) = fixture();
        store
            .send("queue", actor(1001, "sender"), "send", "Pending")
            .unwrap();
        let path = root.path().join("messages/state.json");
        let mut legacy: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        legacy["version"] = serde_json::json!(4);
        let original = store.get(1).unwrap().unwrap().clone();
        drop(store);
        crate::persistence::atomic_write(&path, &serde_json::to_vec(&legacy).unwrap(), 0o600)
            .unwrap();
        let recovered = Store::open(&root.path().join("messages")).unwrap();
        assert_eq!(recovered.state.version, VERSION);
        assert_eq!(recovered.get(1).unwrap().unwrap(), &original);
        legacy["inquiries"][0]["acknowledgement"] = serde_json::Value::Null;
        assert!(decode_snapshot(&serde_json::to_vec(&legacy).unwrap()).is_err());
        legacy["version"] = serde_json::json!(5);
        legacy["inquiries"][0]["acknowledgement"] = serde_json::to_value(Acknowledgement {
            actor: actor(1002, "op"),
            key: "ack".into(),
        })
        .unwrap();
        assert!(decode_snapshot(&serde_json::to_vec(&legacy).unwrap()).is_err());
        legacy["inquiries"][0]["kind"] = serde_json::json!("Informational");
        assert!(decode_snapshot(&serde_json::to_vec(&legacy).unwrap()).is_ok());
        legacy["inquiries"][0]["acknowledgement"]["key"] = serde_json::json!("");
        assert!(decode_snapshot(&serde_json::to_vec(&legacy).unwrap()).is_err());
    }
    #[test]
    fn uncertain_acknowledgement_write_poison_blocks_retries_and_recovers_original_audit() {
        let (root, mut store) = fixture();
        store
            .send_typed(
                "queue",
                actor(1001, "sender"),
                "send",
                "Info",
                Kind::Informational,
            )
            .unwrap();
        let mut candidate = store.state.clone();
        candidate.inquiries[0].acknowledgement = Some(Acknowledgement {
            actor: actor(1002, "first"),
            key: "ack".into(),
        });
        assert!(
            store
                .install_with(candidate, |path, bytes| {
                    crate::persistence::atomic_write(path, bytes, 0o600)?;
                    Err(io::Error::other("injected uncertainty after replacement"))
                })
                .is_err()
        );
        assert!(
            store
                .acknowledge("queue", 1, actor(1002, "retry"), "ack")
                .is_err()
        );
        drop(store);
        let mut recovered = Store::open(&root.path().join("messages")).unwrap();
        let message = recovered
            .acknowledge("queue", 1, actor(1002, "retry"), "ack")
            .unwrap();
        assert_eq!(message.acknowledgement.unwrap().actor.job, "first");
    }
    #[test]
    fn attended_history_still_counts_toward_capacity_without_eviction() {
        let (root, mut store) = fixture();
        for index in 0..QUEUE_CAPACITY {
            store
                .send_typed(
                    "queue",
                    actor(1001, "sender"),
                    &format!("send-{index}"),
                    "Info",
                    Kind::Informational,
                )
                .unwrap();
        }
        store
            .acknowledge("queue", 1, actor(1002, "op"), "ack")
            .unwrap();
        let before = fs::read(root.path().join("messages/state.json")).unwrap();
        assert!(
            store
                .send_typed(
                    "queue",
                    actor(1001, "sender"),
                    "overflow",
                    "Info",
                    Kind::Informational
                )
                .is_err()
        );
        assert_eq!(store.queue("queue").unwrap().len(), QUEUE_CAPACITY);
        assert_eq!(
            fs::read(root.path().join("messages/state.json")).unwrap(),
            before
        );
    }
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
        assert_eq!(store.state.version, VERSION);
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
        assert_eq!(recovered.state.version, VERSION);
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
            severity: 0,
            kind: Kind::Inquiry,
            number: 1,
            queue_id: "queue-A".into(),
            sender: actor(1001, "job-A"),
            key: "key".into(),
            text: "Continue?".into(),
            reply: None,
            acknowledgement: None,
            acknowledged_at_ms: None,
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

    #[test]
    fn parameter_source_retries_compare_arguments_and_survive_restart() {
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("messages");
        let mut store = Store::open(&directory).unwrap();
        let source = Source::DefinitionArguments {
            file_id: "a".repeat(32),
            message_id: "APP0001".into(),
            arguments: vec!["a".into(), "bc".into()],
        };
        let sent = store
            .send_sourced(
                "queue",
                actor(1000, "utf8-job"),
                "utf8",
                "abc",
                Kind::Informational,
                source.clone(),
            )
            .unwrap();
        drop(store);
        let mut store = Store::open(&directory).unwrap();
        assert_eq!(store.get(sent.number).unwrap().unwrap().source, source);
        assert_eq!(
            store
                .send_sourced(
                    "queue",
                    actor(1000, "utf8-job"),
                    "utf8",
                    "abc",
                    Kind::Informational,
                    source.clone()
                )
                .unwrap()
                .number,
            sent.number
        );
        let changed = Source::DefinitionArguments {
            file_id: "a".repeat(32),
            message_id: "APP0001".into(),
            arguments: vec!["ab".into(), "c".into()],
        };
        let before = fs::read(directory.join("state.json")).unwrap();
        assert!(
            store
                .send_sourced(
                    "queue",
                    actor(1000, "utf8-job"),
                    "utf8",
                    "abc",
                    Kind::Informational,
                    changed
                )
                .is_err()
        );
        assert_eq!(fs::read(directory.join("state.json")).unwrap(), before);
        let mut legacy: serde_json::Value = serde_json::from_slice(&before).unwrap();
        legacy["version"] = serde_json::json!(3);
        assert!(decode_snapshot(&serde_json::to_vec(&legacy).unwrap()).is_err());
        legacy["version"] = serde_json::json!(4);
        legacy["inquiries"][0]
            .as_object_mut()
            .unwrap()
            .remove("source");
        assert!(decode_snapshot(&serde_json::to_vec(&legacy).unwrap()).is_err());
    }

    #[test]
    fn version_three_static_source_migrates_without_reinterpreting_text() {
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("messages");
        let mut store = Store::open(&directory).unwrap();
        let sent = store
            .send_sourced(
                "queue",
                actor(1000, "job"),
                "literal",
                "literal {1}",
                Kind::Informational,
                Source::Definition {
                    file_id: "a".repeat(32),
                    message_id: "APP0001".into(),
                },
            )
            .unwrap();
        drop(store);
        let path = directory.join("state.json");
        let mut legacy: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        legacy["version"] = serde_json::json!(3);
        crate::persistence::atomic_write(&path, &serde_json::to_vec(&legacy).unwrap(), 0o600)
            .unwrap();
        let store = Store::open(&directory).unwrap();
        assert_eq!(store.state.version, VERSION);
        assert_eq!(store.get(sent.number).unwrap().unwrap(), &sent);
    }

    fn retained_snapshot(body: &str) -> Snapshot {
        Snapshot {
            version: 3,
            next_number: MAX_RECORDS as u64 + 1,
            retired: vec![],
            retention: vec![],
            inquiries: (0..MAX_RECORDS)
                .map(|index| Inquiry {
                    source: Source::Inline,
                    severity: 0,
                    kind: [Kind::Inquiry, Kind::Informational, Kind::Diagnostic][index % 3],
                    number: index as u64 + 1,
                    queue_id: format!("retained-queue-{}", index / QUEUE_CAPACITY),
                    sender: actor(1001, "original-job"),
                    key: format!("retained-{index}"),
                    text: body.into(),
                    reply: None,
                    acknowledgement: None,
                    acknowledged_at_ms: None,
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
        bad.version = VERSION + 1;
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
