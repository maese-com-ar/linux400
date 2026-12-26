//! Bounded dedup/audit decisions after explicit administrative payload removal.
use super::{Acknowledgement, Actor, Inquiry, Kind, Source, invalid, text, token};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io;

pub(super) fn digest(value: &impl Serialize) -> io::Result<String> {
    let bytes = serde_json::to_vec(value).map_err(invalid)?;
    Ok(Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}
pub(super) fn valid_digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
pub(super) fn classified_digest(
    body: &str,
    kind: Kind,
    source: &Source,
    severity: u8,
) -> io::Result<String> {
    super::severity::validate(severity)?;
    if severity == 0 {
        return submission_digest(body, kind, source);
    }
    text(body, 4096)?;
    source.validate()?;
    digest(&("severity-v1", severity, kind, source, body))
}
pub(super) fn submission_digest(body: &str, kind: Kind, source: &Source) -> io::Result<String> {
    text(body, 4096)?;
    source.validate()?;
    digest(&(kind, source, body))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RetiredReply {
    pub actor: Actor,
    pub key: String,
    pub body_digest: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Retired {
    pub number: u64,
    pub queue_id: String,
    pub sender: Actor,
    pub key: String,
    pub kind: Kind,
    #[serde(default, skip_serializing_if = "super::severity::is_zero")]
    pub severity: u8,
    pub submission_digest: String,
    pub reply: Option<RetiredReply>,
    pub acknowledgement: Acknowledgement,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "super::timing::optional_millis"
    )]
    pub acknowledged_at_ms: Option<u64>,
    pub removal: Acknowledgement,
}
impl Retired {
    pub(super) fn from_message(message: &Inquiry, actor: Actor, key: &str) -> io::Result<Self> {
        Ok(Self {
            number: message.number,
            queue_id: message.queue_id.clone(),
            sender: message.sender.clone(),
            key: message.key.clone(),
            kind: message.kind,
            severity: message.severity,
            submission_digest: classified_digest(
                &message.text,
                message.kind,
                &message.source,
                message.severity,
            )?,
            reply: message
                .reply
                .as_ref()
                .map(|r| {
                    digest(&r.text).map(|body_digest| RetiredReply {
                        actor: r.actor.clone(),
                        key: r.key.clone(),
                        body_digest,
                    })
                })
                .transpose()?,
            acknowledgement: message
                .acknowledgement
                .clone()
                .ok_or_else(|| invalid("Confirm receipt before deleting message history"))?,
            acknowledged_at_ms: message.acknowledged_at_ms,
            removal: Acknowledgement {
                actor,
                key: key.into(),
            },
        })
    }
    pub(super) fn validate(&self) -> io::Result<()> {
        super::severity::validate(self.severity)?;
        if self.number == 0
            || !valid_digest(&self.submission_digest)
            || (self.kind == Kind::Inquiry) != self.reply.is_some()
        {
            return Err(invalid("Invalid retired message decision"));
        }
        token(&self.queue_id)?;
        self.sender.validate()?;
        token(&self.key)?;
        for decision in [&self.acknowledgement, &self.removal] {
            decision.actor.validate()?;
            token(&decision.key)?;
        }
        if let Some(reply) = &self.reply {
            reply.actor.validate()?;
            token(&reply.key)?;
            if !valid_digest(&reply.body_digest) {
                return Err(invalid("Invalid retired reply digest"));
            }
        }
        Ok(())
    }
    pub fn acknowledges(&self, actor: &Actor, key: &str) -> io::Result<bool> {
        actor.validate()?;
        token(key)?;
        Ok(self.acknowledgement.actor.uid == actor.uid
            && self.acknowledgement.actor.profile == actor.profile
            && self.acknowledgement.key == key)
    }
    pub fn replies(&self, actor: &Actor, key: &str, body: &str) -> io::Result<bool> {
        actor.validate()?;
        token(key)?;
        text(body, 2048)?;
        let Some(reply) = &self.reply else {
            return Ok(false);
        };
        if reply.actor.uid != actor.uid || reply.actor.profile != actor.profile || reply.key != key
        {
            return Ok(false);
        }
        Ok(digest(&body)? == reply.body_digest)
    }
}
