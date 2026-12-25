//! Pure pre-executor state decisions shared with the existing scheduler.
//! No store, Session, process lookup, launch, authority grant or recovery. A
//! proposal is data only: never a durable reservation or permission to execute.
use crate::scheduler::*;

/// Validated next document in the same schema16/17, with the operation result.
/// No persistence or commit API is exposed. Owner must coordinate all sidecars
/// and authorize the real operation before using it in an operational backend.
pub struct Change<T> {
    source_snapshot_sha256: String,
    state: Snapshot,
    bytes: Vec<u8>,
    result: T,
}
impl<T> Change<T> {
    /// Logical preimage comparison only; never authority or a durable CAS.
    pub fn is_based_on(&self, state: &Snapshot) -> io::Result<bool> {
        state.validate()?;
        let bytes = serde_json::to_vec(state).map_err(invalid)?;
        if bytes.len() as u64 > MAX_STATE_BYTES {
            return Err(invalid("Scheduler state capacity exceeded"));
        }
        Ok(crate::spool::digest(&bytes) == self.source_snapshot_sha256)
    }
    pub fn snapshot(&self) -> &Snapshot {
        &self.state
    }
    pub fn encoded(&self) -> &[u8] {
        &self.bytes
    }
    pub fn result(&self) -> &T {
        &self.result
    }
    pub fn into_parts(self) -> (Snapshot, Vec<u8>, T) {
        (self.state, self.bytes, self.result)
    }
}
pub(in crate::scheduler) fn prepare_change<T>(
    state: &Snapshot,
    edit: impl FnOnce(&mut Snapshot) -> io::Result<T>,
) -> io::Result<Change<T>> {
    state.validate()?;
    let source = serde_json::to_vec(state).map_err(invalid)?;
    if source.len() as u64 > MAX_STATE_BYTES {
        return Err(invalid("Scheduler state capacity exceeded"));
    }
    let source_snapshot_sha256 = crate::spool::digest(&source);
    let mut next = state.clone();
    let result = edit(&mut next)?;
    next.validate()?;
    let bytes = serde_json::to_vec(&next).map_err(invalid)?;
    if bytes.len() as u64 > MAX_STATE_BYTES {
        return Err(invalid("Scheduler state capacity exceeded"));
    }
    Ok(Change {
        source_snapshot_sha256,
        state: next,
        bytes,
        result,
    })
}
/// Caller supplies its already authorized admission, not an identity proof.
pub fn submit(
    state: &Snapshot,
    admission: calendar::Admission,
    occurrence: Option<calendar::Occurrence>,
) -> io::Result<Change<u64>> {
    prepare_change(state, |s| apply_submit(s, admission, occurrence))
}
pub fn hold(state: &Snapshot, number: u64, held: bool) -> io::Result<Change<()>> {
    prepare_change(state, |s| apply_hold(s, number, held))
}
pub fn priority(
    state: &Snapshot,
    number: u64,
    priority: u8,
) -> io::Result<Change<dispatch_priority::Change>> {
    prepare_change(state, |s| apply_priority(s, number, priority))
}
pub fn cancel(state: &Snapshot, number: u64) -> io::Result<Change<()>> {
    prepare_change(state, |s| apply_cancel(s, number))
}

pub(in crate::scheduler) fn apply_submit(
    state: &mut Snapshot,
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
}
pub(in crate::scheduler) fn apply_hold(
    state: &mut Snapshot,
    number: u64,
    held: bool,
) -> io::Result<()> {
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
}
pub(in crate::scheduler) fn apply_priority(
    state: &mut Snapshot,
    number: u64,
    priority: u8,
) -> io::Result<dispatch_priority::Change> {
    let job = state
        .jobs
        .get_mut(&number)
        .ok_or_else(|| invalid("Unknown job"))?;
    dispatch_priority::apply(job, priority)
}
pub(in crate::scheduler) fn apply_cancel(state: &mut Snapshot, number: u64) -> io::Result<()> {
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
}
pub(in crate::scheduler) fn has_missed(state: &Snapshot, now: i64) -> bool {
    state.jobs.values().any(|job| {
        matches!(job.state, JobState::Queued | JobState::Held)
            && job.occurrence.as_ref().is_some_and(|o| o.missed_at(now))
    })
}
pub(in crate::scheduler) fn has_uncertain(state: &Snapshot) -> bool {
    state
        .jobs
        .values()
        .any(|job| job.result == Some(JobResult::Interrupted))
}
pub(in crate::scheduler) fn eligible(state: &Snapshot, now: i64) -> impl Iterator<Item = u64> + '_ {
    state
        .jobs
        .values()
        .filter(move |job| {
            if job.state != JobState::Queued
                || job.occurrence.as_ref().is_some_and(|o| now < o.due_utc)
            {
                return false;
            }
            let queue = &state.queues[&job.queue];
            let subsystem = &state.subsystems[&queue.subsystem];
            resources::eligible(state, job)
                && !queue.held
                && subsystem.active
                && state
                    .jobs
                    .values()
                    .filter(|other| other.state.consumes_slot() && other.queue == job.queue)
                    .count()
                    < queue.max_active as usize
                && state
                    .jobs
                    .values()
                    .filter(|other| {
                        other.state.consumes_slot()
                            && state.queues[&other.queue].subsystem == queue.subsystem
                    })
                    .count()
                    < subsystem.max_active as usize
        })
        .map(|job| job.number)
}

