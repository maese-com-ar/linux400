//! Opt-in, pure authority contract. No xattrs, migration activation, or peer authentication.
//! Callers must obtain owner/private/group decisions from authenticated object resolution.
use crate::auth::L400Authority;
use serde::{Deserialize, Serialize};

const OBJOPR: u16 = 1;
const READ: u16 = 2;
const EXECUTE: u16 = 4;
const ADD: u16 = 8;
const UPDATE: u16 = 16;
const DELETE: u16 = 32;
const MANAGE: u16 = 64;
const EXIST: u16 = 128;
const ALTER: u16 = 256;
const REFERENCE: u16 = 512;
const USE: u16 = OBJOPR | READ | EXECUTE;
const CHANGE: u16 = USE | ADD | UPDATE | DELETE;
const ALL: u16 = CHANGE | MANAGE | EXIST | ALTER | REFERENCE;

/// Versioned explicit grant; zero rights represents explicit EXCLUDE.
/// Fields stay private: unknown bits and versions cannot enter the evaluator.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Grant {
    version: u8,
    rights: u16,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WireGrant {
    version: u8,
    rights: u16,
}

impl<'de> Deserialize<'de> for Grant {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let wire = WireGrant::deserialize(deserializer)?;
        if wire.version != 1 || wire.rights & !ALL != 0 {
            return Err(serde::de::Error::custom("unsupported authority contract"));
        }
        Ok(Self {
            version: 1,
            rights: wire.rights,
        })
    }
}

impl Grant {
    pub fn legacy(authority: L400Authority) -> Self {
        Self {
            version: 1,
            rights: match authority {
                L400Authority::Exclude => 0,
                L400Authority::Use => USE,
                L400Authority::Change => CHANGE,
                L400Authority::All => ALL,
            },
        }
    }

    /// Grant `*OBJOPR` and `*ADD` on the queue without granting read or reply access.
    pub fn message_sender() -> Self {
        Self {
            version: 1,
            rights: OBJOPR | ADD,
        }
    }

    /// Validated rights bitset, for administrative inspection without widening its projection.
    pub fn rights(self) -> u16 {
        self.rights
    }

    pub fn permits(self, operation: Operation) -> bool {
        let required = match operation {
            Operation::Read => OBJOPR | READ,
            Operation::Execute => OBJOPR | EXECUTE,
            Operation::Add | Operation::SendMessage => OBJOPR | ADD,
            Operation::Update => OBJOPR | UPDATE,
            Operation::Delete => OBJOPR | DELETE,
            // Preserve the legacy USE aggregate when applying IBM's USE + ADD/DLT rule.
            Operation::ReplyMessage => USE | ADD,
            Operation::RemoveMessage => USE | DELETE,
            Operation::Change => CHANGE,
            Operation::Admin => ALL,
            Operation::ObjectExist => EXIST,
            Operation::ObjectManage => MANAGE,
            Operation::ProfileAdd => ADD,
            Operation::ProfileDelete => DELETE,
            Operation::LibraryRename => UPDATE | EXECUTE,
        };
        self.rights & required == required
    }

