//! Versioned recorded observations. Deserialization never issues authority.
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Physical {
    device: u64,
    inode: u64,
}
impl Physical {
    fn file(file: &File) -> io::Result<Self> {
        let m = file.metadata()?;
        Ok(Self {
            device: m.dev(),
            inode: m.ino(),
        })
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", deny_unknown_fields)]
enum RecordedId {
    Attribute { bytes: Vec<u8> },
    Missing,
}
impl RecordedId {
    fn read(file: &File) -> io::Result<Self> {
        Ok(match file.get_xattr(ID_ATTR)? {
            Some(bytes) => Self::Attribute { bytes },
            None => Self::Missing,
        })
    }
    fn agrees(&self, effective: &str, physical: &Physical) -> bool {
        match self {
            Self::Attribute { bytes } => !bytes.is_empty() && bytes == effective.as_bytes(),
            Self::Missing => effective == format!("FS:{}:{}", physical.device, physical.inode),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CatalogObject {
    physical: Physical,
    effective_id: String,
    id_observed: RecordedId,
    object_type: Vec<u8>,
}
impl CatalogObject {
    fn read(file: &File, effective_id: &str) -> io::Result<Self> {
        Ok(Self {
            physical: Physical::file(file)?,
            effective_id: effective_id.into(),
            id_observed: RecordedId::read(file)?,
            object_type: file
                .get_xattr("user.l400.objtype")?
                .ok_or_else(|| invalid("Catalog type absent"))?,
        })
    }
    fn observed_id_matches(&self, file: &File) -> io::Result<bool> {
        let current = RecordedId::read(file)?;
        Ok(match (&self.id_observed, &current) {
            (RecordedId::Missing, RecordedId::Attribute { bytes }) => {
                bytes == self.effective_id.as_bytes()
            }
            (recorded, observed) => recorded == observed,
        })
    }
    fn valid(&self) -> bool {
        self.id_observed.agrees(&self.effective_id, &self.physical)
            && !self.object_type.is_empty()
            && self.object_type.len() <= 32
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Producer {
    OriginalChgobjdText,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Disposition {
    RetainOnly,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Delivery {
    NotRecorded,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Effects {
    NotAttested,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Origin {
    contract: u32,
    producer: Producer,
    // root, lock, pending and audit, in that exact order. Numbers are samples,
    // not a unique lifetime identity or a capability after restart/inode reuse.
    runtime: [Physical; 4],
    target: CatalogObject,
    library_name: String,
    library: CatalogObject,
    disposition: Disposition,
    delivery: Delivery,
    effects: Effects,
}
impl Origin {
    pub(super) fn capture(guard: &Guard) -> io::Result<Self> {
        guard.check()?;
        let origin = Self {
            contract: 1,
            producer: Producer::OriginalChgobjdText,
            runtime: guard
                .lifetime
                .recorded_catalog_identity()?
                .map(|(device, inode)| Physical { device, inode }),
            target: CatalogObject::read(&guard.object, &guard.expected_id)?,
            library_name: guard.logical_library.clone(),
            library: CatalogObject::read(&guard.library, &guard.library_id)?,
            disposition: Disposition::RetainOnly,
            delivery: Delivery::NotRecorded,
            effects: Effects::NotAttested,
        };
        if !origin.valid() {
            return Err(invalid("Incomplete original catalog observation"));
        }
        guard.check()?;
        Ok(origin)
    }
    fn valid(&self) -> bool {
        self.contract == 1
            && self.target.valid()
            && self.library.valid()
            && self.library.object_type == b"*LIB"
            && crate::object::validate_object_name(&self.library_name).is_ok()
    }
    pub(super) fn agrees_plan(
        &self,
        path: &Path,
        job: &str,
        physical: (u64, u64),
        before: &BTreeMap<String, Option<Vec<u8>>>,
        values: &BTreeMap<String, Option<Vec<u8>>>,
    ) -> bool {
        if !self.valid() || (self.target.physical.device, self.target.physical.inode) != physical {
            return false;
        }
        let Some(parts) = path.iter().map(OsStr::to_str).collect::<Option<Vec<_>>>() else {
            return false;
        };
        let valid_name = |name: &str| crate::object::validate_object_name(name).is_ok();
        let path_matches = if self.target.object_type == b"*LIB" {
            self.library_name == "QSYS" && parts.len() == 1 && valid_name(parts[0])
        } else if self.library_name == "QTEMP" {
            parts.len() == 4
                && parts[0] == ".jobs"
                && parts[1] == job
                && job.len() == 32
                && job.bytes().all(|b| b.is_ascii_hexdigit())
                && parts[2] == "QTEMP"
                && valid_name(parts[3])
        } else {
            parts.len() == 2
                && parts[0] == self.library_name
                && valid_name(parts[0])
                && valid_name(parts[1])
        };
        if !path_matches
            || path
                .components()
                .any(|p| !matches!(p, Component::Normal(_)))
        {
            return false;
        }
        match &self.target.id_observed {
            RecordedId::Attribute { .. } => {
                !before.contains_key(ID_ATTR) && !values.contains_key(ID_ATTR)
            }
            RecordedId::Missing => {
                before.get(ID_ATTR) == Some(&None)
                    && values.get(ID_ATTR).and_then(Option::as_deref)
                        == Some(self.target.effective_id.as_bytes())
            }
        }
    }
    pub(super) fn effective_id(&self) -> &str {
        &self.target.effective_id
    }
    pub(super) fn matches_current(&self, guard: &Guard) -> io::Result<bool> {
        guard.check()?;
        let current = guard
            .lifetime
            .recorded_catalog_identity()?
            .map(|(device, inode)| Physical { device, inode });
        // ID may have been inserted by this plan. The stored Missing sample is
        // an explicit preimage, never called an original ID attribute.
        let matched = self.runtime == current
            && self.target.physical == Physical::file(&guard.object)?
            && self.target.effective_id == guard.expected_id
            && self.target.observed_id_matches(&guard.object)?
            && self.target.object_type == guard.object_type
            && self.library_name == guard.logical_library
            && self.library == CatalogObject::read(&guard.library, &guard.library_id)?;
        guard.check()?;
        Ok(matched)
    }
}

// A required field when present: missing is Legacy, but null is not an Origin.
// serde's field tracking still rejects duplicates; no Value roundtrip is used.
#[derive(Clone, PartialEq, Eq, Default)]
pub(super) enum RecordedOrigin {
    #[default]
    Legacy,
    V2(Box<Origin>),
}
pub(super) fn read_origin<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<RecordedOrigin, D::Error> {
    Origin::deserialize(d).map(|origin| RecordedOrigin::V2(Box::new(origin)))
}

#[derive(Serialize)]
struct Recorded<'a> {
    #[serde(flatten)]
    operation: &'a Operation,
    origin: &'a Origin,
    writer_observation: writer::Declaration,
}
pub(super) fn encode(
    operation: &Operation,
    origin: &Origin,
    checked: Option<&writer::Checked<'_>>,
) -> io::Result<Vec<u8>> {
    if operation.version != 3 {
        return Err(invalid("Writer observation contract requires v3"));
    }
    let [
        Action::Attributes {
            path,
            identity,
            before,
            values,
        },
    ] = operation.actions.as_slice()
    else {
        return Err(invalid("Original contract requires one attribute plan"));
    };
    if operation.command != "CHGOBJD"
        || operation.next > 1
        || !origin.agrees_plan(
            path,
            &operation.job,
            (identity.device, identity.inode),
            before,
            values,
        )
    {
        return Err(invalid(
            "Contradictory original observation/attribute plan; no publication",
        ));
    }
    inspect::validate_attributes(before, values, origin.effective_id())
        .map_err(|_| invalid("Invalid original attribute plan"))?;
    let writer_observation = match (operation.next, checked) {
        (0, None) => writer::Declaration::initial(),
        (1, Some(checked)) => {
            let mut initial = operation.clone();
            initial.next = 0;
            let payload = serde_json::to_vec(&Recorded {
                operation: &initial,
                origin,
                writer_observation: writer::Declaration::initial(),
            })
            .map_err(invalid)?;
            checked.validate(&operation.id, &payload)?
        }
        _ => return Err(invalid("Writer observation/phase mismatch")),
    };
    serde_json::to_vec(&Recorded {
        operation,
        origin,
        writer_observation,
    })
    .map_err(invalid)
}
