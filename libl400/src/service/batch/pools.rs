//! Pool metadata hooks behind the existing authenticated batch authorities.
//! No physical adapter is installed; configured pools stop dispatch before claim.
mod console;
use super::*;
use crate::scheduler::pools::{Backend, FileBackend, PoolManager};
pub(super) use console::{PARAMETERS, command};

pub(super) fn open(root: &Path) -> io::Result<Option<FileBackend>> {
    let directory = root.join(".scheduler/pools");
    if directory.try_exists()? {
        Ok(Some(FileBackend::open(&directory)?))
    } else {
        Ok(None)
    }
}
pub(super) fn admission(
    manager: &Manager,
    store: &mut Scheduler,
    binding: &crate::scheduler::QueueBinding,
    context: &JobContext,
) -> io::Result<()> {
    let mut pools = locked(&manager.pools)?;
    if let Some(backend) = pools.as_mut() {
        PoolManager::new(store, backend)?.review_route(binding, context)?;
    }
    Ok(())
}
pub(super) fn require_physical_backend(manager: &Manager) -> io::Result<()> {
    let pools = locked(&manager.pools)?;
    if let Some(backend) = pools.as_ref() {
        backend.load()?;
        return Err(invalid(
            "Pool configuration present but physical join/enforcement backend unavailable; no claim or launch",
        ));
    }
    Ok(())
}
/// Called after normal worker context/definition checks and before CALL effects.
/// Reauthorizes current identity/pins as well, so fixtures exercise this exact gate.
pub(super) fn attach(
    manager: &Manager,
    store: &mut Scheduler,
    session: &Session,
    number: u64,
) -> io::Result<()> {
    let mut pools = locked(&manager.pools)?;
    let Some(backend) = pools.as_mut() else {
        return Ok(());
    };
    let job = store
        .snapshot()?
        .jobs
        .get(&number)
        .ok_or_else(|| invalid("Pool claim missing"))?
        .clone();
    let identity = crate::identity::account_identity(session.peer.uid, session.peer.gid)?;
    if session.context.root != manager.root
        || identity != session.context.identity
        || session.peer.uid != job.context.uid
        || session.peer.gid != job.context.gid
        || identity.profile != job.context.profile
        || identity.group_ids != job.context.supplementary_gids
        || session.context.current_library != job.context.current_library
        || session.context.library_list != job.context.library_list
    {
        return Err(invalid(
            "Pool claim requires current authenticated captured job context",
        ));
    }
    let binding = Manager::job_binding(&job)?;
    Manager::authority(
        session,
        &binding.queue,
        "*JOBQ",
        crate::auth::L400Authority::Use,
    )?;
    Manager::authority(
        session,
        &binding.subsystem,
        "*SBSD",
        crate::auth::L400Authority::Use,
    )?;
    verify_binding(session, binding)?;
    PoolManager::new(store, backend)?.attach_claim(number)?;
    Ok(())
}
/// The caller owns the executor: completed Child waits have emptied its groups.
/// These inputs are internal receipts, not request parameters or PID observations.
pub(super) fn reap(
    manager: &Manager,
    store: &mut Scheduler,
    number: u64,
    groups_empty: bool,
    primary: Option<u32>,
) -> io::Result<()> {
    let mut pools = locked(&manager.pools)?;
    let Some(backend) = pools.as_mut() else {
        return Ok(());
    };
    let job = store
        .snapshot()?
        .jobs
        .get(&number)
        .ok_or_else(|| invalid("Pool settled job missing"))?
        .clone();
    if !matches!(
        job.state,
        JobState::Ended | JobState::Completed | JobState::Failed
    ) {
        return Ok(());
    }
    if !groups_empty || job.process.as_ref().map(|p| p.pid) != primary {
        return Err(invalid(
            "Pool reap requires owned empty executor groups and matching primary",
        ));
    }
    let result = job
        .result
        .as_ref()
        .ok_or_else(|| invalid("Pool settled result missing"))?;
    let mut pools = PoolManager::new(store, backend)?;
    if !pools.snapshot()?.memberships().contains_key(&number)
        && job.process.is_none()
        && matches!(result, JobResult::LaunchError(_))
    {
        return Ok(()); // Thread failed before association; no pool member was created.
    }
    pools.release_terminal(number, job.process.as_ref(), result)
}

#[cfg(test)]
mod tests;
