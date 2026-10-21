//! Trusted durable cursor core. No client/CLI admission or automatic service tick
//! is enabled here: adapters must authorize current originals before entry.
use super::*;
use calendar::{Admission, Cadence, CapturedZone, Fold, MissedPolicy};
use sha2::{Digest, Sha256};
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Member {
    pub cursor: u64,
    pub ordinal: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    Active,
    Held,
    Cancelled,
    Blocked,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Block {
    Calendar,
    CivilHorizon,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Template {
    pub admission: Admission,
    pub start_local: String,
    pub zone: CapturedZone,
    pub cadence: Cadence,
    pub fold: Fold,
    pub grace: u32,
    pub missed: MissedPolicy,
    /// Outstanding nonterminal/uncertain occurrences, not a UTC duration or rate.
    pub window: u16,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cursor {
    pub id: u64,
    pub template: Template,
    pub binding: Option<QueueBinding>,
    pub next_ordinal: u64,
    pub next_local: Option<String>,
    pub status: Status,
    pub block: Option<Block>,
}
#[derive(Clone, Debug)]
pub struct Review {
    pub token: String,
    pub cursor: Cursor,
    pub members: Vec<ScheduledJob>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Materialized {
    pub inserted: u16,
    pub status: Status,
    pub block: Option<Block>,
}
#[derive(Clone, Copy, Debug)]
pub enum Action {
    Hold,
    Release,
    Cancel,
}
fn outstanding(job: &ScheduledJob) -> bool {
    matches!(job.state, JobState::Queued | JobState::Held) || uncertain(job)
}
fn uncertain(job: &ScheduledJob) -> bool {
    job.state.consumes_slot()
        || (job.state == JobState::Interrupted
            && job.result != Some(JobResult::InterruptedAcknowledged))
}
fn members(state: &Snapshot, id: u64) -> Vec<ScheduledJob> {
    let mut jobs: Vec<_> = state
        .jobs
        .values()
        .filter(|j| j.cursor.as_ref().is_some_and(|b| b.cursor == id))
        .cloned()
        .collect();
    jobs.sort_by_key(|j| j.cursor.as_ref().unwrap().ordinal);
    jobs
}
impl Review {
    pub fn controllable(&self) -> bool {
        self.cursor.status != Status::Cancelled && !self.members.iter().any(uncertain)
    }
}
pub(super) fn validate(state: &Snapshot) -> io::Result<()> {
    for job in state.jobs.values().filter(|j| j.cursor.is_some()) {
        let b = job.cursor.as_ref().unwrap();
        if job.series.is_some() || b.ordinal == 0 || !state.cursors.contains_key(&b.cursor) {
            return Err(invalid("Invalid cursor occurrence membership"));
        }
    }
    for (id, cursor) in &state.cursors {
        let t = &cursor.template;
        t.zone.validate()?;
        execution::validate(t.admission.host_execution_seconds)?;
        if *id == 0 || cursor.id != *id || !(1..=32).contains(&t.window) {
            return Err(invalid("Invalid cursor identity/window"));
        }
        let cohort = members(state, *id);
        if cohort.is_empty()
            || cohort[0].number != *id
            || cursor.next_ordinal != cohort.len() as u64 + 1
        {
            return Err(invalid("Incomplete cursor ledger"));
        }
        let mut local = Some(t.start_local.clone());
        for (index, job) in cohort.iter().enumerate() {
            let ordinal = index as u64 + 1;
            let b = job.cursor.as_ref().unwrap();
            let a = &t.admission;
            if b.ordinal != ordinal
                || job.name != a.name
                || job.queue != a.queue
                || job.context != a.context
                || job.command != a.command
                || job.priority != a.priority
                || job.policy != a.policy
                || job.host_execution_seconds != a.host_execution_seconds
                || job.binding != cursor.binding
            {
                return Err(invalid("Cursor admission/ordinal changed"));
            }
            let expected = t.zone.resolve(
                local
                    .as_deref()
                    .ok_or_else(|| invalid("Cursor exceeds civil horizon"))?,
                t.fold,
                t.grace,
                t.missed,
            )?;
            if job.occurrence.as_ref() != Some(&expected) {
                return Err(invalid("Cursor temporal provenance changed"));
            }
            local = t.cadence.next_local(&expected.local).ok();
        }
        if cursor.next_local != local {
            return Err(invalid("Cursor position changed without ledger"));
        }
        let valid_block = match (cursor.status, cursor.block) {
            (Status::Blocked, Some(Block::CivilHorizon)) => local.is_none(),
            (Status::Blocked, Some(Block::Calendar)) => local
                .as_ref()
                .is_some_and(|v| t.zone.resolve(v, t.fold, t.grace, t.missed).is_err()),
            (Status::Active | Status::Held, None) => local.is_some(),
            (Status::Cancelled, None) => true,
            _ => false,
        };
        if !valid_block {
            return Err(invalid("Inconsistent cursor block/status"));
        }
        // Existing work may exceed a lowered window only if such editing existed;
        // no window edits exist, so the immutable bound is exact.
        if cohort.iter().filter(|j| outstanding(j)).count() > usize::from(t.window) {
            return Err(invalid("Cursor outstanding window exceeded"));
        }
    }
    Ok(())
}
fn report(c: &Cursor, inserted: u16) -> Materialized {
    Materialized {
        inserted,
        status: c.status,
        block: c.block,
    }
}
fn fill(
    state: &mut Snapshot,
    id: u64,
    batch: u16,
    strict_initial: bool,
) -> io::Result<Materialized> {
    let mut c = state
        .cursors
        .get(&id)
        .cloned()
        .ok_or_else(|| invalid("Unknown cursor"))?;
    if c.status != Status::Active {
        return Ok(report(&c, 0));
    }
    let occupied = members(state, id).iter().filter(|j| outstanding(j)).count();
    let available = usize::from(c.template.window)
        .saturating_sub(occupied)
        .min(usize::from(batch));
    let mut inserted = 0;
    for _ in 0..available {
        let t = &c.template;
        let local = c
            .next_local
            .as_ref()
            .ok_or_else(|| invalid("Cursor horizon exhausted"))?;
        let occurrence = match t.zone.resolve(local, t.fold, t.grace, t.missed) {
            Ok(o) => o,
            Err(error) if strict_initial => return Err(error),
            Err(_) => {
                c.status = Status::Blocked;
                c.block = Some(Block::Calendar);
                break;
            }
        };
        resources::admission(
            state,
            &t.admission.queue,
            &t.admission.context,
            t.admission.policy.as_ref(),
        )?;
        if state.catalog_queues.get(&t.admission.queue).cloned() != c.binding {
            return Err(invalid("Cursor catalog identity changed"));
        }
        let number = state.next_number;
        state.next_number = number
            .checked_add(1)
            .ok_or_else(|| invalid("Job sequence exhausted"))?;
        let ordinal = c.next_ordinal;
        c.next_ordinal = ordinal
            .checked_add(1)
            .ok_or_else(|| invalid("Cursor sequence exhausted"))?;
        state.jobs.insert(
            number,
            ScheduledJob {
                number,
                name: t.admission.name.clone(),
                queue: t.admission.queue.clone(),
                context: t.admission.context.clone(),
                command: t.admission.command.clone(),
                priority: t.admission.priority,
                dispatch_age: super::aging::initial(t.admission.policy.as_ref()),
                policy: t.admission.policy.clone(),
                host_execution_seconds: t.admission.host_execution_seconds,
                binding: c.binding.clone(),
                occurrence: Some(occurrence.clone()),
                series: None,
                cursor: Some(Member {
                    cursor: id,
                    ordinal,
                }),
                state: JobState::Queued,
                process: None,
                result: None,
            },
        );
        inserted += 1;
        c.next_local = t.cadence.next_local(&occurrence.local).ok();
        if c.next_local.is_none() {
            if strict_initial {
                return Err(invalid("Cursor start/window exhausts civil horizon"));
            }
            c.status = Status::Blocked;
            c.block = Some(Block::CivilHorizon);
            break;
        }
    }
    let result = report(&c, inserted);
    state.cursors.insert(id, c);
    Ok(result)
}
impl Scheduler {
    /// Trusted admission only. Initial window is all-or-nothing. Service adapter
    /// and automatic materialization remain pending current-authority integration.
    pub fn submit_cursor(&mut self, template: Template) -> io::Result<u64> {
        if !(1..=32).contains(&template.window) {
            return Err(invalid("Cursor window requires1..32"));
        }
        template.zone.validate()?;
        self.change(|state| {
            let id = state.next_number;
            let binding = state.catalog_queues.get(&template.admission.queue).cloned();
            let window = template.window;
            let next_local = Some(template.start_local.clone());
            state.cursors.insert(
                id,
                Cursor {
                    id,
                    template,
                    binding,
                    next_ordinal: 1,
                    next_local,
                    status: Status::Active,
                    block: None,
                },
            );
            fill(state, id, window, true)?;
            Ok(id)
        })
    }
    /// No clock input: stable civil position advances only together with new jobs.
    /// At most batch/window(1..32); total history is retained under state capacity.
    pub fn cursor_has_capacity(&self, id: u64) -> io::Result<bool> {
        self.healthy()?;
        let c = self
            .state
            .cursors
            .get(&id)
            .ok_or_else(|| invalid("Unknown cursor"))?;
        Ok(c.status == Status::Active
            && members(&self.state, id)
                .iter()
                .filter(|j| outstanding(j))
                .count()
                < usize::from(c.template.window))
    }
    pub fn materialize_cursor(&mut self, id: u64, batch: u16) -> io::Result<Materialized> {
        self.healthy()?;
        if !(1..=32).contains(&batch) {
            return Err(invalid("Materialization batch requires1..32"));
        }
        let c = self
            .state
            .cursors
            .get(&id)
            .ok_or_else(|| invalid("Unknown cursor"))?;
        if c.status != Status::Active
            || members(&self.state, id)
                .iter()
                .filter(|j| outstanding(j))
                .count()
                >= usize::from(c.template.window)
        {
            return Ok(report(c, 0));
        }
        self.change(|state| fill(state, id, batch, false))
    }
    pub fn review_cursor(&self, id: u64) -> io::Result<Review> {
        let identity = self.series_store_identity()?;
        let cursor = self
            .state
            .cursors
            .get(&id)
            .cloned()
            .ok_or_else(|| invalid("Unknown cursor"))?;
        let members = members(&self.state, id);
        let mut hash = Sha256::new();
        hash.update(b"linux400-cursor-review-v1\0");
        for value in identity {
            hash.update(value.to_be_bytes());
        }
        hash.update(serde_json::to_vec(&(&cursor, &members)).map_err(invalid)?);
        Ok(Review {
            token: hash.finalize().iter().map(|b| format!("{b:02x}")).collect(),
            cursor,
            members,
        })
    }
    /// Confirmed/authenticated operator wrapper required outside this trusted core.
    /// Never signals, purges or retries; active/uncertain membership blocks control.
    pub fn control_cursor(&mut self, id: u64, review: &str, action: Action) -> io::Result<usize> {
        let r = self.review_cursor(id)?;
        if r.token != review || !r.controllable() {
            return Err(invalid("Cursor review stale or active/uncertain/cancelled"));
        }
        if r.cursor.status == Status::Blocked && !matches!(action, Action::Cancel) {
            return Err(invalid(
                "Blocked cursor needs explicit calendar correction; only cancel supported",
            ));
        }
        self.change(|state| {
            let c = state.cursors.get_mut(&id).unwrap();
            c.status = match action {
                Action::Hold => Status::Held,
                Action::Release => Status::Active,
                Action::Cancel => Status::Cancelled,
            };
            c.block = None;
            let mut changed = 0;
            for job in state.jobs.values_mut().filter(|j| {
                j.cursor.as_ref().is_some_and(|b| b.cursor == id)
                    && matches!(j.state, JobState::Queued | JobState::Held)
            }) {
                let target = match action {
                    Action::Hold => JobState::Held,
                    Action::Release => JobState::Queued,
                    Action::Cancel => JobState::Cancelled,
                };
                if job.state != target {
                    job.state = target;
                    changed += 1;
                    if matches!(action, Action::Cancel) {
                        job.result = Some(JobResult::Cancelled);
                    }
                }
            }
            Ok(changed)
        })
    }
}
#[cfg(test)]
mod tests;
