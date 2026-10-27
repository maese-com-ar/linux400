//! Same trusted-core pool decisions used by PoolManager and byte-only proposals.
//! No backend, process, host join, authority, grant or recovery exists here.
use super::*;
use crate::scheduler::{JobResult, JobState, ProcessIdentity, Snapshot};
use std::path::Path;
fn cross(state: &State, snapshot: &Snapshot) -> io::Result<()> {
    for route in state.routes.values() {
        if snapshot.catalog_queues.get(&route.binding.queue) != Some(&route.binding) {
            return Err(invalid("Pool route and registry identity differ"));
        }
    }
    for member in state.members.values() {
        let job = snapshot
            .jobs
            .get(&member.job_number)
            .ok_or_else(|| invalid("Pool member has no scheduled job"))?;
        if job.context != member.context || job.binding.as_ref() != Some(&member.binding) {
            return Err(invalid("Pool membership and admitted job differ"));
        }
    }
    Ok(())
}
pub(in crate::scheduler) fn validate(
    state: &State,
    snapshot: &Snapshot,
    domain: &Path,
) -> io::Result<()> {
    snapshot.validate()?;
    state.validate()?;
    if state.domain.as_deref() != Some(domain) {
        return Err(invalid("Pool sidecar scheduler domain mismatch"));
    }
    cross(state, snapshot)
}
pub(in crate::scheduler) fn prepare_change<R>(
    before: &State,
    operation: impl FnOnce(&mut State) -> io::Result<R>,
) -> io::Result<(State, R)> {
    before.validate()?;
    let mut next = before.clone();
    next.revision = next
        .revision
        .checked_add(1)
        .ok_or_else(|| invalid("Pool revision exhausted"))?;
    let result = operation(&mut next)?;
    next.validate()?;
    Ok((next, result))
}
pub(in crate::scheduler) fn review_binding(
    snapshot: &Snapshot,
    expected: &QueueBinding,
) -> io::Result<()> {
    expected.validate()?;
    let queue = snapshot
        .queues
        .get(&expected.queue)
        .ok_or_else(|| invalid("Queue missing"))?;
    if snapshot.catalog_queues.get(&expected.queue) != Some(expected)
        || queue.subsystem != expected.subsystem
        || snapshot.catalog_subsystems.get(&expected.subsystem) != Some(&expected.subsystem_id)
    {
        return Err(invalid("Reviewed queue/subsystem binding changed"));
    }
    Ok(())
}
pub(in crate::scheduler) fn attach(
    state: &mut State,
    number: u64,
    job: &crate::scheduler::ScheduledJob,
) -> io::Result<Membership> {
    if job.state != JobState::Starting || job.process.is_some() || job.result.is_some() {
        return Err(invalid(
            "Pool attachment requires a fresh Starting claim without process/result",
        ));
    }
    let binding = job
        .binding
        .as_ref()
        .ok_or_else(|| invalid("Job lacks pinned queue identity"))?;

    if state.members.contains_key(&number) {
        return Err(invalid(
            "Job already has a pool membership; no reattachment",
        ));
    }
    let route = state
        .routes
        .get(&job.queue)
        .ok_or_else(|| invalid("No explicit pool route for job queue"))?;
    if &route.binding != binding {
        return Err(invalid("Job and pool route bindings differ"));
    }
    state.leaf(&route.pool)?;
    let membership = Membership {
        job_number: number,
        context: job.context.clone(),
        binding: binding.clone(),
        pool: route.pool.clone(),
    };
    state.members.insert(number, membership.clone());
    Ok(membership)
}
pub(in crate::scheduler) fn release_launch_failure(
    state: &mut State,
    number: u64,
    job: &crate::scheduler::ScheduledJob,
) -> io::Result<()> {
    if job.state != JobState::Failed
        || job.process.is_some()
        || !matches!(job.result, Some(JobResult::LaunchError(_)))
    {
        return Err(invalid(
            "Pool release requires a verified no-process launch failure",
        ));
    }

    let member = state
        .members
        .get(&number)
        .ok_or_else(|| invalid("Pool membership missing"))?;
    if job.binding.as_ref() != Some(&member.binding) || job.context != member.context {
        return Err(invalid("Captured pool job identity differs"));
    }
    state.members.remove(&number);
    Ok(())
}
pub(in crate::scheduler) fn release_terminal(
    state: &mut State,
    number: u64,
    job: &crate::scheduler::ScheduledJob,
    process: Option<&ProcessIdentity>,
    result: &JobResult,
) -> io::Result<()> {
    if !matches!(
        job.state,
        JobState::Ended | JobState::Completed | JobState::Failed
    ) || job.process.as_ref() != process
        || job.result.as_ref() != Some(result)
        || (process.is_none() && !matches!(result, JobResult::LaunchError(_)))
    {
        return Err(invalid(
            "Pool settlement differs from verified executor outcome",
        ));
    }

    let member = state
        .members
        .get(&number)
        .ok_or_else(|| invalid("Pool terminal membership missing"))?;
    if job.binding.as_ref() != Some(&member.binding) || job.context != member.context {
        return Err(invalid("Pool settlement captured identity changed"));
    }
    state.members.remove(&number);
    Ok(())
}
