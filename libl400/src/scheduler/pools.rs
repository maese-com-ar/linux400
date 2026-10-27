//! Integrated pool configuration and pre-launch membership over one scheduler.
//! Fixture and locked-file metadata backends are supplied; no kernel adapter.
//! This module performs
//! no cgroup/process I/O and neither authenticates callers nor launches jobs.
use super::{JobContext, QueueBinding, Scheduler, invalid, name};
use crate::cgroup::pools::PoolPolicy;
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    path::{Component, PathBuf},
};

mod fixture;
mod manager;
pub(in crate::scheduler) mod persistent;
pub use fixture::FixtureBackend;
pub use manager::PoolManager;
pub use persistent::FileBackend;

/// Logical configuration incarnation, not a catalog object or capability.
/// A deleted/recreated label receives a new generation, never its old reference.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PoolRef {
    pub name: String,
    pub generation: u64,
}
impl PoolRef {
    fn validate(&self) -> io::Result<()> {
        name(&self.name)?;
        if self.generation == 0 {
            return Err(invalid("Pool generation must be positive"));
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pool {
    pub identity: PoolRef,
    pub parent: Option<PoolRef>,
    pub policy: PoolPolicy,
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Route {
    pub binding: QueueBinding,
    pub pool: PoolRef,
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Membership {
    pub job_number: u64,
    pub context: JobContext,
    pub binding: QueueBinding,
    pub pool: PoolRef,
}

/// Finite caps allocated to direct children, NOT observed usage or free RAM.
/// CPU periods share the existing fixed100000us policy. Task caps are not jobs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Capacity {
    pub cpu_quota_us: u64,
    pub memory_max_bytes: u64,
    pub task_cap: u64,
}
impl Capacity {
    fn from_policy(p: &PoolPolicy) -> Self {
        Self {
            cpu_quota_us: p.limits.cpu_quota_us,
            memory_max_bytes: p.limits.memory_max_bytes,
            task_cap: p.limits.pids_max,
        }
    }
    fn plus(self, other: Self) -> io::Result<Self> {
        Ok(Self {
            cpu_quota_us: self
                .cpu_quota_us
                .checked_add(other.cpu_quota_us)
                .ok_or_else(|| invalid("Pool CPU allocation overflow"))?,
            memory_max_bytes: self
                .memory_max_bytes
                .checked_add(other.memory_max_bytes)
                .ok_or_else(|| invalid("Pool memory allocation overflow"))?,
            task_cap: self
                .task_cap
                .checked_add(other.task_cap)
                .ok_or_else(|| invalid("Pool task allocation overflow"))?,
        })
    }
    fn minus(self, other: Self) -> io::Result<Self> {
        Ok(Self {
            cpu_quota_us: self
                .cpu_quota_us
                .checked_sub(other.cpu_quota_us)
                .ok_or_else(|| invalid("Child CPU caps exceed parent allocation"))?,
            memory_max_bytes: self
                .memory_max_bytes
                .checked_sub(other.memory_max_bytes)
                .ok_or_else(|| invalid("Child memory caps exceed parent allocation"))?,
            task_cap: self
                .task_cap
                .checked_sub(other.task_cap)
                .ok_or_else(|| invalid("Child task caps exceed parent allocation"))?,
        })
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapacityReport {
    pub configured: Capacity,
    pub allocated_to_children: Capacity,
    pub unallocated: Capacity,
    /// Logical job associations in this subtree, not a pids.current count.
    pub member_jobs: usize,
}

/// The file backend encodes an explicit versioned envelope. The directory key pins the
/// single owned Scheduler's logical domain; it is not a kernel identity proof.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct State {
    revision: u64,
    domain: Option<PathBuf>,
    pools: BTreeMap<String, Pool>,
    routes: BTreeMap<String, Route>,
    members: BTreeMap<u64, Membership>,
}
impl State {
    pub(crate) fn belongs_to(&self, scheduler: &Scheduler) -> bool {
        self.domain.as_ref() == Some(&scheduler.directory)
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn pools(&self) -> &BTreeMap<String, Pool> {
        &self.pools
    }
    pub fn routes(&self) -> &BTreeMap<String, Route> {
        &self.routes
    }
    pub fn memberships(&self) -> &BTreeMap<u64, Membership> {
        &self.members
    }
    fn pool(&self, identity: &PoolRef) -> io::Result<&Pool> {
        let pool = self
            .pools
            .get(&identity.name)
            .ok_or_else(|| invalid("Pool missing"))?;
        if &pool.identity != identity {
            return Err(invalid("Reviewed pool incarnation changed"));
        }
        Ok(pool)
    }
    fn leaf(&self, identity: &PoolRef) -> io::Result<&Pool> {
        let pool = self.pool(identity)?;
        if pool.parent.is_none()
            || self
                .pools
                .values()
                .any(|p| p.parent.as_ref() == Some(identity))
        {
            return Err(invalid("Only a non-root leaf pool can receive a queue/job"));
        }
        Ok(pool)
    }
    fn below(&self, child: &PoolRef, ancestor: &PoolRef) -> io::Result<bool> {
        let mut at = Some(child);
        let mut seen = BTreeSet::new();
        while let Some(identity) = at {
            if !seen.insert(identity.name.as_str()) {
                return Err(invalid("Pool hierarchy cycle"));
            }
            let pool = self.pool(identity)?;
            if identity == ancestor {
                return Ok(true);
            }
            at = pool.parent.as_ref();
        }
        Ok(false)
    }
    pub fn capacity(&self, identity: &PoolRef) -> io::Result<CapacityReport> {
        let pool = self.pool(identity)?;
        let configured = Capacity::from_policy(&pool.policy);
        let allocated_to_children = self
            .pools
            .values()
            .filter(|p| p.parent.as_ref() == Some(identity))
            .try_fold(Capacity::default(), |sum, p| {
                sum.plus(Capacity::from_policy(&p.policy))
            })?;
        let unallocated = configured.minus(allocated_to_children)?;
        let mut member_jobs = 0;
        for member in self.members.values() {
            if self.below(&member.pool, identity)? {
                member_jobs += 1;
            }
        }
        Ok(CapacityReport {
            configured,
            allocated_to_children,
            unallocated,
            member_jobs,
        })
    }
    fn validate(&self) -> io::Result<()> {
        let Some(domain) = &self.domain else {
            if self.revision != 0
                || !self.pools.is_empty()
                || !self.routes.is_empty()
                || !self.members.is_empty()
            {
                return Err(invalid("Unbound pool backend is not empty"));
            }
            return Ok(());
        };
        if !domain.is_absolute()
            || domain
                .components()
                .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
            || self.revision == 0
        {
            return Err(invalid("Invalid scheduler domain/revision"));
        }
        if self.pools.is_empty() {
            if !self.routes.is_empty() || !self.members.is_empty() {
                return Err(invalid("Pool references without a hierarchy"));
            }
            return Ok(());
        }
        if self.pools.len() > 128 || self.pools.values().filter(|p| p.parent.is_none()).count() != 1
        {
            return Err(invalid(
                "Pool hierarchy needs one root and at most128 pools",
            ));
        }
        let mut generations = BTreeSet::new();
        for (key, pool) in &self.pools {
            pool.identity.validate()?;
            pool.policy.validate()?;
            if key != &pool.identity.name
                || pool.identity.generation > self.revision
                || !generations.insert(pool.identity.generation)
            {
                return Err(invalid("Invalid pool incarnation/key"));
            }
            if let Some(parent) = &pool.parent {
                self.pool(parent)?;
            }
            // Walk to root even when the starting node is its own ancestor.
            if let Some(parent) = &pool.parent
                && self.below(parent, &pool.identity)?
            {
                return Err(invalid("Pool hierarchy cycle"));
            }
            self.capacity(&pool.identity)?;
        }
        for (queue, route) in &self.routes {
            route.binding.validate()?;
            if queue != &route.binding.queue {
                return Err(invalid("Invalid pool queue route key"));
            }
            self.leaf(&route.pool)?;
        }
        for (number, member) in &self.members {
            member.context.validate()?;
            member.binding.validate()?;
            if *number == 0 || *number != member.job_number {
                return Err(invalid("Invalid pool job number"));
            }
            self.leaf(&member.pool)?;
            if self.routes.get(&member.binding.queue)
                != Some(&Route {
                    binding: member.binding.clone(),
                    pool: member.pool.clone(),
                })
            {
                return Err(invalid("Membership differs from pinned queue route"));
            }
        }
        Ok(())
    }
}

/// Pure cross-store validation/conversion. It preserves generations, membership,
/// configured limits and the exact directory domain; grants no kernel capability.
pub(in crate::scheduler) fn qualify_cold(
    bytes: &[u8],
    before: &super::Snapshot,
    after: &super::Snapshot,
    domain: &std::path::Path,
) -> io::Result<Vec<u8>> {
    let mut state = persistent::decode(bytes)?;
    if state.domain.as_deref() != Some(domain) {
        return Err(invalid("Pool sidecar scheduler domain mismatch"));
    }
    fn cross(state: &State, snapshot: &super::Snapshot) -> io::Result<()> {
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
    cross(&state, before)?;
    if before.version == super::VERSION {
        let qualify = |binding: &mut QueueBinding| {
            binding.queue = format!("QSYS/{}", binding.queue);
            binding.subsystem = format!("QSYS/{}", binding.subsystem);
        };
        state.routes = state
            .routes
            .into_values()
            .map(|mut route| {
                qualify(&mut route.binding);
                (route.binding.queue.clone(), route)
            })
            .collect();
        for member in state.members.values_mut() {
            qualify(&mut member.binding);
        }
    }
    state.validate()?;
    cross(&state, after)?;
    persistent::encode(&state)
}

/// Configuration-store contract, not atomic kernel writes. Fixture errors leave
/// state unchanged. If a persistent commit outcome is uncertain, the backend
/// must refuse subsequent access; never continue from a possibly stale cache.
pub trait Backend {
    fn load(&self) -> io::Result<State>;
    fn compare_exchange(&mut self, expected_revision: u64, next: State) -> io::Result<()>;
}
impl<B: Backend + ?Sized> Backend for &mut B {
    fn load(&self) -> io::Result<State> {
        (**self).load()
    }
    fn compare_exchange(&mut self, expected_revision: u64, next: State) -> io::Result<()> {
        (**self).compare_exchange(expected_revision, next)
    }
}

#[cfg(test)]
mod tests;
