//! Shared trusted-core mutations. Owning callers clone/validate before commit;
//! these helpers do not authorize, write a store, dispatch or recover an attempt.
use super::*;

pub(in crate::scheduler) fn subsystem(
    state: &mut Snapshot,
    subsystem: &str,
    settings: Subsystem,
) -> io::Result<()> {
    validate_key(state, subsystem)?;
    state.subsystems.insert(subsystem.into(), settings);
    Ok(())
}

pub(in crate::scheduler) fn queue(
    state: &mut Snapshot,
    queue: &str,
    settings: JobQueue,
) -> io::Result<()> {
    validate_key(state, queue)?;
    validate_key(state, &settings.subsystem)?;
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
}

impl Registry {
    /// Offline owner has already reviewed authority. Exact reference checks only
    /// establish consistency; this component grants no access or activation.
    pub fn configure_subsystem(
        &mut self,
        reference: &Reference,
        settings: Subsystem,
    ) -> io::Result<()> {
        self.change(|state| {
            if state.catalog_subsystems.get(reference.name.as_str()) != Some(&reference.object_id) {
                return Err(invalid("Reviewed subsystem identity changed"));
            }
            subsystem(state, reference.name.as_str(), settings)
        })
    }
    pub fn configure_queue(&mut self, reference: &Reference, settings: JobQueue) -> io::Result<()> {
        self.change(|state| {
            exact_queue(state, reference)?;
            queue(state, reference.name.as_str(), settings)
        })
    }
    pub fn change_reviewed_queue(
        &mut self,
        reference: &Reference,
        change: queue_control::QueueChange,
    ) -> io::Result<JobQueue> {
        self.change(|state| {
            queue_control::change(state, reference.name.as_str(), &reference.object_id, change)
        })
    }
    /// Existing declared-AS budget only; never RSS/enforcement. Profile budgets
    /// retain their separate authenticated profile/UID admission interface.
    pub fn set_resource_budget(
        &mut self,
        scope: resources::Scope,
        reference: &Reference,
        limit: Option<resources::Budget>,
    ) -> io::Result<()> {
        self.change(|state| {
            match scope {
                resources::Scope::Queue => exact_queue(state, reference)?,
                resources::Scope::Subsystem => {
                    if state.catalog_subsystems.get(reference.name.as_str())
                        != Some(&reference.object_id)
                    {
                        return Err(invalid("Reviewed subsystem identity changed"));
                    }
                }
                resources::Scope::Profile => {
                    return Err(invalid(
                        "Profile budget requires separate profile/UID admission",
                    ));
                }
            }
            resources::set(state, scope, reference.name.as_str(), limit)
        })
    }
}
fn exact_queue(state: &Snapshot, reference: &Reference) -> io::Result<()> {
    if state
        .catalog_queues
        .get(reference.name.as_str())
        .is_none_or(|b| b.queue_id != reference.object_id)
    {
        return Err(invalid("Reviewed queue identity changed"));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
