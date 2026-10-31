//! Qualified, cold scheduler-state component. No filesystem, dispatch or recovery.
//! The installed scheduler keeps schema16; this codec produces schema17 only by
//! explicit cold conversion. `cohort` separately coordinates session/pool bytes;
//! no installed sidecars are converted or activated.
use super::*;
pub mod cohort;
pub(super) mod configuration;
/// Pure pre-executor decisions; does not enable the installed schema17 backend.
pub mod decisions;
mod unique;
pub(super) const VERSION: u32 = 17;

/// Exact library/name, without search paths, case folding or QTEMP adoption.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct QualifiedName(String);
impl QualifiedName {
    pub fn parse(value: &str) -> io::Result<Self> {
        let (library, object) = value
            .split_once('/')
            .ok_or_else(|| invalid("Explicit library/object required"))?;
        name(library)?;
        name(object)?;
        if library.eq_ignore_ascii_case("QTEMP") {
            return Err(invalid("Persistent registry cannot reference QTEMP"));
        }
        Ok(Self(value.into()))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Qualified catalog reference. IDs stay pinned; names never adopt a replacement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    pub name: QualifiedName,
    pub object_id: String,
}
impl Reference {
    pub fn new(spec: &str, object_id: &str) -> io::Result<Self> {
        catalog_id(object_id)?;
        Ok(Self {
            name: QualifiedName::parse(spec)?,
            object_id: object_id.into(),
        })
    }
}

pub(super) fn compatible_name(value: &str) -> io::Result<()> {
    if value.contains('/') {
        QualifiedName::parse(value).map(|_| ())
    } else {
        name(value)
    }
}

/// Interpret legacy bare references exclusively in QSYS. No search path,
/// case folding, alternate library or replacement-ID adoption.
pub(crate) fn canonical_name(value: &str) -> io::Result<QualifiedName> {
    compatible_name(value)?;
    QualifiedName::parse(&if value.contains('/') {
        value.into()
    } else {
        format!("QSYS/{value}")
    })
}

/// Exact stored representation. Lifecycle writers preserve the original bare
/// spelling in16/18;17 preserves the whole qualified name. No implicit case fold.
pub(crate) fn exact_key(state: &Snapshot, value: &str) -> io::Result<String> {
    let value = QualifiedName::parse(value)?;
    match state.version {
        VERSION => Ok(value.0),
        super::VERSION | super::ending::VERSION => value
            .0
            .strip_prefix("QSYS/")
            .map(str::to_owned)
            .ok_or_else(|| invalid("Legacy registry only contains QSYS associations")),
        _ => Err(invalid("Unsupported registry namespace")),
    }
}
/// Historical read/control CL normalization is confined to the installed16/18 namespace.
pub(crate) fn query_key(state: &Snapshot, value: &str) -> io::Result<String> {
    exact_key(
        state,
        &if matches!(state.version, super::VERSION | super::ending::VERSION) {
            value.to_ascii_uppercase()
        } else {
            value.into()
        },
    )
}
/// Bare control names retain their historical QSYS meaning. Qualified17 inputs
/// are exact; profile names and job names keep their separate contracts.
pub(crate) fn control_key(state: &Snapshot, value: &str) -> io::Result<String> {
    let input = if value.contains('/') {
        value.into()
    } else {
        value.to_ascii_uppercase()
    };
    query_key(state, canonical_name(&input)?.as_str())
}

// Preserve the namespace of each complete document, including all writers.
pub(super) fn validate_key(state: &Snapshot, value: &str) -> io::Result<()> {
    match state.version {
        VERSION => QualifiedName::parse(value).map(|_| ()),
        super::VERSION | super::ending::VERSION => name(value),
        _ => Err(invalid("Unsupported registry namespace")),
    }
}

// Installed16/18 is bare/QSYS; schema17 is exclusively qualified.
pub(super) fn validate_namespace(state: &Snapshot) -> io::Result<()> {
    let check = |value: &str| validate_key(state, value);
    let binding = |b: &QueueBinding| -> io::Result<()> {
        check(&b.queue)?;
        check(&b.subsystem)
    };
    let policy = |p: Option<&ExecutionPolicy>| -> io::Result<()> {
        if let Some(r) = p.and_then(|p| p.routing.as_ref()) {
            check(&r.subsystem)?;
        }
        Ok(())
    };
    for key in state
        .subsystems
        .keys()
        .chain(state.catalog_subsystems.keys())
    {
        check(key)?;
    }
    for (key, q) in &state.queues {
        check(key)?;
        check(&q.subsystem)?;
    }
    for (key, b) in &state.catalog_queues {
        check(key)?;
        binding(b)?;
    }
    for job in state.jobs.values() {
        check(&job.queue)?;
        if let Some(b) = &job.binding {
            binding(b)?;
        }
        policy(job.policy.as_ref())?;
    }
    for c in state.cursors.values() {
        check(&c.template.admission.queue)?;
        if let Some(b) = &c.binding {
            binding(b)?;
        }
        policy(c.template.admission.policy.as_ref())?;
    }
    for key in state
        .resources
        .queues
        .keys()
        .chain(state.resources.subsystems.keys())
    {
        check(key)?;
    }
    Ok(())
}

// Same registration decisions as the installed schema16 core; the owning caller
// validates the whole candidate before any commit. These grant no authority.
pub(super) fn insert_subsystem(
    state: &mut Snapshot,
    spec: &str,
    id: &str,
    max_active: u32,
) -> io::Result<()> {
    if state.subsystems.contains_key(spec) || state.catalog_subsystems.contains_key(spec) {
        return Err(invalid("Subsystem already configured; no replacement"));
    }
    state.subsystems.insert(
        spec.into(),
        Subsystem {
            active: false,
            max_active,
        },
    );
    state.catalog_subsystems.insert(spec.into(), id.into());
    Ok(())
}
pub(super) fn insert_queue(
    state: &mut Snapshot,
    binding: QueueBinding,
    max_active: u32,
) -> io::Result<()> {
    if state.queues.contains_key(&binding.queue)
        || state.catalog_queues.contains_key(&binding.queue)
    {
        return Err(invalid("Queue already configured; no replacement"));
    }
    state.queues.insert(
        binding.queue.clone(),
        JobQueue {
            subsystem: binding.subsystem.clone(),
            held: true,
            max_active,
        },
    );
    state.catalog_queues.insert(binding.queue.clone(), binding);
    Ok(())
}

fn qualify(state: &mut Snapshot) {
    fn spec(v: &mut String) {
        *v = format!("QSYS/{v}");
    }
    fn keys<T>(m: &mut BTreeMap<String, T>) {
        *m = std::mem::take(m)
            .into_iter()
            .map(|(k, v)| (format!("QSYS/{k}"), v))
            .collect();
    }
    fn binding(b: &mut QueueBinding) {
        spec(&mut b.queue);
        spec(&mut b.subsystem);
    }
    fn policy(p: Option<&mut ExecutionPolicy>) {
        if let Some(r) = p.and_then(|p| p.routing.as_mut()) {
            spec(&mut r.subsystem);
        }
    }
    keys(&mut state.subsystems);
    keys(&mut state.queues);
    keys(&mut state.catalog_subsystems);
    keys(&mut state.catalog_queues);
    keys(&mut state.resources.queues);
    keys(&mut state.resources.subsystems);
    for q in state.queues.values_mut() {
        spec(&mut q.subsystem);
    }
    for b in state.catalog_queues.values_mut() {
        binding(b);
    }
    for j in state.jobs.values_mut() {
        spec(&mut j.queue);
        if let Some(b) = &mut j.binding {
            binding(b);
        }
        policy(j.policy.as_mut());
    }
    for c in state.cursors.values_mut() {
        spec(&mut c.template.admission.queue);
        if let Some(b) = &mut c.binding {
            binding(b);
        }
        policy(c.template.admission.policy.as_mut());
    }
    state.version = VERSION;
}

/// A complete scheduler-state document, not a live scheduler or installed store.
/// Captured commands, context, definitions, results, IDs and temporal provenance
/// are retained. Only registry namespace references are converted.
#[derive(Clone, Debug)]
pub struct Registry {
    state: Snapshot,
}
impl Default for Registry {
    fn default() -> Self {
        Self {
            state: Snapshot {
                version: VERSION,
                ..Snapshot::default()
            },
        }
    }
}
impl Registry {
    /// Read schema16 as QSYS or schema17 as qualified, without writes or recovery.
    /// Older formats must first use their separately existing upgrade contract.
    pub fn read(bytes: &[u8]) -> io::Result<Self> {
        if bytes.len() as u64 > MAX_STATE_BYTES {
            return Err(invalid("Registry input capacity exceeded"));
        }
        unique::check(bytes)?;
        let mut state: Snapshot = serde_json::from_slice(bytes).map_err(invalid)?;
        state.validate()?;
        if !state.endings.is_empty() {
            return Err(invalid(
                "Controlled-ending ledger cannot be qualified as another registry",
            ));
        }
        if state.version == super::VERSION {
            qualify(&mut state);
        }
        state.validate()?;
        Ok(Self { state })
    }
    pub fn snapshot(&self) -> &Snapshot {
        &self.state
    }