fn clock(now: i64) -> io::Result<()> {
    if now < 0 {
        Err(invalid("Invalid UTC clock"))
    } else {
        Ok(())
    }
}
/// Preserve the installed two-phase contract: expire pending occurrences first,
/// then request a separate claim. Uncertain attempts are never acknowledged.
pub fn expirations(state: &Snapshot, now: i64) -> io::Result<Option<Change<()>>> {
    state.validate()?;
    clock(now)?;
    if !has_missed(state, now) {
        return Ok(None);
    }
    prepare_change(state, |s| expire(s, now)).map(Some)
}
pub(in crate::scheduler) fn expire(state: &mut Snapshot, now: i64) -> io::Result<()> {
    clock(now)?;
    for job in state.jobs.values_mut() {
        if matches!(job.state, JobState::Queued | JobState::Held)
            && job.occurrence.as_ref().is_some_and(|o| o.missed_at(now))
        {
            job.state = JobState::Cancelled;
            job.result = Some(JobResult::Missed);
        }
    }
    Ok(())
}
pub(in crate::scheduler) fn selection(
    state: &Snapshot,
    now: i64,
) -> io::Result<Option<(u64, Vec<u64>)>> {
    clock(now)?;
    if has_missed(state, now) {
        return Err(invalid(
            "Missed occurrences require their explicit preceding expiration phase",
        ));
    }
    if has_uncertain(state) {
        return Err(io::Error::new(
            io::ErrorKind::WouldBlock,
            "Uncertain attempts require operator reconciliation before dispatch",
        ));
    }
    let eligible = eligible(state, now).collect::<Vec<_>>();
    let number = eligible.iter().copied().min_by_key(|id| {
        let job = &state.jobs[id];
        (aging::effective(job), job.number)
    });
    Ok(number.map(|number| (number, eligible)))
}
pub(in crate::scheduler) fn claim_selected(
    state: &mut Snapshot,
    number: u64,
    eligible: Vec<u64>,
) -> ScheduledJob {
    for id in eligible.into_iter().filter(|id| *id != number) {
        aging::lost_opportunity(state.jobs.get_mut(&id).expect("validated job"));
    }
    let job = state.jobs.get_mut(&number).expect("validated job");
    job.state = JobState::Starting;
    job.clone()
}
/// Returns only a logical next snapshot, not a durable claim or launch right.
/// Existing active/uncertain records remain data; no PID or session is adopted.
pub fn claim(state: &Snapshot, now: i64) -> io::Result<Option<Change<ScheduledJob>>> {
    state.validate()?;
    let Some((number, eligible)) = selection(state, now)? else {
        return Ok(None);
    };
    prepare_change(state, |s| Ok(claim_selected(s, number, eligible))).map(Some)
}

/// Record only a caller-supplied executor receipt in the proposed snapshot.
/// This does not inspect/adopt a process or establish that it actually ran.
pub fn started(state: &Snapshot, number: u64, process: ProcessIdentity) -> io::Result<Change<()>> {
    prepare_change(state, |s| apply_started(s, number, process))
}
/// A recorded acknowledgment, not a request to signal/suspend an OS process.
pub fn held(state: &Snapshot, number: u64, held: bool) -> io::Result<Change<()>> {
    prepare_change(state, |s| apply_held(s, number, held))
}
pub fn ending(state: &Snapshot, number: u64) -> io::Result<Change<()>> {
    prepare_change(state, |s| apply_ending(s, number))
}
/// Supplied result is data, never inferred from a missing PID or a timeout.
pub fn finished(state: &Snapshot, number: u64, result: JobResult) -> io::Result<Change<()>> {
    prepare_change(state, |s| apply_finished(s, number, result))
}
pub(in crate::scheduler) fn apply_started(
    state: &mut Snapshot,
    number: u64,
    process: ProcessIdentity,
) -> io::Result<()> {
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
}
pub(in crate::scheduler) fn apply_held(
    state: &mut Snapshot,
    number: u64,
    held: bool,
) -> io::Result<()> {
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
}
pub(in crate::scheduler) fn apply_ending(state: &mut Snapshot, number: u64) -> io::Result<()> {
    let job = state
        .jobs
        .get_mut(&number)
        .ok_or_else(|| invalid("Unknown job"))?;
    if !matches!(job.state, JobState::Running | JobState::RunningHeld) {
        return Err(invalid("Job is not running"));
    }
    job.state = JobState::Ending;
    Ok(())
}
pub(in crate::scheduler) fn apply_finished(
    state: &mut Snapshot,
    number: u64,
    result: JobResult,
) -> io::Result<()> {
    if state.endings.contains_key(&number) {
        return Err(invalid(
            "Recorded controlled ending requires a live complete-cleanup receipt; terminal gate remains closed",
        ));
    }
    let job = state
        .jobs
        .get_mut(&number)
        .ok_or_else(|| invalid("Unknown job"))?;
    job.state = match (&result, job.state) {
        (JobResult::LaunchError(_), JobState::Starting) => JobState::Failed,
        (JobResult::Exit(_) | JobResult::Signal(_), JobState::Ending) => JobState::Ended,
        (JobResult::Exit(0), JobState::Running | JobState::RunningHeld) => JobState::Completed,
        (JobResult::Exit(_) | JobResult::Signal(_), JobState::Running | JobState::RunningHeld) => {
            JobState::Failed
        }
        _ => return Err(invalid("Invalid completion transition")),
    };
    job.result = Some(result);
    Ok(())
}
#[cfg(test)]
mod tests;
