use super::*;
use crate::scheduler::{JobResult, JobState, ProcessIdentity};
use std::borrow::{Borrow, BorrowMut};

/// Owns or borrows the existing scheduler owner. No process executor, installed
/// command, host backend or authorization layer is supplied by this component.
pub struct PoolManager<B: Backend, S = Scheduler> {
    scheduler: S,
    backend: B,
}
impl<B: Backend, S: Borrow<Scheduler> + BorrowMut<Scheduler>> PoolManager<B, S> {
    pub fn new(scheduler: S, mut backend: B) -> io::Result<Self> {
        let source: &Scheduler = scheduler.borrow();
        source.snapshot()?;
        let mut state = backend.load()?;
        state.validate()?;
        if let Some(domain) = &state.domain {
            if domain != &source.directory {
                return Err(invalid(
                    "Pool backend belongs to a different scheduler domain",
                ));
            }
        } else {
            state.domain = Some(source.directory.clone());
            state.revision = 1;
            state.validate()?;
            backend.compare_exchange(0, state)?;
        }
        Ok(Self { scheduler, backend })
    }
    pub fn scheduler(&self) -> &Scheduler {
        self.scheduler.borrow()
    }
    pub fn scheduler_mut(&mut self) -> &mut Scheduler {
        self.scheduler.borrow_mut()
    }
    pub fn into_parts(self) -> (S, B) {
        (self.scheduler, self.backend)
    }
    pub fn snapshot(&self) -> io::Result<State> {
        self.scheduler().snapshot()?;
        let state = self.backend.load()?;
        state.validate()?;
        if state.domain.as_ref() != Some(&self.scheduler().directory) {
            return Err(invalid("Pool scheduler domain changed"));
        }
        Ok(state)
    }
    fn change<R>(&mut self, operation: impl FnOnce(&mut State) -> io::Result<R>) -> io::Result<R> {
        let before = self.snapshot()?;
        let mut next = before.clone();
        next.revision = next
            .revision
            .checked_add(1)
            .ok_or_else(|| invalid("Pool revision exhausted"))?;
        let result = operation(&mut next)?;
        next.validate()?;
        self.backend.compare_exchange(before.revision, next)?;
        Ok(result)
    }
    pub fn create_pool(
        &mut self,
        label: &str,
        parent: Option<&PoolRef>,
        policy: PoolPolicy,
    ) -> io::Result<PoolRef> {
        name(label)?;
        policy.validate()?;
        self.change(|state| {
            if state.pools.contains_key(label) {
                return Err(invalid("Pool label already exists"));
            }
            if let Some(parent) = parent {
                state.pool(parent)?;
            } else if !state.pools.is_empty() {
                return Err(invalid("Pool root already exists"));
            }
            let identity = PoolRef {
                name: label.into(),
                generation: state.revision,
            };
            state.pools.insert(
                label.into(),
                Pool {
                    identity: identity.clone(),
                    parent: parent.cloned(),
                    policy,
                },
            );
            Ok(identity)
        })
    }
    /// Drain all logical subtree memberships before changing configured caps.
    pub fn resize_pool(&mut self, identity: &PoolRef, policy: PoolPolicy) -> io::Result<()> {
        policy.validate()?;
        self.change(|state| {
            state.pool(identity)?;
            if state.capacity(identity)?.member_jobs != 0 {
                return Err(invalid("Drain pool subtree memberships before resizing"));
            }
            state.pools.get_mut(&identity.name).unwrap().policy = policy;
            Ok(())
        })
    }
    pub fn remove_pool(&mut self, identity: &PoolRef) -> io::Result<()> {
        self.change(|state| {
            state.pool(identity)?;
            if state
                .pools
                .values()
                .any(|p| p.parent.as_ref() == Some(identity))
                || state.routes.values().any(|r| &r.pool == identity)
                || state.members.values().any(|m| &m.pool == identity)
            {
                return Err(invalid("Pool children/routes/memberships prevent removal"));
            }
            state.pools.remove(&identity.name);
            Ok(())
        })
    }
    fn current_binding(&self, expected: &QueueBinding) -> io::Result<()> {
        expected.validate()?;
        let snapshot = self.scheduler().snapshot()?;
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
    pub fn route_queue(&mut self, binding: &QueueBinding, target: &PoolRef) -> io::Result<()> {
        self.current_binding(binding)?;
        self.change(|state| {
            state.leaf(target)?;
            if state
                .members
                .values()
                .any(|m| m.binding.queue == binding.queue)
            {
                return Err(invalid("Drain queue memberships before rerouting"));
            }
            if let Some(previous) = state.routes.get(&binding.queue)
                && &previous.binding != binding
            {
                return Err(invalid("Old queue route identity cannot be adopted"));
            }
            state.routes.insert(
                binding.queue.clone(),
                Route {
                    binding: binding.clone(),
                    pool: target.clone(),
                },
            );
            Ok(())
        })
    }
    /// Admission preflight only; service caller supplies current authenticated
    /// context and performs existing object authorities before this check.
    pub fn review_route(&self, binding: &QueueBinding, context: &JobContext) -> io::Result<Route> {
        context.validate()?;
        self.current_binding(binding)?;
        let state = self.snapshot()?;
        let route = state.routes.get(&binding.queue).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::WouldBlock,
                "Queue has no configured pool route",
            )
        })?;
        if &route.binding != binding {
            return Err(invalid("Pool route queue identity changed"));
        }
        state.leaf(&route.pool)?;
        Ok(route.clone())
    }
    pub fn unroute_queue(&mut self, reviewed: &Route) -> io::Result<()> {
        self.change(|state| {
            if state.routes.get(&reviewed.binding.queue) != Some(reviewed) {
                return Err(invalid("Reviewed pool queue route changed"));
            }
            if state
                .members
                .values()
                .any(|m| m.binding.queue == reviewed.binding.queue)
            {
                return Err(invalid("Queue still has pool memberships"));
            }
            state.routes.remove(&reviewed.binding.queue);
            Ok(())
        })
    }
    /// Associate an existing fresh Starting/no-process claim with its routed leaf.
    /// Does not claim/launch a job, move a PID or infer that a kernel join occurred.
    pub fn attach_claim(&mut self, number: u64) -> io::Result<Membership> {
        let job = self
            .scheduler()
            .snapshot()?
            .jobs
            .get(&number)
            .ok_or_else(|| invalid("Job missing"))?
            .clone();
        if job.state != JobState::Starting || job.process.is_some() || job.result.is_some() {
            return Err(invalid(
                "Pool attachment requires a fresh Starting claim without process/result",
            ));
        }
        let binding = job
            .binding
            .as_ref()
            .ok_or_else(|| invalid("Job lacks pinned queue identity"))?;
        self.current_binding(binding)?;
        self.change(|state| {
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
                context: job.context,
                binding: binding.clone(),
                pool: route.pool.clone(),
            };
            state.members.insert(number, membership.clone());
            Ok(membership)
        })
    }
    /// The finite no-executor circuit can release only a known launch failure
    /// with no process. Missing/uncertain/live attempts are retained, not inferred
    /// finished. Real worker reap/detach requires a separately accepted backend.
    pub fn release_launch_failure(&mut self, number: u64) -> io::Result<()> {
        let job = self
            .scheduler()
            .snapshot()?
            .jobs
            .get(&number)
            .ok_or_else(|| invalid("Job missing"))?
            .clone();
        if job.state != JobState::Failed
            || job.process.is_some()
            || !matches!(job.result, Some(JobResult::LaunchError(_)))
        {
            return Err(invalid(
                "Pool release requires a verified no-process launch failure",
            ));
        }
        self.change(|state| {
            let member = state
                .members
                .get(&number)
                .ok_or_else(|| invalid("Pool membership missing"))?;
            if job.binding.as_ref() != Some(&member.binding) || job.context != member.context {
                return Err(invalid("Captured pool job identity differs"));
            }
            state.members.remove(&number);
            Ok(())
        })
    }
    /// Trusted executor settlement only: caller must own and reap the execution
    /// and confirm no remaining groups. This method never samples/signals PIDs.
    pub(crate) fn release_terminal(
        &mut self,
        number: u64,
        process: Option<&ProcessIdentity>,
        result: &JobResult,
    ) -> io::Result<()> {
        let job = self
            .scheduler()
            .snapshot()?
            .jobs
            .get(&number)
            .ok_or_else(|| invalid("Pool terminal job missing"))?
            .clone();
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
        self.change(|state| {
            let member = state
                .members
                .get(&number)
                .ok_or_else(|| invalid("Pool terminal membership missing"))?;
            if job.binding.as_ref() != Some(&member.binding) || job.context != member.context {
                return Err(invalid("Pool settlement captured identity changed"));
            }
            state.members.remove(&number);
            Ok(())
        })
    }
}