    fn cold(&self) -> io::Result<()> {
        if self.state.jobs.values().any(|j| {
            j.state.consumes_slot()
                || (j.state == JobState::Interrupted
                    && j.result != Some(JobResult::InterruptedAcknowledged))
        }) {
            return Err(invalid(
                "Cold conversion requires no claimed or unresolved attempts; state is not changed",
            ));
        }
        Ok(())
    }
    /// Explicit byte-only cold conversion. Caller owns its synthetic/offline
    /// inputs; this API cannot establish physical quiescence or migrate sidecars.
    pub fn encode_cold(&self) -> io::Result<Vec<u8>> {
        self.cold()?;
        self.state.validate()?;
        let bytes = serde_json::to_vec(&self.state).map_err(invalid)?;
        if bytes.len() as u64 > MAX_STATE_BYTES {
            return Err(invalid("Registry output capacity exceeded"));
        }
        Ok(bytes)
    }
    fn change<T>(&mut self, edit: impl FnOnce(&mut Snapshot) -> io::Result<T>) -> io::Result<T> {
        self.cold()?;
        let mut proposed = self.clone();
        let result = edit(&mut proposed.state)?;
        proposed.encode_cold()?;
        *self = proposed;
        Ok(result)
    }
    pub fn register_subsystem(&mut self, reference: &Reference, max_active: u32) -> io::Result<()> {
        self.change(|s| {
            insert_subsystem(s, reference.name.as_str(), &reference.object_id, max_active)
        })
    }
    pub fn register_queue(
        &mut self,
        queue: &Reference,
        subsystem: &Reference,
        max_active: u32,
    ) -> io::Result<()> {
        self.change(|s| {
            insert_queue(
                s,
                QueueBinding {
                    queue: queue.name.as_str().into(),
                    queue_id: queue.object_id.clone(),
                    subsystem: subsystem.name.as_str().into(),
                    subsystem_id: subsystem.object_id.clone(),
                },
                max_active,
            )
        })
    }
    /// Exact name+ID query, never an authority grant or replacement adoption.
    pub fn queue(&self, reference: &Reference) -> io::Result<&QueueBinding> {
        self.state
            .catalog_queues
            .get(reference.name.as_str())
            .filter(|b| b.queue_id == reference.object_id)
            .ok_or_else(|| invalid("Qualified queue reference absent or changed"))
    }
}

#[cfg(test)]
mod tests;