    /// Conservative four-level projection. Never expands granular rights.
    /// A sender projects to EXCLUDE; a kernel-aware granular contract remains required.
    pub fn projection(self) -> L400Authority {
        if self.rights & ALL == ALL {
            L400Authority::All
        } else if self.rights & CHANGE == CHANGE {
            L400Authority::Change
        } else if self.rights & USE == USE {
            L400Authority::Use
        } else {
            L400Authority::Exclude
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    Read,
    Execute,
    Add,
    Update,
    Delete,
    Change,
    Admin,
    SendMessage,
    ReplyMessage,
    RemoveMessage,
    ObjectExist,
    ObjectManage,
    ProfileAdd,
    ProfileDelete,
    LibraryRename,
}

/// Preserve current Linux/400 precedence: owner; explicit private (including deny);
/// union of present groups (including all-deny); public; default deny.
/// Recompute on each operation; this function does not cache credentials or grants.
pub fn effective(
    owner: bool,
    private: Option<Grant>,
    groups: impl Iterator<Item = Grant>,
    public: Option<Grant>,
) -> Grant {
    if owner {
        return Grant::legacy(L400Authority::All);
    }
    if let Some(grant) = private {
        return grant;
    }
    let mut group_grant = None;
    for grant in groups {
        let combined = group_grant.get_or_insert(Grant::legacy(L400Authority::Exclude));
        combined.rights |= grant.rights;
    }
    group_grant
        .or(public)
        .unwrap_or(Grant::legacy(L400Authority::Exclude))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::effective_authority;
    const LEVELS: [L400Authority; 4] = [
        L400Authority::Exclude,
        L400Authority::Use,
        L400Authority::Change,
        L400Authority::All,
    ];

    #[test]
    fn exhaustive_legacy_precedence_is_preserved() {
        let options = [
            None,
            Some(LEVELS[0]),
            Some(LEVELS[1]),
            Some(LEVELS[2]),
            Some(LEVELS[3]),
        ];
        for owner in [false, true] {
            for private in options {
                for public in options {
                    for first in options {
                        for second in options {
                            let groups: Vec<_> = [first, second].into_iter().flatten().collect();
                            let old =
                                effective_authority(owner, private, groups.iter().copied(), public);
                            let new = effective(
                                owner,
                                private.map(Grant::legacy),
                                groups.iter().copied().map(Grant::legacy),
                                public.map(Grant::legacy),
                            );
                            assert_eq!(new, Grant::legacy(old));
                            assert_eq!(new.projection(), old);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn sender_cannot_read_reply_modify_or_administer() {
        let sender = Grant::message_sender();
        assert!(sender.permits(Operation::SendMessage));
        assert!(sender.permits(Operation::Add));
        for operation in [
            Operation::Read,
            Operation::Execute,
            Operation::ReplyMessage,
            Operation::RemoveMessage,
            Operation::Update,
            Operation::Delete,
            Operation::Change,
            Operation::Admin,
        ] {
            assert!(!sender.permits(operation));
        }
        assert_eq!(sender.projection(), L400Authority::Exclude);
    }

    #[test]
    fn operator_can_reply_without_administration() {
        let operator = Grant::legacy(L400Authority::Change);
        assert!(operator.permits(Operation::ReplyMessage));
        assert!(operator.permits(Operation::RemoveMessage));
        assert!(!operator.permits(Operation::Admin));
        let reader = Grant::legacy(L400Authority::Use);
        assert!(reader.permits(Operation::Read));
        assert!(!reader.permits(Operation::SendMessage));
        assert!(!reader.permits(Operation::ReplyMessage));
    }

    #[test]
    fn revocation_and_private_exclude_override_public_and_groups() {
        let allow = Grant::legacy(L400Authority::All);
        let deny = Grant::legacy(L400Authority::Exclude);
        assert!(
            effective(false, None, [allow].into_iter(), Some(allow))
                .permits(Operation::ReplyMessage)
        );
        assert!(
            !effective(false, Some(deny), [allow].into_iter(), Some(allow))
                .permits(Operation::SendMessage)
        );
        assert!(!effective(false, None, [deny].into_iter(), Some(allow)).permits(Operation::Read));
        assert!(!effective(false, None, [].into_iter(), None).permits(Operation::Read));
    }

    #[test]
    fn split_group_rights_combine_only_without_private_override() {
        let sender = Grant::message_sender();
        let reader = Grant::legacy(L400Authority::Use);
        assert!(
            effective(false, None, [sender, reader].into_iter(), None)
                .permits(Operation::ReplyMessage)
        );
        assert!(
            !effective(false, Some(sender), [reader].into_iter(), None)
                .permits(Operation::ReplyMessage)
        );
    }

    #[test]
    fn malformed_or_future_grants_fail_closed() {
        for json in [
            r#"{"version":2,"rights":1023}"#,
            r#"{"version":1,"rights":1024}"#,
            r#"{"version":1,"rights":-1}"#,
            r#"{"version":1,"rights":1,"owner":true}"#,
            r#"{"version":1,"version":1,"rights":1}"#,
            r#"{"rights":1}"#,
        ] {
            assert!(serde_json::from_str::<Grant>(json).is_err(), "{json}");
        }
        let sender = Grant::message_sender();
        assert_eq!(
            serde_json::from_slice::<Grant>(&serde_json::to_vec(&sender).unwrap()).unwrap(),
            sender
        );
    }

    #[test]
    fn every_projection_is_a_subset_not_an_escalation() {
        for rights in 0..=ALL {
            let grant: Grant =
                serde_json::from_str(&format!(r#"{{"version":1,"rights":{rights}}}"#)).unwrap();
            let projected = Grant::legacy(grant.projection());
            assert_eq!(projected.rights & !grant.rights, 0);
        }
    }
}
