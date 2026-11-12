//! Read-only, single-ID samples. Serialized fields never issue authority.
use super::*;
use serde::de::{MapAccess, Visitor};

type Attributes = BTreeMap<String, Option<Vec<u8>>>;
fn unique_attributes<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Attributes, D::Error> {
    struct Unique;
    impl<'de> Visitor<'de> for Unique {
        type Value = Attributes;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("unique attribute keys")
        }
        fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Attributes, M::Error> {
            let mut values = Attributes::new();
            while let Some((key, value)) = map.next_entry::<String, Option<Vec<u8>>>()? {
                if values.insert(key, value).is_some() {
                    return Err(serde::de::Error::custom("duplicate attribute"));
                }
            }
            Ok(values)
        }
    }
    deserializer.deserialize_map(Unique)
}

#[derive(Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadIdentity {
    device: u64,
    inode: u64,
}
#[derive(Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(tag = "action", deny_unknown_fields)]
enum ReadAction {
    Attributes {
        path: PathBuf,
        identity: ReadIdentity,
        #[serde(deserialize_with = "unique_attributes")]
        before: Attributes,
        #[serde(deserialize_with = "unique_attributes")]
        values: Attributes,
    },
}
#[derive(Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadOperation {
    version: u32,
    id: String,
    actor_uid: u32,
    profile: String,
    job: String,
    command: String,
    recorded_at: u64,
    next: usize,
    actions: Vec<ReadAction>,
    #[serde(default, deserialize_with = "contract::read_origin")]
    origin: contract::RecordedOrigin,
    #[serde(default, deserialize_with = "writer::read")]
    writer_observation: writer::Recorded,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Location {
    Pending,
    PendingTemporary,
    Audit,
    AuditTemporary,
}
impl Location {
    fn audit(self) -> bool {
        matches!(self, Self::Audit | Self::AuditTemporary)
    }
    fn temporary(self) -> bool {
        matches!(self, Self::PendingTemporary | Self::AuditTemporary)
    }
    fn name(self, id: &str) -> String {
        if self.temporary() {
            format!(".l400-owned-{id}.tmp")
        } else {
            format!("{id}.json")
        }
    }
    fn phase(self) -> usize {
        usize::from(self.audit())
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Match {
    Before,
    Planned,
    Both,
    Neither,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Attribute {
    Text,
    Changed,
    Id,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AttributeSample {
    pub name: Attribute,
    pub observation: Match,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sample {
    BeforeObserved,
    PlannedObserved,
    MixedObserved,
    DifferentObserved,
    Indistinguishable,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Status {
    Missing,
    UnsafeFile,
    Malformed,
    UnsupportedProducer,
    ForeignTarget,
    ForeignActor,
    IdentityMismatch,
    Unstable,
    Observed {
        sample: Sample,
        attributes: Vec<AttributeSample>,
    },
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub location: Location,
    pub status: Status,
    pub provenance: Provenance,
    pub recorded_identity: RecordedIdentity,
    pub disposition_blockers: Vec<DispositionBlocker>,
    pub writer_validation: writer::WriterValidationObservation,
    pub writer_effects: writer::EffectObservation,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RecordedIdentity {
    NotRecorded,
    RecordedMatchesCurrentSample,
    RecordedMismatch,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DispositionBlocker {
    EffectiveDispositionDisabled,
    DurableIdentityNotRecorded,
    RecordedIdentityMismatch,
    OriginalPublicationNotAttested,
    CurrentObservationUnavailable,
    EffectsNotAttested,
    CallerDeliveryNotRecorded,
    ContinuousIntegrityNotProven,
    WriterValidationNotRecorded,
    WriterEffectsNotRecorded,
}
impl Entry {
    fn evaluate(&mut self) {
        use DispositionBlocker::*;
        self.disposition_blockers = vec![
            EffectiveDispositionDisabled,
            EffectsNotAttested,
            CallerDeliveryNotRecorded,
            ContinuousIntegrityNotProven,
        ];
        match self.recorded_identity {
            RecordedIdentity::NotRecorded => {
                self.disposition_blockers.push(DurableIdentityNotRecorded)
            }
            RecordedIdentity::RecordedMismatch => {
                self.disposition_blockers.push(RecordedIdentityMismatch)
            }
            RecordedIdentity::RecordedMatchesCurrentSample => {}
        }
        if self.provenance != Provenance::LiveOriginalPublicationObserved {
            self.disposition_blockers
                .push(OriginalPublicationNotAttested);
        }
        if self.writer_validation == writer::WriterValidationObservation::NotRecorded {
            self.disposition_blockers.push(WriterValidationNotRecorded);
        }
        if self.writer_effects == writer::EffectObservation::NotRecorded {
            self.disposition_blockers.push(WriterEffectsNotRecorded);
        }
        if !matches!(self.status, Status::Observed { .. }) {
            self.disposition_blockers
                .push(CurrentObservationUnavailable);
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Relation {
    NotComparable,
    SingleRecordedPlan,
    RecordedPlansAgree,
    ConflictingRecordedPlans,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Decision {
    RetainOnly,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Provenance {
    NotAttested,
    /// This named record matches a live, original producer publication witness.
    /// No claim about effect, delivery, continuous integrity or recovery.
    LiveOriginalPublicationObserved,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Delivery {
    NotRecorded,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CatalogIdentity {
    NotRecorded,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Snapshot {
    NonAtomic,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Inspection {
    pub entries: Vec<Entry>,
    pub relation: Relation,
    pub opaque_name: bool,
    pub decision: Decision,
    pub provenance: Provenance,
    pub delivery: Delivery,
    pub catalog_identity: CatalogIdentity,
    pub snapshot: Snapshot,
}
impl Inspection {
    pub(crate) fn summary(&self) -> String {
        let entries = self
            .entries
            .iter()
            .map(|entry| {
                let label = match &entry.status {
                    Status::Observed { sample, attributes } => format!(
                        "{sample:?}:{}",
                        attributes
                            .iter()
                            .map(|a| format!("{:?}={:?}", a.name, a.observation))
                            .collect::<Vec<_>>()
                            .join(",")
                    ),
                    status => format!("{status:?}"),
                };
                format!(
                    "{:?}={label}/{:?}/{:?}/writer={:?}/readback={:?}/blockers={:?}",
                    entry.location,
                    entry.provenance,
                    entry.recorded_identity,
                    entry.writer_validation,
                    entry.writer_effects,
                    entry.disposition_blockers
                )
            })
            .collect::<Vec<_>>()
            .join(";");
        // No filenames, paths, actor labels or attribute payloads in the reply.
        format!(
            "{:?}/{:?}/{:?}; catalog identity {:?}; {:?}/{:?}; opaque={}; single-ID observations [{}]",
            self.decision,
            self.provenance,
            self.delivery,
            self.catalog_identity,
            self.snapshot,
            self.relation,
            self.opaque_name,
            entries
        )
    }
}

#[derive(PartialEq, Eq)]
pub(super) struct Stamp {
    dev: u64,
    ino: u64,
    size: u64,
    uid: u32,
    mode: u32,
    links: u64,
    mtime: i64,
    mnsec: i64,
    ctime: i64,
    cnsec: i64,
}
pub(super) fn stamp(file: &File) -> io::Result<Stamp> {
    let m = file.metadata()?;
    Ok(Stamp {
        dev: m.dev(),
        ino: m.ino(),
        size: m.len(),
        uid: m.uid(),
        mode: m.mode(),
        links: m.nlink(),
        mtime: m.mtime(),
        mnsec: m.mtime_nsec(),
        ctime: m.ctime(),
        cnsec: m.ctime_nsec(),
    })
}
struct Witness {
    file: File,
    stamp: Stamp,
    name: CString,
    audit: bool,
}
impl Witness {
    fn stable(&self, guard: &Guard) -> io::Result<bool> {
        guard.check()?;
        if stamp(&self.file)? != self.stamp {
            return Ok(false);
        }
        let directory = if self.audit {
            &guard.audit
        } else {
            &guard.pending
        };
        let fd = unsafe {
            libc::openat(
                directory.as_raw_fd(),
                self.name.as_ptr(),
                libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC,
            )
        };
        if fd < 0 {
            return Ok(false);
        }
        let named = unsafe { File::from_raw_fd(fd) };
        let same = stamp(&named)? == self.stamp;
        guard.check()?;
        Ok(same)
    }
}
struct Observed {
    entry: Entry,
    record: Option<ReadOperation>,
    witness: Option<Witness>,
}

fn parse_plan(
    guard: &Guard,
    location: Location,
    id: &str,
    bytes: &[u8],
) -> Result<ReadOperation, Status> {
    let record: ReadOperation = serde_json::from_slice(bytes).map_err(|_| Status::Malformed)?;
    if !matches!(
        (&record.origin, record.version),
        (contract::RecordedOrigin::Legacy, 1) | (contract::RecordedOrigin::V2(_), 2 | 3)
    ) || !record.writer_observation.valid(record.version, record.next)
        || record.id != id
        || record.command != "CHGOBJD"
        || record.next != location.phase()
        || record.actions.len() != 1
    {
        return Err(Status::UnsupportedProducer);
    }
    let current_job = guard
        .context
        .qtemp
        .parent()
        .and_then(Path::file_name)
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    if record.actor_uid != guard.context.identity.uid
        || record.profile != guard.context.identity.profile
        || record.job != current_job
        || record.job.len() != 32
        || !record.job.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(Status::ForeignActor);
    }
    let ReadAction::Attributes {
        path,
        identity,
        before,
        values,
    } = &record.actions[0];
    if path != &relative(&guard.root, &guard.path).map_err(|_| Status::ForeignTarget)?
        || path
            .components()
            .any(|p| !matches!(p, Component::Normal(_)))
    {
        return Err(Status::ForeignTarget);
    }
    let actual = guard
        .object
        .metadata()
        .map_err(|_| Status::IdentityMismatch)?;
    if (identity.device, identity.inode) != (actual.dev(), actual.ino()) {
        return Err(Status::IdentityMismatch);
    }
    if let contract::RecordedOrigin::V2(origin) = &record.origin
        && !origin.agrees_plan(
            path,
            &record.job,
            (identity.device, identity.inode),
            before,
            values,
        )
    {
        return Err(Status::UnsupportedProducer);
    }
    validate_attributes(before, values, &guard.expected_id)?;
    Ok(record)
}

pub(super) fn validate_attributes(
    before: &Attributes,
    values: &Attributes,
    expected_id: &str,
) -> Result<(), Status> {
    if !before.keys().eq(values.keys())
        || !(2..=3).contains(&values.len())
        || !values.contains_key(crate::object::L400_TEXT_ATTR)
        || !values.contains_key(crate::object::L400_CHANGED_ATTR)
        || values.keys().any(|k| {
            ![
                crate::object::L400_TEXT_ATTR,
                crate::object::L400_CHANGED_ATTR,
                ID_ATTR,
            ]
            .contains(&k.as_str())
        })
        || values.values().any(Option::is_none)
    {
        return Err(Status::UnsupportedProducer);
    }
    let text = std::str::from_utf8(values[crate::object::L400_TEXT_ATTR].as_deref().unwrap())
        .map_err(|_| Status::UnsupportedProducer)?;
    if text.chars().count() > 256 || text.contains('\0') {
        return Err(Status::UnsupportedProducer);
    }
    let changed = std::str::from_utf8(values[crate::object::L400_CHANGED_ATTR].as_deref().unwrap())
        .map_err(|_| Status::UnsupportedProducer)?;
    if changed
        .parse::<u64>()
        .ok()
        .is_none_or(|v| v.to_string() != changed)
    {
        return Err(Status::UnsupportedProducer);
    }
    if let Some(value) = values.get(ID_ATTR)
        && (value.as_deref() != Some(expected_id.as_bytes()) || before[ID_ATTR].is_some())
    {
        return Err(Status::UnsupportedProducer);
    }
    Ok(())
}

fn read_entry(guard: &Guard, location: Location, id: &str) -> io::Result<Observed> {
    guard.check()?;
    let name = CString::new(location.name(id)).map_err(invalid)?;
    let directory = if location.audit() {
        &guard.audit
    } else {
        &guard.pending
    };
    let fd = unsafe {
        libc::openat(
            directory.as_raw_fd(),
            name.as_ptr(),
            libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC,
        )
    };
    if fd < 0 {
        let error = io::Error::last_os_error();
        let status = if error.kind() == io::ErrorKind::NotFound {
            Status::Missing
        } else if error.raw_os_error() == Some(libc::ELOOP) {
            Status::UnsafeFile
        } else {
            return Err(error);
        };
        guard.check()?;
        return Ok(Observed {
            entry: Entry {
                location,
                status,
                provenance: Provenance::NotAttested,
                recorded_identity: RecordedIdentity::NotRecorded,
                disposition_blockers: Vec::new(),
                writer_validation: writer::WriterValidationObservation::NotRecorded,
                writer_effects: writer::EffectObservation::NotRecorded,
            },
            record: None,
            witness: None,
        });
    }
    let file = unsafe { File::from_raw_fd(fd) };
    let original = stamp(&file)?;
    if !file.metadata()?.is_file()
        || original.links != 1
        || original.uid != unsafe { libc::geteuid() }
        || original.mode & 0o077 != 0
        || original.size > 1_000_000
    {
        guard.check()?;
        return Ok(Observed {
            entry: Entry {
                location,
                status: Status::UnsafeFile,
                provenance: Provenance::NotAttested,
                recorded_identity: RecordedIdentity::NotRecorded,
                disposition_blockers: Vec::new(),
                writer_validation: writer::WriterValidationObservation::NotRecorded,
                writer_effects: writer::EffectObservation::NotRecorded,
            },
            record: None,
            witness: None,
        });
    }
    observe("inspection_opened")?;
    guard.check()?;
    let bytes = match crate::persistence::read_bounded(&file, 1_000_000) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::InvalidData => {
            guard.check()?;
            return Ok(Observed {
                entry: Entry {
                    location,
                    status: Status::UnsafeFile,
                    provenance: Provenance::NotAttested,
                    recorded_identity: RecordedIdentity::NotRecorded,
                    disposition_blockers: Vec::new(),
                    writer_validation: writer::WriterValidationObservation::NotRecorded,
                    writer_effects: writer::EffectObservation::NotRecorded,
                },
                record: None,
                witness: None,
            });
        }
        Err(error) => return Err(error),
    };
    observe("inspection_read")?;
    guard.check()?;
    let witness = Witness {
        file,
        stamp: original,
        name,
        audit: location.audit(),
    };
    if !witness.stable(guard)? {
        return Ok(Observed {
            entry: Entry {
                location,
                status: Status::Unstable,
                provenance: Provenance::NotAttested,
                recorded_identity: RecordedIdentity::NotRecorded,
                disposition_blockers: Vec::new(),
                writer_validation: writer::WriterValidationObservation::NotRecorded,
                writer_effects: writer::EffectObservation::NotRecorded,
            },
            record: None,
            witness: Some(witness),
        });
    }
    let record = match parse_plan(guard, location, id, &bytes) {
        Ok(record) => record,
        Err(status) => {
            return Ok(Observed {
                entry: Entry {
                    location,
                    status,
                    provenance: Provenance::NotAttested,
                    recorded_identity: RecordedIdentity::NotRecorded,
                    disposition_blockers: Vec::new(),
                    writer_validation: writer::WriterValidationObservation::NotRecorded,
                    writer_effects: writer::EffectObservation::NotRecorded,
                },
                record: None,
                witness: Some(witness),
            });
        }
    };
    let ReadAction::Attributes { before, values, .. } = &record.actions[0];
    let mut attributes = Vec::new();
    observe("inspection_before_attributes")?;
    guard.check()?;
    for (key, planned) in values {
        guard.check()?;
        let current = guard.object.get_xattr(key)?;
        let observation = match (current == before[key], current == *planned) {
            (true, true) => Match::Both,
            (true, false) => Match::Before,
            (false, true) => Match::Planned,
            (false, false) => Match::Neither,
        };
        let name = if key == ID_ATTR {
            Attribute::Id
        } else if key == crate::object::L400_TEXT_ATTR {
            Attribute::Text
        } else {
            Attribute::Changed
        };
        attributes.push(AttributeSample { name, observation });
    }
    let has = |m| attributes.iter().any(|a| a.observation == m);
    let sample = if has(Match::Neither) {
        Sample::DifferentObserved
    } else if has(Match::Before) && has(Match::Planned) {
        Sample::MixedObserved
    } else if has(Match::Before) {
        Sample::BeforeObserved
    } else if has(Match::Planned) {
        Sample::PlannedObserved
    } else {
        Sample::Indistinguishable
    };
    observe("inspection_observed")?;
    guard.check()?;
    Ok(Observed {
        entry: Entry {
            location,
            status: Status::Observed { sample, attributes },
            provenance: provenance::observe_publication(
                guard,
                location.audit(),
                location.temporary(),
                id,
                &witness.file,
                &bytes,
            )?,
            recorded_identity: match &record.origin {
                contract::RecordedOrigin::Legacy => RecordedIdentity::NotRecorded,
                contract::RecordedOrigin::V2(origin) => {
                    if origin.matches_current(guard)? {
                        RecordedIdentity::RecordedMatchesCurrentSample
                    } else {
                        RecordedIdentity::RecordedMismatch
                    }
                }
            },
            disposition_blockers: Vec::new(),
            writer_validation: record.writer_observation.observations().0,
            writer_effects: record.writer_observation.observations().1,
        },
        record: Some(record),
        witness: Some(witness),
    })
}

pub(crate) fn inspect_retained_attributes(
    root: &Path,
    path: &Path,
    expected_id: &str,
    library: &str,
    entry: &OsStr,
) -> io::Result<Inspection> {
    let guard = Guard::capture_as(root, path, expected_id, library, Access::ReadOnly)?;
    let name = entry.to_str().unwrap_or_default();
    let id = name.strip_suffix(".json").or_else(|| {
        name.strip_prefix(".l400-owned-")
            .and_then(|n| n.strip_suffix(".tmp"))
    });
    let mut result = Inspection {
        entries: vec![],
        relation: Relation::NotComparable,
        opaque_name: true,
        decision: Decision::RetainOnly,
        provenance: Provenance::NotAttested,
        delivery: Delivery::NotRecorded,
        catalog_identity: CatalogIdentity::NotRecorded,
        snapshot: Snapshot::NonAtomic,
    };
    let Some(id) = id.filter(|id| id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()))
    else {
        guard.check()?;
        return Ok(result);
    };
    result.opaque_name = false;
    let mut observed = Vec::new();
    for location in [
        Location::Pending,
        Location::PendingTemporary,
        Location::Audit,
        Location::AuditTemporary,
    ] {
        observed.push(read_entry(&guard, location, id)?);
    }
    for item in &mut observed {
        if let Some(witness) = &item.witness
            && !witness.stable(&guard)?
        {
            item.entry.status = Status::Unstable;
            item.entry.provenance = Provenance::NotAttested;
            item.entry.recorded_identity = RecordedIdentity::NotRecorded;
            item.entry.writer_validation = writer::WriterValidationObservation::NotRecorded;
            item.entry.writer_effects = writer::EffectObservation::NotRecorded;
            item.record = None;
        }
    }
    let plans = observed
        .iter()
        .filter_map(|o| o.record.as_ref())
        .map(|r| {
            let mut copy = r.clone();
            copy.next = 0;
            copy.writer_observation = copy.writer_observation.normalized();
            copy
        })
        .collect::<Vec<_>>();
    result.relation = match plans.as_slice() {
        [] => Relation::NotComparable,
        [_] => Relation::SingleRecordedPlan,
        [first, rest @ ..] => {
            if rest.iter().all(|r| r == first) {
                Relation::RecordedPlansAgree
            } else {
                Relation::ConflictingRecordedPlans
            }
        }
    };
    for item in &mut observed {
        item.entry.evaluate();
    }
    result.entries = observed.into_iter().map(|o| o.entry).collect();
    guard.check()?;
    Ok(result)
}

/// Labels only for the existing readonly history consumer. No Operation/actions
/// are returned, so a display adapter cannot become a replay adapter.
pub(in crate::service::filesystem) struct HistoryText {
    pub at: u64,
    pub id: String,
    pub uid: u32,
    pub profile: String,
    pub job: String,
    pub path: PathBuf,
}
pub(in crate::service::filesystem) fn historical_text(bytes: &[u8]) -> io::Result<HistoryText> {
    let r: ReadOperation = serde_json::from_slice(bytes).map_err(invalid)?;
    let contract::RecordedOrigin::V2(origin) = &r.origin else {
        return Err(invalid("No supported origin contract"));
    };
    if !matches!(r.version, 2 | 3)
        || !r.writer_observation.valid(r.version, r.next)
        || r.command != "CHGOBJD"
        || r.next != 1
        || r.actions.len() != 1
        || r.id.len() != 32
        || !r.id.bytes().all(|b| b.is_ascii_hexdigit())
        || r.job.len() != 32
        || !r.job.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(invalid("Unsupported historical text record"));
    }
    let ReadAction::Attributes {
        path,
        identity,
        before,
        values,
    } = &r.actions[0];
    if !origin.agrees_plan(
        path,
        &r.job,
        (identity.device, identity.inode),
        before,
        values,
    ) {
        return Err(invalid("Contradictory historical contract"));
    }
    validate_attributes(before, values, origin.effective_id())
        .map_err(|_| invalid("Invalid text plan"))?;
    Ok(HistoryText {
        at: r.recorded_at,
        id: r.id,
        uid: r.actor_uid,
        profile: r.profile,
        job: r.job,
        path: path.clone(),
    })
}
