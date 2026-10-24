//! Durable scheduling decisions for a trusted, single-owner runtime.
//!
//! This module neither authenticates callers nor launches/signals processes.
//! The service must supply authenticated context and an identity-preserving
//! executor before exposing these operations as commands. A durable Starting
//! claim precedes launch; uncertain attempts are never automatically retried.

pub mod aging;
pub mod dispatch_priority;
pub mod execution;
pub mod pools;
pub mod priority;
mod process_observation;
pub mod queue_control;
pub use process_observation::ProcessSample;

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

pub mod calendar;
pub mod cursors;
pub mod recurrence;
pub mod resources;
pub mod routing;
mod sessions;
pub use sessions::{SessionBinding, SessionId};

const VERSION: u32 = 16;
const MAX_STATE_BYTES: u64 = 16 * 1024 * 1024;

fn invalid(message: impl ToString) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_string())
}

fn name(value: &str) -> io::Result<()> {
    crate::object::validate_object_name(value).map_err(invalid)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobContext {
    pub uid: u32,
    pub gid: u32,
    pub supplementary_gids: Vec<u32>,
    pub profile: String,
    pub current_library: String,
    pub library_list: Vec<String>,
}

impl JobContext {
    fn validate(&self) -> io::Result<()> {
        name(&self.profile)?;
        name(&self.current_library)?;
        if self.library_list.is_empty()
            || self.library_list.len() > 250
            || self.library_list.iter().collect::<BTreeSet<_>>().len() != self.library_list.len()
            || self.supplementary_gids.len() > 65536
            || self
                .supplementary_gids
                .iter()
                .collect::<BTreeSet<_>>()
                .len()
                != self.supplementary_gids.len()
        {
            return Err(invalid("Invalid job context"));
        }
        for library in &self.library_list {
            name(library)?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobQueue {
    pub subsystem: String,
    pub held: bool,
    pub max_active: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Subsystem {
    pub active: bool,
    pub max_active: u32,
}

/// Immutable catalog identities, separate from mutable dispatch settings.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QueueBinding {
    pub queue: String,
    pub queue_id: String,
    pub subsystem: String,
    pub subsystem_id: String,
}
fn catalog_id(id: &str) -> io::Result<()> {
    if id.is_empty() || id.len() > 128 || !id.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(invalid("Invalid catalog identity"));
    }
    Ok(())
}
impl QueueBinding {
    fn validate(&self) -> io::Result<()> {
        name(&self.queue)?;
        name(&self.subsystem)?;
        catalog_id(&self.queue_id)?;
        catalog_id(&self.subsystem_id)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum JobState {
    Queued,
    Held,
    Starting,
    Running,
    RunningHeld,
    Ending,
    Ended,
    Completed,
    Failed,
    Cancelled,
    Interrupted,
}

impl JobState {
    fn consumes_slot(self) -> bool {
        matches!(
            self,
            Self::Starting | Self::Running | Self::RunningHeld | Self::Ending
        )
    }
}

impl std::fmt::Display for JobState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Queued => "JOBQ",
            Self::Held | Self::RunningHeld => "HELD",
            Self::Starting => "STARTING",
            Self::Running => "ACTIVE",
            Self::Ending => "ENDING",
            Self::Ended => "ENDED",
            Self::Completed => "COMPLETED",
            Self::Failed => "FAILED",
            Self::Cancelled => "CANCELLED",
            Self::Interrupted => "INTERRUPTED",
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProcessIdentity {
    pub pid: u32,
    pub boot_id: String,
    pub start_ticks: u64,
}

impl ProcessIdentity {
    /// Read Linux process identity without signalling or trusting a persisted PID.
    pub fn read(pid: u32) -> io::Result<Self> {
        if pid == 0 {
            return Err(invalid("PID must be positive"));
        }
        let stat = fs::read_to_string(format!("/proc/{pid}/stat"))?;
        let boot_id = crate::boot_id::read()?.trim().to_string();
        Self::from_stat(pid, boot_id, &stat)
    }

    fn from_stat(pid: u32, boot_id: String, stat: &str) -> io::Result<Self> {
        // comm may contain spaces and parentheses; the final ')' ends field 2.
        let close = stat
            .rfind(')')
            .ok_or_else(|| invalid("Invalid process stat"))?;
        let recorded_pid: u32 = stat
            .split_once(' ')
            .ok_or_else(|| invalid("Invalid process stat"))?
            .0
            .parse()
            .map_err(invalid)?;
        let start_ticks = stat[close + 1..]
            .split_whitespace()
            .nth(19)
            .ok_or_else(|| invalid("Missing process start time"))?
            .parse()
            .map_err(invalid)?;
        let identity = Self {
            pid,
            boot_id,
            start_ticks,
        };
        identity.validate()?;
        if recorded_pid != pid {
            return Err(invalid("Process identity differs from requested PID"));
        }
        Ok(identity)
    }

    fn validate(&self) -> io::Result<()> {
        if self.pid == 0
            || self.boot_id.is_empty()
            || self.boot_id.len() > 128
            || !self
                .boot_id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        {
            return Err(invalid("Invalid process identity"));
        }
        Ok(())
    }

    pub fn is_current(&self) -> io::Result<bool> {
        match Self::read(self.pid) {
            Ok(current) => Ok(&current == self),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(error),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum JobResult {
    Exit(i32),
    Signal(i32),
    LaunchError(String),
    Cancelled,
    Missed,
    Interrupted,
    InterruptedAcknowledged,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DefinitionRef {
    pub spec: String,
    pub id: String,
    pub digest: String,
}
impl DefinitionRef {
    pub(crate) fn validate(&self) -> io::Result<()> {
        let (library, object) = self
            .spec
            .split_once('/')
            .ok_or_else(|| invalid("Qualified definition required"))?;
        name(library)?;
        name(object)?;
        if library == "QTEMP"
            || self.id.is_empty()
            || self.id.len() > 128
            || !self.id.bytes().all(|b| b.is_ascii_graphic())
            || self.digest.len() != 64
            || !self.digest.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(invalid("Invalid definition identity/digest"));
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExecutionPolicy {
    pub jobd: DefinitionRef,
    pub class: DefinitionRef,
    pub cpu_seconds: u64,
    pub memory_mb: u64,
    pub elapsed_seconds: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_priority: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aging_step: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub routing: Option<routing::RoutingAdmission>,
}
impl ExecutionPolicy {
    pub fn validate(&self) -> io::Result<()> {
        self.jobd.validate()?;
        self.class.validate()?;
        priority::validate(self.run_priority)?;
        aging::validate_step(self.aging_step)?;
        if let Some(routing) = &self.routing {
            routing.validate()?;
        }
        if !(1..=20).contains(&self.cpu_seconds)
            || !(64..=2048).contains(&self.memory_mb)
            || !(1..=crate::scheduler::execution::MAX_SECONDS).contains(&self.elapsed_seconds)
        {
            return Err(invalid("Class exceeds bounded runner policy"));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScheduledJob {
    pub number: u64,
    pub name: String,
    pub queue: String,
    pub context: JobContext,
    pub command: String,
    /// Smaller numbers run first. Equal priorities preserve submission order.
    pub priority: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dispatch_age: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy: Option<ExecutionPolicy>,
    #[serde(default = "execution::default_seconds")]
    pub host_execution_seconds: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub binding: Option<QueueBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occurrence: Option<calendar::Occurrence>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub series: Option<recurrence::SeriesBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<cursors::Member>,
    pub state: JobState,
    pub process: Option<ProcessIdentity>,
    pub result: Option<JobResult>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    pub version: u32,
    pub next_number: u64,
    pub subsystems: BTreeMap<String, Subsystem>,
    pub queues: BTreeMap<String, JobQueue>,
    pub jobs: BTreeMap<u64, ScheduledJob>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub catalog_subsystems: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub catalog_queues: BTreeMap<String, QueueBinding>,
    #[serde(default, skip_serializing_if = "resources::Budgets::is_empty")]
    pub resources: resources::Budgets,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub cursors: BTreeMap<u64, cursors::Cursor>,
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            version: VERSION,
            next_number: 1,
            subsystems: BTreeMap::new(),
            queues: BTreeMap::new(),
            jobs: BTreeMap::new(),
            catalog_subsystems: BTreeMap::new(),
            catalog_queues: BTreeMap::new(),
            resources: resources::Budgets::default(),
            cursors: BTreeMap::new(),
        }
    }
}

impl Snapshot {
    fn validate(&self) -> io::Result<()> {
        if self.version != VERSION || self.next_number == 0 {
            return Err(invalid("Unsupported scheduler state version or sequence"));
        }
        resources::validate(self)?;
        recurrence::validate(self)?;
        cursors::validate(self)?;
        for job in self.jobs.values() {
            if let Some(o) = &job.occurrence {
                o.validate()?;
            }
        }
        for (key, subsystem) in &self.subsystems {
            name(key)?;
            if subsystem.max_active == 0 {
                return Err(invalid("Subsystem limit must be positive"));
            }
        }
        for (key, queue) in &self.queues {
            name(key)?;
            if queue.max_active == 0 || !self.subsystems.contains_key(&queue.subsystem) {
                return Err(invalid("Invalid queue association or limit"));
            }
        }
        for (subsystem, id) in &self.catalog_subsystems {
            if !self.subsystems.contains_key(subsystem) {
                return Err(invalid("Catalog subsystem not configured"));
            }
            catalog_id(id)?;
        }
        for (queue, binding) in &self.catalog_queues {
            binding.validate()?;
            if binding.queue != *queue
                || self
                    .queues
                    .get(queue)
                    .is_none_or(|q| q.subsystem != binding.subsystem)
                || self.catalog_subsystems.get(&binding.subsystem) != Some(&binding.subsystem_id)
            {
                return Err(invalid("Catalog queue association inconsistent"));
            }
        }
        let ids = self
            .catalog_subsystems
            .values()
            .chain(self.catalog_queues.values().map(|b| &b.queue_id))
            .collect::<BTreeSet<_>>();
        if ids.len() != self.catalog_subsystems.len() + self.catalog_queues.len() {
            return Err(invalid("Duplicate catalog identity in scheduler registry"));
        }
        for (number, job) in &self.jobs {
            name(&job.name)?;
            job.context.validate()?;
            execution::validate(job.host_execution_seconds)?;
            aging::validate_job(job)?;
            if let Some(binding) = &job.binding {
                binding.validate()?;
                if self.catalog_queues.get(&job.queue) != Some(binding) {
                    return Err(invalid("Job catalog association changed"));
                }
            }
            if let Some(policy) = &job.policy {
                policy.validate()?;
                if let Some(routing) = &policy.routing {
                    routing.verify_binding(job.binding.as_ref().ok_or_else(|| {
                        invalid("Routed admission requires a catalog queue binding")
                    })?)?;
                }
            }
            if *number == 0
                || *number != job.number
                || *number >= self.next_number
                || !self.queues.contains_key(&job.queue)
                || !(1..=99).contains(&job.priority)
                || job.command.trim().is_empty()
                || job.command.len() > 65536
                || job.command.contains('\0')
            {
                return Err(invalid("Invalid scheduled job"));
            }
            if let Some(process) = &job.process {
                process.validate()?;
            }
            let valid_state = match job.state {
                JobState::Queued | JobState::Held | JobState::Starting => {
                    job.process.is_none() && job.result.is_none()
                }
                JobState::Running | JobState::RunningHeld | JobState::Ending => {
                    job.process.is_some() && job.result.is_none()
                }
                JobState::Ended => {
                    job.process.is_some()
                        && matches!(
                            job.result,
                            Some(JobResult::Exit(_) | JobResult::Signal(1..))
                        )
                }
                JobState::Completed => {
                    job.process.is_some() && job.result == Some(JobResult::Exit(0))
                }
                JobState::Failed => {
                    matches!(&job.result, Some(JobResult::Exit(code)) if *code != 0)
                        && job.process.is_some()
                        || matches!(&job.result, Some(JobResult::Signal(signal)) if *signal > 0)
                            && job.process.is_some()
                        || matches!(&job.result, Some(JobResult::LaunchError(message)) if !message.is_empty())
                            && job.process.is_none()
                }
                JobState::Cancelled => {
                    job.process.is_none()
                        && (job.result == Some(JobResult::Cancelled)
                            || (job.result == Some(JobResult::Missed)
                                && job
                                    .occurrence
                                    .as_ref()
                                    .is_some_and(|o| o.missed == calendar::MissedPolicy::Skip)))
                }
                JobState::Interrupted => matches!(
                    job.result,
                    Some(JobResult::Interrupted | JobResult::InterruptedAcknowledged)
                ),
            };
            if !valid_state {
                return Err(invalid("Inconsistent scheduler transition/result"));
            }
        }
        Ok(())
    }
}

pub struct Scheduler {
    directory: PathBuf,
    _lock: File,
    state: Snapshot,
    sessions: sessions::Bindings,
    poisoned: bool,
}

impl Scheduler {
    /// Own a private service directory exclusively. Recovery persists uncertain
    /// attempts as Interrupted before returning. No processes are killed/retried.
    pub fn open(directory: &Path) -> io::Result<Self> {
        match fs::DirBuilder::new().mode(0o700).create(directory) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
        let metadata = fs::symlink_metadata(directory)?;
        if !metadata.is_dir()
            || metadata.uid() != unsafe { libc::geteuid() }
            || metadata.mode() & 0o077 != 0
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Scheduler directory must be private and owned by the service",
            ));
        }
        let lock = crate::service::lock_catalog_root(directory)?;
        let path = directory.join("state.json");
        let mut state = match OpenOptions::new()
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
                    || metadata.len() > MAX_STATE_BYTES
                {
                    return Err(invalid("Unsafe or oversized scheduler state file"));
                }
                let bytes = crate::persistence::read_bounded(file, MAX_STATE_BYTES)?;
                serde_json::from_slice::<Snapshot>(&bytes).map_err(invalid)?
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Snapshot::default(),
            Err(error) => return Err(error),
        };
        let legacy_version = state.version;
        let migrated = matches!(state.version, 1..=15);
        if state.version < 16
            && state
                .resources
                .profiles
                .values()
                .any(|b| b.max_active_jobs.is_some())
        {
            return Err(invalid(
                "Legacy scheduler schema cannot contain profile active-attempt ceilings",
            ));
        }
        if state.version < 15 && !state.resources.profiles.is_empty() {
            return Err(invalid(
                "Legacy scheduler schema cannot contain profile resource budgets",
            ));
        }
        if state.version < 14
            && (state
                .jobs
                .values()
                .any(|j| j.dispatch_age.is_some() || aging::step(j.policy.as_ref()).is_some())
                || state
                    .cursors
                    .values()
                    .any(|c| aging::step(c.template.admission.policy.as_ref()).is_some()))
        {
            return Err(invalid(
                "Legacy scheduler schema cannot contain dispatch aging",
            ));
        }
        if state.version < 13
            && (state
                .jobs
                .values()
                .any(|j| j.policy.as_ref().is_some_and(|p| p.run_priority.is_some()))
                || state.cursors.values().any(|c| {
                    c.template
                        .admission
                        .policy
                        .as_ref()
                        .is_some_and(|p| p.run_priority.is_some())
                }))
        {
            return Err(invalid(
                "Legacy scheduler schema cannot contain runtime priority",
            ));
        }
        if state.version < 12
            && (state
                .jobs
                .values()
                .any(|j| j.policy.as_ref().is_some_and(|p| p.elapsed_seconds > 30))
                || state.cursors.values().any(|c| {
                    c.template
                        .admission
                        .policy
                        .as_ref()
                        .is_some_and(|p| p.elapsed_seconds > 30)
                }))
        {
            return Err(invalid(
                "Legacy scheduler schema cannot contain extended class deadline",
            ));
        }
        if state.version < 11
            && (state
                .jobs
                .values()
                .any(|j| j.host_execution_seconds != execution::DEFAULT_SECONDS)
                || state.cursors.values().any(|c| {
                    c.template.admission.host_execution_seconds != execution::DEFAULT_SECONDS
                }))
        {
            return Err(invalid(
                "Legacy schema cannot contain extended host execution budgets",
            ));
        }
        if state.version < 10
            && (!state.cursors.is_empty() || state.jobs.values().any(|j| j.cursor.is_some()))
        {
            return Err(invalid("Legacy schema cannot contain cursor ledger"));
        }
        if state.version < 9
            && state
                .jobs
                .values()
                .any(|j| j.series.as_ref().is_some_and(|b| b.cadence.is_some()))
        {
            return Err(invalid(
                "Legacy schema cannot contain explicit recurrence cadence",
            ));
        }
        if state.version < 8 && state.jobs.values().any(|j| j.series.is_some()) {
            return Err(invalid("Legacy schema cannot contain recurrence ledger"));
        }
        if state.version < 7 && state.jobs.values().any(|j| j.occurrence.is_some()) {
            return Err(invalid("Legacy schema cannot contain calendar occurrences"));
        }
        if state.version < 6 && !state.resources.is_empty() {
            return Err(invalid("Legacy schema cannot contain resource budgets"));
        }
        if state.version < 5
            && state.jobs.values().any(|job| {
                job.policy
                    .as_ref()
                    .is_some_and(|policy| policy.routing.is_some())
            })
        {
            return Err(invalid("Legacy schema cannot contain routing admission"));
        }
        if matches!(state.version, 1 | 2) && state.jobs.values().any(|job| job.policy.is_some()) {
            return Err(invalid("Legacy schema cannot contain class policy"));
        }
        if matches!(state.version, 1..=3)
            && (!state.catalog_queues.is_empty()
                || !state.catalog_subsystems.is_empty()
                || state.jobs.values().any(|job| job.binding.is_some()))
        {
            return Err(invalid("Legacy schema cannot contain catalog bindings"));
        }
        if migrated {
            state.version = VERSION;
            if legacy_version < 9 {
                for job in state.jobs.values_mut() {
                    if let Some(binding) = &mut job.series {
                        binding.cadence = Some(calendar::Cadence::Daily);
                    }
                }
            }
        }
        state.validate()?;
        let sessions = sessions::Bindings::open(directory, &state)?;
        let mut scheduler = Self {
            directory: directory.into(),
            _lock: lock,
            state,
            sessions,
            poisoned: false,
        };
        if migrated
            || scheduler
                .state
                .jobs
                .values()
                .any(|job| job.state.consumes_slot())
        {
            scheduler.change(|state| {
                for job in state
                    .jobs
                    .values_mut()
                    .filter(|job| job.state.consumes_slot())
                {
                    job.state = JobState::Interrupted;
                    job.result = Some(JobResult::Interrupted);
                }
                Ok(())
            })?;
        }
        Ok(scheduler)
    }

    fn healthy(&self) -> io::Result<()> {
        if self.poisoned {
            Err(io::Error::other(
                "Scheduler persistence uncertain; reopen and recover before continuing",
            ))
        } else {
            self.sessions.healthy()
        }
    }

    /// Trusted-core association, not an authorization or a process adoption API.
    pub fn bind_session(
        &mut self,
        number: u64,
        id: SessionId,
        context: &JobContext,
    ) -> io::Result<()> {
        self.healthy()?;
        self.sessions.bind(&self.state, number, id, context)
    }

    /// Captured session preparation result, never a database-health or authority grant.
    pub fn bind_session_database(
        &mut self,
        number: u64,
        id: SessionId,
        context: &JobContext,
        database: bool,
    ) -> io::Result<()> {
        self.healthy()?;
        self.sessions
            .bind_database(&self.state, number, id, context, database)
    }

    /// Trusted core only: service must authenticate rights and pinned namespace.
    pub fn set_resource_budget(
        &mut self,
        scope: resources::Scope,
        target: &str,
        limit: Option<resources::Budget>,
    ) -> io::Result<()> {
        self.change(|state| resources::set(state, scope, target, limit))
    }
    /// Trusted core: caller authenticates the reviewed catalog/NSS profile pair.
    pub fn set_profile_resource_budget(
        &mut self,
        profile: &str,
        object_id: &str,
        uid: u32,
        limit: Option<resources::Budget>,
    ) -> io::Result<()> {
        self.change(|state| resources::set_profile(state, profile, object_id, uid, limit))
    }

    /// Trusted core: caller authenticates the reviewed catalog/NSS profile pair.
    pub fn set_profile_resource_budget_with_active_limit(
        &mut self,
        profile: &str,
        object_id: &str,
        uid: u32,
        limit: Option<resources::Budget>,
        active: resources::ActiveLimitChange,
    ) -> io::Result<()> {
        self.change(|state| {
            resources::set_profile_with_active_limit(state, profile, object_id, uid, limit, active)
        })
    }

    /// Historical correlation only. Absence never permits inference from PID/name.
    pub fn session_binding(&self, number: u64) -> io::Result<Option<&SessionBinding>> {
        self.healthy()?;
        self.sessions.get(number)
    }

    pub fn snapshot(&self) -> io::Result<&Snapshot> {
        self.healthy()?;
        Ok(&self.state)
    }

    fn change<T>(
        &mut self,
        operation: impl FnOnce(&mut Snapshot) -> io::Result<T>,
    ) -> io::Result<T> {
        self.healthy()?;
        let mut next = self.state.clone();
        let result = operation(&mut next)?;
        next.validate()?;
        let bytes = serde_json::to_vec(&next).map_err(invalid)?;
        if bytes.len() as u64 > MAX_STATE_BYTES {
            return Err(invalid("Scheduler state capacity exceeded"));
        }
        if let Err(error) =
            crate::persistence::atomic_write(&self.directory.join("state.json"), &bytes, 0o600)
        {
            // atomic_write can fail after rename. Never continue with stale memory.
            self.poisoned = true;
            return Err(error);
        }
        self.state = next;
        Ok(result)
    }

    /// Pin an explicitly verified catalog identity. No implicit replacement.
    pub fn bind_catalog_subsystem(&mut self, subsystem: &str, id: &str) -> io::Result<()> {
        if self
            .state
            .catalog_subsystems
            .get(subsystem)
            .is_some_and(|old| old == id)
        {
            return self.healthy();
        }
        self.change(|state| {
            if state.catalog_subsystems.contains_key(subsystem) {
                return Err(invalid("Subsystem catalog identity already pinned"));
            }
            state.catalog_subsystems.insert(subsystem.into(), id.into());
            Ok(())
        })
    }
    pub fn bind_catalog_queue(&mut self, queue: &str, binding: QueueBinding) -> io::Result<()> {
        if self.state.catalog_queues.get(queue) == Some(&binding) {
            return self.healthy();
        }
        self.change(|state| {
            if state.catalog_queues.contains_key(queue) {
                return Err(invalid("Queue catalog identity already pinned"));
            }
            state.catalog_queues.insert(queue.into(), binding);
            Ok(())
        })
    }

    /// Register only an explicitly reviewed object, as one durable decision.
    pub fn register_catalog_subsystem(
        &mut self,
        subsystem: &str,
        id: &str,
        max_active: u32,
    ) -> io::Result<()> {
        self.change(|state| {
            if state.subsystems.contains_key(subsystem)
                || state.catalog_subsystems.contains_key(subsystem)
            {
                return Err(invalid("Subsystem already configured; no replacement"));
            }
            state.subsystems.insert(
                subsystem.into(),
                Subsystem {
                    active: false,
                    max_active,
                },
            );
            state.catalog_subsystems.insert(subsystem.into(), id.into());
            Ok(())
        })
    }
    pub fn register_catalog_queue(
        &mut self,
        binding: QueueBinding,
        max_active: u32,
    ) -> io::Result<()> {
        self.change(|state| {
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
        })
    }
    /// No history purge: every durable job reference prevents detachment.
    pub fn unregister_catalog_queue(&mut self, queue: &str, id: &str) -> io::Result<()> {
        self.change(|state| {
            let binding = state
                .catalog_queues
                .get(queue)
                .ok_or_else(|| invalid("Queue catalog binding missing"))?;
            if binding.queue_id != id
                || !state.queues[queue].held
                || state.jobs.values().any(|j| {
                    j.queue == queue || j.binding.as_ref().is_some_and(|b| b.queue_id == id)
                })
            {
                return Err(invalid(
                    "Queue identity, hold or durable references prevent detachment",
                ));
            }
            state.resources.queues.remove(queue);
            state.catalog_queues.remove(queue);
            state.queues.remove(queue);
            Ok(())
        })
    }
    pub fn unregister_catalog_subsystem(&mut self, subsystem: &str, id: &str) -> io::Result<()> {
        self.change(|state| {
            if state.catalog_subsystems.get(subsystem).map(String::as_str) != Some(id)
                || state.subsystems.get(subsystem).is_none_or(|s| s.active)
                || state.queues.values().any(|q| q.subsystem == subsystem)
                || state
                    .jobs
                    .values()
                    .any(|j| j.binding.as_ref().is_some_and(|b| b.subsystem_id == id))
            {
                return Err(invalid(
                    "Subsystem identity, activity or durable references prevent detachment",
                ));
            }
            state.resources.subsystems.remove(subsystem);
            state.catalog_subsystems.remove(subsystem);
            state.subsystems.remove(subsystem);
            Ok(())
        })
    }

    pub fn configure_subsystem(&mut self, subsystem: &str, settings: Subsystem) -> io::Result<()> {
        name(subsystem)?;
        self.change(|state| {
            state.subsystems.insert(subsystem.into(), settings);
            Ok(())
        })
    }

    pub fn configure_queue(&mut self, queue: &str, settings: JobQueue) -> io::Result<()> {
        name(queue)?;
        self.change(|state| {
            if state
                .catalog_queues
                .get(queue)
                .is_some_and(|b| b.subsystem != settings.subsystem)
            {
                return Err(invalid(
                    "Pinned queue association requires specialized lifecycle",
                ));
            }
            if let Some(previous) = state.queues.get(queue)
                && previous.subsystem != settings.subsystem
                && state
                    .jobs
                    .values()
                    .any(|job| job.queue == queue && job.state.consumes_slot())
            {
                return Err(invalid("Cannot move a queue with claimed jobs"));
            }
            state.queues.insert(queue.into(), settings);
            Ok(())
        })
    }

    pub fn submit(
        &mut self,
        job_name: &str,
        queue: &str,
        command: &str,
        context: JobContext,
        priority: u8,
    ) -> io::Result<u64> {
        self.submit_with_policy(job_name, queue, command, context, priority, None)
    }
    pub fn submit_with_policy(
        &mut self,
        job_name: &str,
        queue: &str,
        command: &str,
        context: JobContext,
        priority: u8,
        policy: Option<ExecutionPolicy>,
    ) -> io::Result<u64> {
        self.submit_occurrence(
            calendar::Admission {
                name: job_name.into(),
                queue: queue.into(),
                command: command.into(),
                context,
                priority,
                policy,
                host_execution_seconds: execution::DEFAULT_SECONDS,
            },
            None,
        )
    }
    pub fn submit_occurrence(
        &mut self,
        admission: calendar::Admission,
        occurrence: Option<calendar::Occurrence>,
    ) -> io::Result<u64> {
        let calendar::Admission {
            name: job_name,
            queue,
            command,
            context,
            priority,
            policy,
            host_execution_seconds,
        } = admission;
        self.change(|state| {
            resources::admission(state, &queue, &context, policy.as_ref())?;
            let number = state.next_number;
            state.next_number = number
                .checked_add(1)
                .ok_or_else(|| invalid("Job sequence exhausted"))?;
            state.jobs.insert(
                number,
                ScheduledJob {
                    number,
                    name: job_name,
                    queue: queue.clone(),
                    command,
                    context,
                    priority,
                    dispatch_age: aging::initial(policy.as_ref()),
                    policy,
                    host_execution_seconds,
                    binding: state.catalog_queues.get(&queue).cloned(),
                    occurrence,
                    series: None,
                    cursor: None,
                    state: JobState::Queued,
                    process: None,
                    result: None,
                },
            );
            Ok(number)
        })
    }

    /// Advisory read only. A true result is not a claim or authorization;
    /// the executor must recheck the fresh clock, catalog and all limits.
    pub fn claim_work_pending_at(&self, now: i64) -> io::Result<bool> {
        self.healthy()?;
        if now < 0 {
            return Err(invalid("Invalid UTC clock"));
        }
        Ok(self.has_missed_occurrences_at(now)
            || (!self.has_uncertain_dispatch_attempts()
                && self.eligible_jobs_at(now).next().is_some()))
    }
    fn has_missed_occurrences_at(&self, now: i64) -> bool {
        self.state.jobs.values().any(|job| {
            matches!(job.state, JobState::Queued | JobState::Held)
                && job.occurrence.as_ref().is_some_and(|o| o.missed_at(now))
        })
    }
    fn has_uncertain_dispatch_attempts(&self) -> bool {
        self.state
            .jobs
            .values()
            .any(|job| job.result == Some(JobResult::Interrupted))
    }
    fn eligible_jobs_at(&self, now: i64) -> impl Iterator<Item = u64> + '_ {
        self.state
            .jobs
            .values()
            .filter(move |job| {
                if job.state != JobState::Queued
                    || job.occurrence.as_ref().is_some_and(|o| now < o.due_utc)
                {
                    return false;
                }
                let queue = &self.state.queues[&job.queue];
                let subsystem = &self.state.subsystems[&queue.subsystem];
                resources::eligible(&self.state, job)
                    && !queue.held
                    && subsystem.active
                    && self
                        .state
                        .jobs
                        .values()
                        .filter(|other| other.state.consumes_slot() && other.queue == job.queue)
                        .count()
                        < queue.max_active as usize
                    && self
                        .state
                        .jobs
                        .values()
                        .filter(|other| {
                            other.state.consumes_slot()
                                && self.state.queues[&other.queue].subsystem == queue.subsystem
                        })
                        .count()
                        < subsystem.max_active as usize
            })
            .map(|job| job.number)
    }

    /// Reserve a concurrency slot durably BEFORE invoking an executor.
    /// Starting counts against both queue and subsystem limits.
    pub fn claim_next(&mut self) -> io::Result<Option<ScheduledJob>> {
        self.claim_next_at(calendar::utc_now()?)
    }
    /// Trusted injected UTC clock; no client clock parameter or host time changes.
    pub fn claim_next_at(&mut self, now: i64) -> io::Result<Option<ScheduledJob>> {
        self.healthy()?;
        if now < 0 {
            return Err(invalid("Invalid UTC clock"));
        }
        if self.has_missed_occurrences_at(now) {
            self.change(|state| {
                for job in state.jobs.values_mut() {
                    if matches!(job.state, JobState::Queued | JobState::Held)
                        && job.occurrence.as_ref().is_some_and(|o| o.missed_at(now))
                    {
                        job.state = JobState::Cancelled;
                        job.result = Some(JobResult::Missed);
                    }
                }
                Ok(())
            })?;
        }
        if self.has_uncertain_dispatch_attempts() {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "Uncertain attempts require operator reconciliation before dispatch",
            ));
        }
        let eligible = self.eligible_jobs_at(now).collect::<Vec<_>>();
        let number = eligible.iter().copied().min_by_key(|id| {
            let job = &self.state.jobs[id];
            (aging::effective(job), job.number)
        });
        let Some(number) = number else {
            return Ok(None);
        };
        self.change(|state| {
            for id in eligible.into_iter().filter(|id| *id != number) {
                aging::lost_opportunity(state.jobs.get_mut(&id).expect("validated job"));
            }
            let job = state.jobs.get_mut(&number).expect("validated job");
            job.state = JobState::Starting;
            Ok(Some(job.clone()))
        })
    }

    /// A trusted operator attests that an uncertain attempt has been reconciled.
    /// This never retries it. Known current processes must be handled by the
    /// executor first; unknown launch windows require explicit operator review.
    pub fn acknowledge_interrupted(&mut self, number: u64) -> io::Result<()> {
        self.change(|state| {
            let job = state
                .jobs
                .get_mut(&number)
                .ok_or_else(|| invalid("Unknown job"))?;
            if job.state != JobState::Interrupted || job.result != Some(JobResult::Interrupted) {
                return Err(invalid("Job is not awaiting recovery reconciliation"));
            }
            if let Some(identity) = &job.process
                && identity.is_current()?
            {
                return Err(io::Error::new(
                    io::ErrorKind::WouldBlock,
                    "Interrupted process identity is still present",
                ));
            }
            job.result = Some(JobResult::InterruptedAcknowledged);
            Ok(())
        })
    }

    pub fn mark_started(&mut self, number: u64, process: ProcessIdentity) -> io::Result<()> {
        self.change(|state| {
            let job = state
                .jobs
                .get_mut(&number)
                .ok_or_else(|| invalid("Unknown job"))?;
            if job.state != JobState::Starting {
                return Err(invalid("Job is not Starting"));
            }
            job.state = JobState::Running;
            job.process = Some(process);
            Ok(())
        })
    }

    pub(crate) fn acknowledge_hold(&mut self, number: u64, held: bool) -> io::Result<()> {
        self.change(|state| {
            let job = state
                .jobs
                .get_mut(&number)
                .ok_or_else(|| invalid("Unknown job"))?;
            if !matches!(job.state, JobState::Running | JobState::RunningHeld) {
                return Err(invalid("Job is not running"));
            }
            job.state = if held {
                JobState::RunningHeld
            } else {
                JobState::Running
            };
            Ok(())
        })
    }

    pub(crate) fn mark_ending(&mut self, number: u64) -> io::Result<()> {
        self.change(|state| {
            let job = state
                .jobs
                .get_mut(&number)
                .ok_or_else(|| invalid("Unknown job"))?;
            if !matches!(job.state, JobState::Running | JobState::RunningHeld) {
                return Err(invalid("Job is not running"));
            }
            job.state = JobState::Ending;
            Ok(())
        })
    }

    pub(crate) fn interrupt(&mut self, number: u64) -> io::Result<()> {
        self.change(|state| {
            let job = state
                .jobs
                .get_mut(&number)
                .ok_or_else(|| invalid("Unknown job"))?;
            if !job.state.consumes_slot() {
                return Err(invalid("Job has no uncertain attempt"));
            }
            job.state = JobState::Interrupted;
            job.result = Some(JobResult::Interrupted);
            Ok(())
        })
    }

    /// Record a verified executor result. This does not infer success from a
    /// missing PID or overwrite a terminal result after recovery.
    pub fn finish(&mut self, number: u64, result: JobResult) -> io::Result<()> {
        self.change(|state| {
            let job = state
                .jobs
                .get_mut(&number)
                .ok_or_else(|| invalid("Unknown job"))?;
            job.state = match (&result, job.state) {
                (JobResult::LaunchError(_), JobState::Starting) => JobState::Failed,
                (JobResult::Exit(_) | JobResult::Signal(_), JobState::Ending) => JobState::Ended,
                (JobResult::Exit(0), JobState::Running | JobState::RunningHeld) => {
                    JobState::Completed
                }
                (
                    JobResult::Exit(_) | JobResult::Signal(_),
                    JobState::Running | JobState::RunningHeld,
                ) => JobState::Failed,
                _ => return Err(invalid("Invalid completion transition")),
            };
            job.result = Some(result);
            Ok(())
        })
    }

    /// Only pending jobs are controlled here. A process hold needs an executor
    /// acknowledgment; changing its record alone would misrepresent suspension.
    pub fn hold_pending(&mut self, number: u64, held: bool) -> io::Result<()> {
        self.change(|state| {
            let job = state
                .jobs
                .get_mut(&number)
                .ok_or_else(|| invalid("Unknown job"))?;
            if !matches!(job.state, JobState::Queued | JobState::Held) {
                return Err(invalid("Only pending jobs can be held/released here"));
            }
            job.state = if held {
                JobState::Held
            } else {
                JobState::Queued
            };
            Ok(())
        })
    }

    /// Change only the dispatch priority of an ordinary pending submission.
    /// The existing commit path validates the complete next scheduler snapshot.
    pub fn change_pending_priority(
        &mut self,
        number: u64,
        priority: u8,
    ) -> io::Result<dispatch_priority::Change> {
        self.change(|state| {
            let job = state
                .jobs
                .get_mut(&number)
                .ok_or_else(|| invalid("Unknown job"))?;
            dispatch_priority::apply(job, priority)
        })
    }

    pub fn cancel_pending(&mut self, number: u64) -> io::Result<()> {
        self.change(|state| {
            let job = state
                .jobs
                .get_mut(&number)
                .ok_or_else(|| invalid("Unknown job"))?;
            if !matches!(job.state, JobState::Queued | JobState::Held) {
                return Err(invalid("Only pending jobs can be cancelled here"));
            }
            job.state = JobState::Cancelled;
            job.result = Some(JobResult::Cancelled);
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::process::Command;
    use std::sync::{Arc, Mutex};

    pub(super) fn context() -> JobContext {
        JobContext {
            uid: unsafe { libc::geteuid() },
            gid: unsafe { libc::getegid() },
            supplementary_gids: vec![17, 19],
            profile: "TEST".into(),
            current_library: "QGPL".into(),
            library_list: vec!["QTEMP".into(), "QGPL".into(), "QSYS".into()],
        }
    }

    pub(super) fn fixture(limit: u32) -> (tempfile::TempDir, Scheduler) {
        let root = tempfile::tempdir().unwrap();
        let mut scheduler = Scheduler::open(&root.path().join("scheduler")).unwrap();
        scheduler
            .configure_subsystem(
                "QBATCH",
                Subsystem {
                    active: true,
                    max_active: limit,
                },
            )
            .unwrap();
        scheduler
            .configure_queue(
                "QBATCH",
                JobQueue {
                    subsystem: "QBATCH".into(),
                    held: false,
                    max_active: limit,
                },
            )
            .unwrap();
        (root, scheduler)
    }

    pub(super) fn submit(scheduler: &mut Scheduler, priority: u8) -> u64 {
        scheduler
            .submit("TESTJOB", "QBATCH", "WRKSYSSTS", context(), priority)
            .unwrap()
    }

    fn process() -> ProcessIdentity {
        ProcessIdentity::read(std::process::id()).unwrap()
    }

    #[test]
    fn class_policy_is_durable_validated_and_legacy_schema_cannot_claim_it() {
        let (root, mut scheduler) = fixture(1);
        let dir = root.path().join("scheduler");
        let r = DefinitionRef {
            spec: "QGPL/DESC".into(),
            id: "id".into(),
            digest: "a".repeat(64),
        };
        let policy = ExecutionPolicy {
            jobd: r.clone(),
            class: DefinitionRef {
                spec: "QGPL/CLASS".into(),
                ..r
            },
            cpu_seconds: 1,
            memory_mb: 64,
            elapsed_seconds: 1,
            run_priority: None,
            aging_step: None,
            routing: None,
        };
        let before = scheduler.snapshot().unwrap().next_number;
        let mut invalid = policy.clone();
        invalid.cpu_seconds = 21;
        assert!(
            scheduler
                .submit_with_policy(
                    "TEST",
                    "QBATCH",
                    "CALL PGM(QGPL/P)",
                    context(),
                    50,
                    Some(invalid)
                )
                .is_err()
        );
        assert_eq!(scheduler.snapshot().unwrap().next_number, before);
        let n = scheduler
            .submit_with_policy(
                "TEST",
                "QBATCH",
                "CALL PGM(QGPL/P)",
                context(),
                50,
                Some(policy.clone()),
            )
            .unwrap();
        scheduler.claim_next().unwrap();
        drop(scheduler);
        let scheduler = Scheduler::open(&dir).unwrap();
        assert_eq!(
            scheduler.snapshot().unwrap().jobs[&n].policy.as_ref(),
            Some(&policy)
        );
        assert_eq!(
            scheduler.snapshot().unwrap().jobs[&n].state,
            JobState::Interrupted
        );
        let mut old = scheduler.snapshot().unwrap().clone();
        drop(scheduler);
        old.version = 3;
        crate::persistence::atomic_write(
            &dir.join("state.json"),
            &serde_json::to_vec(&old).unwrap(),
            0o600,
        )
        .unwrap();
        let migrated = Scheduler::open(&dir).unwrap();
        assert_eq!(
            migrated.snapshot().unwrap().jobs[&n].policy.as_ref(),
            Some(&policy)
        );
        assert!(migrated.snapshot().unwrap().jobs[&n].binding.is_none());
        drop(migrated);
        old.version = 2;
        crate::persistence::atomic_write(
            &dir.join("state.json"),
            &serde_json::to_vec(&old).unwrap(),
            0o600,
        )
        .unwrap();
        assert!(Scheduler::open(&dir).is_err());
        old.jobs.get_mut(&n).unwrap().policy = None;
        crate::persistence::atomic_write(
            &dir.join("state.json"),
            &serde_json::to_vec(&old).unwrap(),
            0o600,
        )
        .unwrap();
        let scheduler = Scheduler::open(&dir).unwrap();
        assert_eq!(scheduler.snapshot().unwrap().version, VERSION);
        assert_eq!(scheduler.snapshot().unwrap().jobs[&n].number, n);
    }
    #[test]
    fn catalog_registry_phases_preserve_holds_limits_and_all_history() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("store");
        let mut s = Scheduler::open(&dir).unwrap();
        s.register_catalog_subsystem("SBS", "sbs-id", 1).unwrap();
        let b = QueueBinding {
            queue: "QUEUE".into(),
            queue_id: "queue-id".into(),
            subsystem: "SBS".into(),
            subsystem_id: "sbs-id".into(),
        };
        s.register_catalog_queue(b.clone(), 2).unwrap();
        let n = s
            .submit("FIRST", "QUEUE", "CALL PGM(QGPL/P)", context(), 50)
            .unwrap();
        let second = s
            .submit("SECOND", "QUEUE", "CALL PGM(QGPL/P)", context(), 50)
            .unwrap();
        assert!(s.claim_next().unwrap().is_none());
        s.configure_subsystem(
            "SBS",
            Subsystem {
                active: true,
                max_active: 1,
            },
        )
        .unwrap();
        assert!(s.claim_next().unwrap().is_none());
        s.configure_queue(
            "QUEUE",
            JobQueue {
                held: false,
                subsystem: "SBS".into(),
                max_active: 2,
            },
        )
        .unwrap();
        assert_eq!(s.claim_next().unwrap().unwrap().number, n);
        assert!(s.claim_next().unwrap().is_none());
        s.finish(
            n,
            JobResult::LaunchError("synthetic failure before executable".into()),
        )
        .unwrap();
        s.cancel_pending(second).unwrap();
        s.configure_queue(
            "QUEUE",
            JobQueue {
                held: true,
                subsystem: "SBS".into(),
                max_active: 2,
            },
        )
        .unwrap();
        s.configure_subsystem(
            "SBS",
            Subsystem {
                active: false,
                max_active: 1,
            },
        )
        .unwrap();
        let saved = s.snapshot().unwrap().clone();
        assert!(s.unregister_catalog_queue("QUEUE", "queue-id").is_err());
        assert!(s.unregister_catalog_subsystem("SBS", "sbs-id").is_err());
        assert_eq!(s.snapshot().unwrap(), &saved);
        drop(s);
        let s = Scheduler::open(&dir).unwrap();
        assert_eq!(s.snapshot().unwrap(), &saved);
        assert_eq!(s.snapshot().unwrap().jobs[&n].binding.as_ref(), Some(&b));
    }
    #[test]
    fn empty_catalog_detachment_is_atomic_reviewed_and_not_resurrected() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("store");
        let mut s = Scheduler::open(&dir).unwrap();
        let before = s.snapshot().unwrap().clone();
        assert!(s.register_catalog_subsystem("BAD", "id", 0).is_err());
        assert_eq!(s.snapshot().unwrap(), &before);
        s.register_catalog_subsystem("SBS", "id", 2).unwrap();
        let before = s.snapshot().unwrap().clone();
        assert!(s.register_catalog_subsystem("OTHER", "id", 1).is_err());
        assert!(s.unregister_catalog_subsystem("SBS", "stale").is_err());
        assert_eq!(s.snapshot().unwrap(), &before);
        let b = QueueBinding {
            queue: "QUEUE".into(),
            queue_id: "queue-id".into(),
            subsystem: "SBS".into(),
            subsystem_id: "id".into(),
        };
        s.register_catalog_queue(b, 1).unwrap();
        assert!(s.unregister_catalog_subsystem("SBS", "id").is_err());
        assert!(s.unregister_catalog_queue("QUEUE", "stale").is_err());
        s.unregister_catalog_queue("QUEUE", "queue-id").unwrap();
        s.unregister_catalog_subsystem("SBS", "id").unwrap();
        let before = s.snapshot().unwrap().clone();
        drop(s);
        let s = Scheduler::open(&dir).unwrap();
        assert_eq!(s.snapshot().unwrap(), &before);
        assert!(s.snapshot().unwrap().queues.is_empty());
        assert!(s.snapshot().unwrap().subsystems.is_empty());
    }

    #[test]
    fn catalog_bindings_are_atomic_immutable_and_survive_uncertain_recovery() {
        let (root, mut s) = fixture(1);
        let before = s.snapshot().unwrap().clone();
        assert!(s.bind_catalog_subsystem("MISSING", "id").is_err());
        assert_eq!(s.snapshot().unwrap(), &before);
        s.bind_catalog_subsystem("QBATCH", "subsystem-original")
            .unwrap();
        let b = QueueBinding {
            queue: "QBATCH".into(),
            queue_id: "queue-original".into(),
            subsystem: "QBATCH".into(),
            subsystem_id: "subsystem-original".into(),
        };
        let mut wrong = b.clone();
        wrong.subsystem_id = "different".into();
        assert!(s.bind_catalog_queue("QBATCH", wrong).is_err());
        s.bind_catalog_queue("QBATCH", b.clone()).unwrap();
        let n = submit(&mut s, 50);
        assert_eq!(s.snapshot().unwrap().jobs[&n].binding.as_ref(), Some(&b));
        let before = s.snapshot().unwrap().clone();
        assert!(s.bind_catalog_subsystem("QBATCH", "replacement").is_err());
        let mut wrong = b.clone();
        wrong.queue_id = "replacement".into();
        assert!(s.bind_catalog_queue("QBATCH", wrong).is_err());
        assert_eq!(s.snapshot().unwrap(), &before);
        s.bind_catalog_queue("QBATCH", b.clone()).unwrap();
        assert_eq!(s.snapshot().unwrap(), &before);
        s.claim_next().unwrap();
        let directory = s.directory.clone();
        drop(s);
        let mut s = Scheduler::open(&directory).unwrap();
        assert_eq!(s.snapshot().unwrap().jobs[&n].state, JobState::Interrupted);
        assert_eq!(s.snapshot().unwrap().jobs[&n].binding.as_ref(), Some(&b));
        assert!(s.claim_next().is_err());
        s.acknowledge_interrupted(n).unwrap();
        assert!(s.claim_next().unwrap().is_none());
        assert!(s.bind_catalog_subsystem("QBATCH", "replacement").is_err());
        drop(root);
    }
    #[test]
    fn legacy_jobs_preserve_sequence_without_inventing_catalog_admission() {
        let (_root, mut s) = fixture(1);
        let n = submit(&mut s, 50);
        let directory = s.directory.clone();
        let mut old = s.snapshot().unwrap().clone();
        old.version = 3;
        drop(s);
        crate::persistence::atomic_write(
            &directory.join("state.json"),
            &serde_json::to_vec(&old).unwrap(),
            0o600,
        )
        .unwrap();
        let mut s = Scheduler::open(&directory).unwrap();
        assert_eq!(s.snapshot().unwrap().jobs[&n].binding, None);
        assert_eq!(s.snapshot().unwrap().next_number, n + 1);
        s.bind_catalog_subsystem("QBATCH", "subsystem-new").unwrap();
        s.bind_catalog_queue(
            "QBATCH",
            QueueBinding {
                queue: "QBATCH".into(),
                queue_id: "queue-new".into(),
                subsystem: "QBATCH".into(),
                subsystem_id: "subsystem-new".into(),
            },
        )
        .unwrap();
        assert_eq!(s.snapshot().unwrap().jobs[&n].binding, None);
        let admitted = submit(&mut s, 50);
        assert!(s.snapshot().unwrap().jobs[&admitted].binding.is_some());
        let mut invalid = s.snapshot().unwrap().clone();
        drop(s);
        invalid.version = 3;
        crate::persistence::atomic_write(
            &directory.join("state.json"),
            &serde_json::to_vec(&invalid).unwrap(),
            0o600,
        )
        .unwrap();
        assert!(Scheduler::open(&directory).is_err());
    }

    #[test]
    fn held_queue_accepts_pending_jobs_without_dispatching_and_survives_restart() {
        let (root, mut scheduler) = fixture(2);
        scheduler
            .configure_queue(
                "QBATCH",
                JobQueue {
                    subsystem: "QBATCH".into(),
                    held: true,
                    max_active: 2,
                },
            )
            .unwrap();
        let number = submit(&mut scheduler, 50);
        assert!(scheduler.claim_next().unwrap().is_none());
        drop(scheduler);
        let mut scheduler = Scheduler::open(&root.path().join("scheduler")).unwrap();
        assert_eq!(
            scheduler.snapshot().unwrap().jobs[&number].context,
            context()
        );
        assert!(scheduler.claim_next().unwrap().is_none());
        scheduler
            .configure_queue(
                "QBATCH",
                JobQueue {
                    subsystem: "QBATCH".into(),
                    held: false,
                    max_active: 2,
                },
            )
            .unwrap();
        assert_eq!(scheduler.claim_next().unwrap().unwrap().number, number);
    }

    #[test]
    fn priority_and_fifo_order_exclude_held_jobs() {
        let (_root, mut scheduler) = fixture(4);
        let slow = submit(&mut scheduler, 70);
        let first = submit(&mut scheduler, 10);
        let held = submit(&mut scheduler, 1);
        let second = submit(&mut scheduler, 10);
        scheduler.hold_pending(held, true).unwrap();
        assert_eq!(scheduler.claim_next().unwrap().unwrap().number, first);
        assert_eq!(scheduler.claim_next().unwrap().unwrap().number, second);
        scheduler.hold_pending(held, false).unwrap();
        assert_eq!(scheduler.claim_next().unwrap().unwrap().number, held);
        assert_eq!(scheduler.claim_next().unwrap().unwrap().number, slow);
        assert!(scheduler.claim_next().unwrap().is_none());
    }

    #[test]
    fn concurrent_claims_reserve_slots_before_process_launch() {
        let (_root, mut scheduler) = fixture(2);
        for _ in 0..20 {
            submit(&mut scheduler, 50);
        }
        let shared = Arc::new(Mutex::new(scheduler));
        let results = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..20)
                .map(|_| {
                    let shared = shared.clone();
                    scope.spawn(move || {
                        shared
                            .lock()
                            .unwrap()
                            .claim_next()
                            .unwrap()
                            .map(|job| job.number)
                    })
                })
                .collect();
            handles
                .into_iter()
                .filter_map(|handle| handle.join().unwrap())
                .collect::<BTreeSet<_>>()
        });
        assert_eq!(results.len(), 2);
        let scheduler = shared.lock().unwrap();
        assert_eq!(
            scheduler
                .snapshot()
                .unwrap()
                .jobs
                .values()
                .filter(|job| job.state == JobState::Starting)
                .count(),
            2
        );
    }

    #[test]
    fn subsystem_limit_is_shared_by_multiple_queues() {
        let (_root, mut scheduler) = fixture(1);
        scheduler
            .configure_queue(
                "SECOND",
                JobQueue {
                    subsystem: "QBATCH".into(),
                    held: false,
                    max_active: 4,
                },
            )
            .unwrap();
        let first = submit(&mut scheduler, 50);
        let second = scheduler
            .submit("OTHER", "SECOND", "WRKSYSSTS", context(), 50)
            .unwrap();
        assert_eq!(scheduler.claim_next().unwrap().unwrap().number, first);
        assert!(scheduler.claim_next().unwrap().is_none());
        scheduler
            .finish(first, JobResult::LaunchError("No executable".into()))
            .unwrap();
        assert_eq!(scheduler.claim_next().unwrap().unwrap().number, second);
    }

    #[test]
    fn queue_limit_does_not_block_an_independent_queue() {
        let (_root, mut scheduler) = fixture(3);
        scheduler
            .configure_queue(
                "QBATCH",
                JobQueue {
                    subsystem: "QBATCH".into(),
                    held: false,
                    max_active: 1,
                },
            )
            .unwrap();
        scheduler
            .configure_queue(
                "SECOND",
                JobQueue {
                    subsystem: "QBATCH".into(),
                    held: false,
                    max_active: 2,
                },
            )
            .unwrap();
        let first = submit(&mut scheduler, 50);
        submit(&mut scheduler, 50);
        let other = scheduler
            .submit("OTHER", "SECOND", "WRKSYSSTS", context(), 50)
            .unwrap();
        assert_eq!(scheduler.claim_next().unwrap().unwrap().number, first);
        assert_eq!(scheduler.claim_next().unwrap().unwrap().number, other);
        assert!(scheduler.claim_next().unwrap().is_none());
    }

    #[test]
    fn stopped_subsystem_and_reduced_limit_prevent_new_claims() {
        let (_root, mut scheduler) = fixture(2);
        for _ in 0..3 {
            submit(&mut scheduler, 50);
        }
        scheduler
            .configure_subsystem(
                "QBATCH",
                Subsystem {
                    active: false,
                    max_active: 2,
                },
            )
            .unwrap();
        assert!(scheduler.claim_next().unwrap().is_none());
        scheduler
            .configure_subsystem(
                "QBATCH",
                Subsystem {
                    active: true,
                    max_active: 2,
                },
            )
            .unwrap();
        let first = scheduler.claim_next().unwrap().unwrap().number;
        scheduler
            .configure_subsystem(
                "QBATCH",
                Subsystem {
                    active: true,
                    max_active: 1,
                },
            )
            .unwrap();
        assert!(scheduler.claim_next().unwrap().is_none());
        scheduler
            .finish(first, JobResult::LaunchError("failed".into()))
            .unwrap();
        assert!(scheduler.claim_next().unwrap().is_some());
    }

    #[test]
    fn restart_interrupts_uncertain_attempts_but_preserves_pending_and_results() {
        let (root, mut scheduler) = fixture(4);
        let launching = submit(&mut scheduler, 10);
        let running = submit(&mut scheduler, 20);
        let completed = submit(&mut scheduler, 30);
        let pending = submit(&mut scheduler, 40);
        for _ in 0..3 {
            scheduler.claim_next().unwrap().unwrap();
        }
        let mut gone = process();
        gone.pid = 90000000;
        scheduler.mark_started(running, gone).unwrap();
        scheduler.mark_started(completed, process()).unwrap();
        scheduler.finish(completed, JobResult::Exit(0)).unwrap();
        drop(scheduler);
        let mut scheduler = Scheduler::open(&root.path().join("scheduler")).unwrap();
        for number in [launching, running] {
            assert_eq!(
                scheduler.snapshot().unwrap().jobs[&number].state,
                JobState::Interrupted
            );
            assert_eq!(
                scheduler.snapshot().unwrap().jobs[&number].result,
                Some(JobResult::Interrupted)
            );
        }
        assert_eq!(
            scheduler.snapshot().unwrap().jobs[&completed].state,
            JobState::Completed
        );
        assert_eq!(
            scheduler.claim_next().unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        scheduler.acknowledge_interrupted(launching).unwrap();
        assert!(scheduler.claim_next().is_err());
        scheduler.acknowledge_interrupted(running).unwrap();
        assert_eq!(scheduler.claim_next().unwrap().unwrap().number, pending);
        assert!(scheduler.claim_next().unwrap().is_none());
        assert!(scheduler.finish(running, JobResult::Exit(0)).is_err());
        drop(scheduler);
        let scheduler = Scheduler::open(&root.path().join("scheduler")).unwrap();
        assert_eq!(
            scheduler.snapshot().unwrap().jobs[&pending].state,
            JobState::Interrupted
        );
    }

    #[test]
    fn real_process_effect_is_not_repeated_after_uncertain_launch() {
        let (root, mut scheduler) = fixture(1);
        let number = submit(&mut scheduler, 50);
        scheduler.claim_next().unwrap().unwrap();
        let marker = root.path().join("effects");
        let mut child = Command::new("/bin/sh")
            .args(["-c", "printf 'effect\\n' >> \"$1\"", "scheduler-test"])
            .arg(&marker)
            .spawn()
            .unwrap();
        assert!(child.wait().unwrap().success());
        // Crash window: effect happened before the executor recorded completion.
        drop(scheduler);
        let mut scheduler = Scheduler::open(&root.path().join("scheduler")).unwrap();
        assert_eq!(
            scheduler.snapshot().unwrap().jobs[&number].state,
            JobState::Interrupted
        );
        assert_eq!(
            scheduler.claim_next().unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        scheduler.acknowledge_interrupted(number).unwrap();
        assert!(scheduler.claim_next().unwrap().is_none());
        assert_eq!(fs::read_to_string(marker).unwrap(), "effect\n");
    }

    #[test]
    fn real_process_identity_and_exit_result_are_persisted() {
        let (root, mut scheduler) = fixture(1);
        let number = submit(&mut scheduler, 50);
        scheduler.claim_next().unwrap().unwrap();
        let mut child = Command::new("/bin/cat")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let identity = ProcessIdentity::read(child.id()).unwrap();
        assert!(identity.is_current().unwrap());
        scheduler.mark_started(number, identity.clone()).unwrap();
        drop(child.stdin.take());
        let exit = child.wait().unwrap();
        assert!(!identity.is_current().unwrap());
        scheduler
            .finish(number, JobResult::Exit(exit.code().unwrap()))
            .unwrap();
        drop(scheduler);
        let scheduler = Scheduler::open(&root.path().join("scheduler")).unwrap();
        let job = &scheduler.snapshot().unwrap().jobs[&number];
        assert_eq!(job.state, JobState::Completed);
        assert_eq!(job.process, Some(identity));
    }

    #[test]
    fn invalid_transitions_cannot_fake_hold_cancel_or_completion() {
        let (_root, mut scheduler) = fixture(1);
        let number = submit(&mut scheduler, 50);
        assert!(scheduler.finish(number, JobResult::Exit(0)).is_err());
        assert!(scheduler.mark_started(number, process()).is_err());
        scheduler.claim_next().unwrap();
        assert!(scheduler.hold_pending(number, true).is_err());
        assert!(scheduler.cancel_pending(number).is_err());
        scheduler.mark_started(number, process()).unwrap();
        assert!(scheduler.mark_started(number, process()).is_err());
        assert!(scheduler.finish(number, JobResult::Signal(0)).is_err());
        assert_eq!(
            scheduler.snapshot().unwrap().jobs[&number].state,
            JobState::Running
        );
        scheduler.finish(number, JobResult::Exit(23)).unwrap();
        assert_eq!(
            scheduler.snapshot().unwrap().jobs[&number].state,
            JobState::Failed
        );
        assert!(scheduler.finish(number, JobResult::Exit(0)).is_err());
    }

    #[test]
    fn pending_cancel_is_terminal_and_numbers_are_not_reused() {
        let (root, mut scheduler) = fixture(1);
        let number = submit(&mut scheduler, 50);
        scheduler.hold_pending(number, true).unwrap();
        scheduler.cancel_pending(number).unwrap();
        assert!(scheduler.claim_next().unwrap().is_none());
        drop(scheduler);
        let mut scheduler = Scheduler::open(&root.path().join("scheduler")).unwrap();
        assert!(submit(&mut scheduler, 50) > number);
        assert_eq!(
            scheduler.snapshot().unwrap().jobs[&number].result,
            Some(JobResult::Cancelled)
        );
    }

    #[test]
    fn rejected_inputs_do_not_consume_numbers_or_change_configuration() {
        let (_root, mut scheduler) = fixture(1);
        let before = scheduler.snapshot().unwrap().clone();
        for (queue, command, priority) in [
            ("MISSING", "WRKSYSSTS", 50),
            ("QBATCH", "", 50),
            ("QBATCH", "WRKSYSSTS", 0),
            ("QBATCH", "A\0B", 50),
        ] {
            assert!(
                scheduler
                    .submit("TEST", queue, command, context(), priority)
                    .is_err()
            );
        }
        let mut bad = context();
        bad.library_list.push("QGPL".into());
        assert!(
            scheduler
                .submit("TEST", "QBATCH", "WRKSYSSTS", bad, 50)
                .is_err()
        );
        assert!(
            scheduler
                .configure_subsystem(
                    "QBATCH",
                    Subsystem {
                        active: true,
                        max_active: 0
                    }
                )
                .is_err()
        );
        assert!(
            scheduler
                .configure_queue(
                    "QBATCH",
                    JobQueue {
                        subsystem: "MISSING".into(),
                        held: false,
                        max_active: 1
                    }
                )
                .is_err()
        );
        assert_eq!(scheduler.snapshot().unwrap(), &before);
    }

    #[test]
    fn active_queue_cannot_move_between_subsystems() {
        let (_root, mut scheduler) = fixture(1);
        scheduler
            .configure_subsystem(
                "OTHER",
                Subsystem {
                    active: true,
                    max_active: 1,
                },
            )
            .unwrap();
        let number = submit(&mut scheduler, 50);
        scheduler.claim_next().unwrap();
        let settings = JobQueue {
            subsystem: "OTHER".into(),
            held: false,
            max_active: 1,
        };
        assert!(
            scheduler
                .configure_queue("QBATCH", settings.clone())
                .is_err()
        );
        scheduler
            .finish(number, JobResult::LaunchError("failed".into()))
            .unwrap();
        scheduler.configure_queue("QBATCH", settings).unwrap();
    }

    #[test]
    fn ownership_lock_excludes_second_scheduler_and_releases_on_drop() {
        let (root, scheduler) = fixture(1);
        let directory = root.path().join("scheduler");
        assert_eq!(
            Scheduler::open(&directory).err().unwrap().kind(),
            io::ErrorKind::WouldBlock
        );
        drop(scheduler);
        assert!(Scheduler::open(&directory).is_ok());
        assert_eq!(
            fs::metadata(directory.join("state.json")).unwrap().mode() & 0o777,
            0o600
        );
    }

    #[test]
    fn write_failure_poisoning_requires_reopen_without_claiming_work() {
        let (root, mut scheduler) = fixture(1);
        submit(&mut scheduler, 50);
        let state = root.path().join("scheduler/state.json");
        let saved = root.path().join("saved.json");
        fs::rename(&state, &saved).unwrap();
        fs::create_dir(&state).unwrap();
        assert!(scheduler.claim_next().is_err());
        assert!(scheduler.snapshot().is_err());
        assert!(scheduler.claim_next().is_err());
        assert!(
            scheduler
                .configure_subsystem(
                    "QBATCH",
                    Subsystem {
                        active: false,
                        max_active: 1
                    }
                )
                .is_err()
        );
        drop(scheduler);
        fs::remove_dir(&state).unwrap();
        fs::rename(saved, &state).unwrap();
        let mut scheduler = Scheduler::open(&root.path().join("scheduler")).unwrap();
        assert!(scheduler.claim_next().unwrap().is_some());
    }

    #[test]
    fn corruption_unknown_version_and_inconsistent_results_fail_closed() {
        let (root, scheduler) = fixture(1);
        let mut state = scheduler.snapshot().unwrap().clone();
        drop(scheduler);
        let path = root.path().join("scheduler/state.json");
        let valid = fs::read(&path).unwrap();
        for bytes in [b"{broken".to_vec(), b"{\"version\":999}".to_vec()] {
            fs::write(&path, &bytes).unwrap();
            assert!(Scheduler::open(&root.path().join("scheduler")).is_err());
            assert_eq!(fs::read(&path).unwrap(), bytes);
        }
        state.version = VERSION + 1;
        fs::write(&path, serde_json::to_vec(&state).unwrap()).unwrap();
        assert!(Scheduler::open(&root.path().join("scheduler")).is_err());
        fs::write(&path, valid).unwrap();
        let mut scheduler = Scheduler::open(&root.path().join("scheduler")).unwrap();
        let number = submit(&mut scheduler, 50);
        let mut state = scheduler.snapshot().unwrap().clone();
        drop(scheduler);
        state.jobs.get_mut(&number).unwrap().state = JobState::Completed;
        fs::write(&path, serde_json::to_vec(&state).unwrap()).unwrap();
        assert!(Scheduler::open(&root.path().join("scheduler")).is_err());
    }

    #[test]
    fn symlinks_hardlinks_and_public_state_are_rejected() {
        let (root, scheduler) = fixture(1);
        drop(scheduler);
        let directory = root.path().join("scheduler");
        let path = directory.join("state.json");
        let saved = root.path().join("saved.json");
        fs::rename(&path, &saved).unwrap();
        std::os::unix::fs::symlink(&saved, &path).unwrap();
        assert!(Scheduler::open(&directory).is_err());
        fs::remove_file(&path).unwrap();
        fs::hard_link(&saved, &path).unwrap();
        assert!(Scheduler::open(&directory).is_err());
        fs::remove_file(&path).unwrap();
        fs::rename(saved, &path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(Scheduler::open(&directory).is_err());
        let linked = root.path().join("linked");
        std::os::unix::fs::symlink(&directory, &linked).unwrap();
        assert!(Scheduler::open(&linked).is_err());
    }

    #[test]
    fn process_identity_parser_handles_parentheses_and_rejects_reused_pid() {
        let suffix = (0..20)
            .map(|index| if index == 19 { "456" } else { "0" })
            .collect::<Vec<_>>()
            .join(" ");
        let identity = ProcessIdentity::from_stat(
            123,
            "boot-id".into(),
            &format!("123 (a tricky ) name) {suffix}"),
        )
        .unwrap();
        assert_eq!(identity.start_ticks, 456);
        assert!(
            ProcessIdentity::from_stat(124, "boot-id".into(), &format!("123 (name) {suffix}"))
                .is_err()
        );
        let mut current = process();
        assert!(current.is_current().unwrap());
        current.start_ticks += 1;
        assert!(!current.is_current().unwrap());
        current = process();
        current.boot_id.push('x');
        assert!(!current.is_current().unwrap());
    }
    #[test]
    fn interrupted_live_identity_blocks_operator_acknowledgment_and_dispatch() {
        let (root, mut scheduler) = fixture(1);
        let number = submit(&mut scheduler, 50);
        scheduler.claim_next().unwrap();
        scheduler.mark_started(number, process()).unwrap();
        drop(scheduler);
        let mut scheduler = Scheduler::open(&root.path().join("scheduler")).unwrap();
        assert_eq!(
            scheduler
                .acknowledge_interrupted(number)
                .unwrap_err()
                .kind(),
            io::ErrorKind::WouldBlock
        );
        assert_eq!(
            scheduler.claim_next().unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        assert_eq!(
            scheduler.snapshot().unwrap().jobs[&number].result,
            Some(JobResult::Interrupted)
        );
    }
    #[test]
    fn version_one_migration_preserves_pending_jobs_and_writes_current_version() {
        let (root, mut scheduler) = fixture(1);
        let number = submit(&mut scheduler, 50);
        let mut legacy = scheduler.snapshot().unwrap().clone();
        legacy.version = 1;
        drop(scheduler);
        let path = root.path().join("scheduler/state.json");
        fs::write(&path, serde_json::to_vec(&legacy).unwrap()).unwrap();
        let scheduler = Scheduler::open(&root.path().join("scheduler")).unwrap();
        assert_eq!(scheduler.snapshot().unwrap().version, VERSION);
        assert_eq!(
            scheduler.snapshot().unwrap().jobs[&number].state,
            JobState::Queued
        );
        assert_eq!(
            serde_json::from_slice::<Snapshot>(&fs::read(path).unwrap())
                .unwrap()
                .version,
            VERSION
        );
    }
}
