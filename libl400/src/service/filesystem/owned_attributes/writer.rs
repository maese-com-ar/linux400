//! Writer observations are declarations of a past validation boundary, not
//! delivery, continuous integrity, external effects or reusable authority.
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Validation {
    NotRecorded,
    ChecksObservedBeforeAuditPublication,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum EffectSample {
    NotRecorded,
    PlannedValuesReadBackAfterSync,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Delivery {
    NotRecorded,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Declaration {
    contract: u32,
    validation: Validation,
    effects: EffectSample,
    delivery: Delivery,
}
impl Declaration {
    pub(super) fn initial() -> Self {
        Self {
            contract: 1,
            validation: Validation::NotRecorded,
            effects: EffectSample::NotRecorded,
            delivery: Delivery::NotRecorded,
        }
    }
    fn observed() -> Self {
        Self {
            contract: 1,
            validation: Validation::ChecksObservedBeforeAuditPublication,
            effects: EffectSample::PlannedValuesReadBackAfterSync,
            delivery: Delivery::NotRecorded,
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Recorded {
    #[default]
    Absent,
    Present(Declaration),
}
pub(super) fn read<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Recorded, D::Error> {
    Declaration::deserialize(d).map(Recorded::Present)
}
impl Recorded {
    pub(super) fn valid(self, version: u32, next: usize) -> bool {
        match (version, next, self) {
            (1 | 2, _, Self::Absent) => true,
            (3, 0, Self::Present(d)) => d == Declaration::initial(),
            (3, 1, Self::Present(d)) => d == Declaration::observed(),
            _ => false,
        }
    }
    pub(super) fn normalized(self) -> Self {
        match self {
            Self::Absent => Self::Absent,
            Self::Present(_) => Self::Present(Declaration::initial()),
        }
    }
    pub(super) fn observations(self) -> (WriterValidationObservation, EffectObservation) {
        if matches!(self, Self::Present(d) if d == Declaration::observed()) {
            (
                WriterValidationObservation::RecordedChecksBeforeAuditPublication,
                EffectObservation::RecordedPlannedValuesReadBackAfterSync,
            )
        } else {
            (
                WriterValidationObservation::NotRecorded,
                EffectObservation::NotRecorded,
            )
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WriterValidationObservation {
    NotRecorded,
    RecordedChecksBeforeAuditPublication,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EffectObservation {
    NotRecorded,
    RecordedPlannedValuesReadBackAfterSync,
}

/// Not deserializable/Clone. Keeps the real Guard and original intent borrowed.
pub(super) struct Checked<'a> {
    guard: &'a Guard,
    intent: &'a File,
    payload: &'a [u8],
    id: String,
}
impl Checked<'_> {
    pub(super) fn validate(&self, id: &str, initial_payload: &[u8]) -> io::Result<Declaration> {
        if id != self.id || initial_payload != self.payload {
            return Err(denied("Writer observation belongs to another plan"));
        }
        self.guard.check()?;
        self.guard
            .verify_record(false, &self.id, self.intent, self.payload)?;
        Ok(Declaration::observed())
    }
}
pub(super) fn validate<'a>(
    guard: &'a Guard,
    operation: &Operation,
    origin: &contract::Origin,
    intent: &'a File,
    payload: &'a [u8],
) -> io::Result<Checked<'a>> {
    if guard.access != Access::Mutation {
        return Err(denied("Read-only origin cannot validate writer effects"));
    }
    guard.check()?;
    if operation.next != 0 || contract::encode(operation, origin, None)? != payload {
        return Err(denied("Writer readback belongs to another original intent"));
    }
    let [
        Action::Attributes {
            path,
            identity,
            values,
            ..
        },
    ] = operation.actions.as_slice()
    else {
        return Err(invalid(
            "Writer readback requires one original attribute plan",
        ));
    };
    let actual = guard.object.metadata()?;
    if path != &relative(&guard.root, &guard.path)?
        || (identity.device, identity.inode) != (actual.dev(), actual.ino())
        || origin.effective_id() != guard.expected_id
    {
        return Err(denied("Writer readback belongs to another original target"));
    }
    let id = &operation.id;
    guard.verify_record(false, id, intent, payload)?;
    guard.object.sync_all()?;
    observe("effect_synced")?;
    guard.check()?;
    for (name, value) in values {
        guard.check()?;
        if guard.object.get_xattr(name)? != *value {
            return Err(invalid("Attribute observation changed; intent retained"));
        }
        observe("effect_value_read")?;
    }
    guard.check()?;
    guard.verify_record(false, id, intent, payload)?;
    observe("writer_observed")?;
    guard.check()?;
    Ok(Checked {
        guard,
        intent,
        payload,
        id: id.clone(),
    })
}
