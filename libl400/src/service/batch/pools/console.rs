//! Logical pool administration. No executor, process inspection or physical I/O.
use super::*;
use crate::cgroup::{limits::Limits, pools::PoolPolicy};
use crate::scheduler::{
    Snapshot,
    pools::{PoolRef, State},
};
use sha2::{Digest, Sha256};

pub(in crate::service::batch) const PARAMETERS: &[&str] = &[
    "ACTION", "POOL", "GEN", "PARENT", "PARGEN", "CPUUS", "MEMMB", "HIGHMB", "PIDS", "CPUWGT",
    "IOWGT", "JOBQ", "JOB", "REVIEW", "CONFIRM",
];
fn required<'a>(fields: &'a BTreeMap<String, String>, key: &str) -> io::Result<&'a str> {
    fields
        .get(key)
        .map(String::as_str)
        .ok_or_else(|| invalid(format!("{key} required")))
}
fn number(fields: &BTreeMap<String, String>, key: &str) -> io::Result<u64> {
    let value = required(fields, key)?;
    let n: u64 = value
        .parse()
        .map_err(|_| invalid(format!("Invalid {key}")))?;
    if n == 0 || n.to_string() != value {
        return Err(invalid(format!(
            "{key} requires a canonical positive integer"
        )));
    }
    Ok(n)
}
fn reference(
    fields: &BTreeMap<String, String>,
    name: &str,
    generation: &str,
) -> io::Result<PoolRef> {
    let label = required(fields, name)?.to_ascii_uppercase();
    crate::object::validate_object_name(&label).map_err(invalid)?;
    Ok(PoolRef {
        name: label,
        generation: number(fields, generation)?,
    })
}
fn policy(fields: &BTreeMap<String, String>) -> io::Result<PoolPolicy> {
    let mb = |key| {
        number(fields, key)?
            .checked_mul(1024 * 1024)
            .ok_or_else(|| invalid("MiB overflow"))
    };
    let policy = PoolPolicy {
        limits: Limits {
            cpu_quota_us: number(fields, "CPUUS")?,
            cpu_period_us: 100_000,
            memory_max_bytes: mb("MEMMB")?,
            pids_max: number(fields, "PIDS")?,
        },
        memory_high_bytes: mb("HIGHMB")?,
        cpu_weight: number(fields, "CPUWGT")?,
        io_weight: number(fields, "IOWGT")?,
    };
    policy.validate()?;
    Ok(policy)
}
enum Change {
    Create(String, Option<PoolRef>, PoolPolicy),
    Resize(PoolRef, PoolPolicy),
    Remove(PoolRef),
    Route(String, PoolRef),
    Unroute(String),
    Reconcile(u64),
}
fn plan(action: &str, fields: &BTreeMap<String, String>) -> io::Result<Change> {
    let specific: &[&str] = match action {
        "*CRT" => &[
            "POOL", "PARENT", "PARGEN", "CPUUS", "MEMMB", "HIGHMB", "PIDS", "CPUWGT", "IOWGT",
        ],
        "*CHG" => &[
            "POOL", "GEN", "CPUUS", "MEMMB", "HIGHMB", "PIDS", "CPUWGT", "IOWGT",
        ],
        "*RMV" => &["POOL", "GEN"],
        "*ROUTE" => &["JOBQ", "POOL", "GEN"],
        "*UNROUTE" => &["JOBQ"],
        "*RECONCILE" => &["JOB"],
        _ => {
            return Err(invalid(
                "ACTION requires *DSP,*CRT,*CHG,*RMV,*ROUTE,*UNROUTE,*RECONCILE",
            ));
        }
    };
    if fields.keys().any(|k| {
        !["ACTION", "REVIEW", "CONFIRM"].contains(&k.as_str()) && !specific.contains(&k.as_str())
    }) {
        return Err(invalid("Parameter not applicable to pool ACTION"));
    }
    Ok(match action {
        "*CRT" => {
            let label = required(fields, "POOL")?.to_ascii_uppercase();
            crate::object::validate_object_name(&label).map_err(invalid)?;
            let parent = match fields.get("PARENT").map(String::as_str) {
                None | Some("*NONE") if !fields.contains_key("PARGEN") => None,
                Some("*NONE") | None => return Err(invalid("PARGEN requires a parent")),
                _ => Some(reference(fields, "PARENT", "PARGEN")?),
            };
            Change::Create(label, parent, policy(fields)?)
        }
        "*CHG" => Change::Resize(reference(fields, "POOL", "GEN")?, policy(fields)?),
        "*RMV" => Change::Remove(reference(fields, "POOL", "GEN")?),
        "*ROUTE" | "*UNROUTE" => {
            let queue = required(fields, "JOBQ")?.to_ascii_uppercase();
            crate::object::validate_object_name(&queue).map_err(invalid)?;
            if action == "*ROUTE" {
                Change::Route(queue, reference(fields, "POOL", "GEN")?)
            } else {
                Change::Unroute(queue)
            }
        }
        "*RECONCILE" => Change::Reconcile(number(fields, "JOB")?),
        _ => unreachable!(),
    })
}
fn authorize(manager: &Manager, session: &Session, snapshot: &Snapshot) -> io::Result<()> {
    if session.context.root != manager.root
        || crate::identity::account_identity(session.peer.uid, session.peer.gid)?
            != session.context.identity
        || snapshot.catalog_queues.is_empty()
    {
        return Err(invalid(
            "Pool administration requires the current authenticated scheduler domain",
        ));
    }
    // Global hierarchy affects all registered queues: reuse their existing ALL
    // authority, without a new role, implicit grant or a user-supplied identity.
    for binding in snapshot.catalog_queues.values() {
        Manager::authority(
            session,
            &binding.queue,
            "*JOBQ",
            crate::auth::L400Authority::All,
        )?;
        Manager::authority(
            session,
            &binding.subsystem,
            "*SBSD",
            crate::auth::L400Authority::All,
        )?;
        verify_binding(session, binding)?;
    }
    for (name, id) in &snapshot.catalog_subsystems {
        Manager::authority(session, name, "*SBSD", crate::auth::L400Authority::All)?;
        if catalog_identity(&manager.root, name, "*SBSD")? != *id {
            return Err(invalid("Pool subsystem identity changed"));
        }
    }
    Ok(())
}
fn review(session: &Session, snapshot: &Snapshot, pools: &Option<State>) -> io::Result<String> {
    let identity = &session.context.identity;
    let bytes = serde_json::to_vec(&(
        "l400-pool-console-v1",
        &session.context.root,
        session.peer.uid,
        session.peer.gid,
        &identity.profile,
        &identity.groups,
        &identity.group_ids,
        snapshot,
        pools,
    ))
    .map_err(invalid)?;
    Ok(Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}
/// Exact metadata comparison only. No inference that an absent PID has exited.
pub(super) fn status(
    snapshot: &Snapshot,
    number: u64,
    member: Option<&crate::scheduler::pools::Membership>,
) -> &'static str {
    let Some(job) = snapshot.jobs.get(&number) else {
        return "RETAIN_MISSING_JOB";
    };
    let Some(member) = member else {
        return match job.state {
            JobState::Queued | JobState::Held => "PENDING",
            JobState::Starting
            | JobState::Running
            | JobState::RunningHeld
            | JobState::Ending
            | JobState::Interrupted => "RETAIN_UNASSOCIATED",
            _ => "NO_MEMBERSHIP",
        };
    };
    if job.binding.as_ref() != Some(&member.binding)
        || job.context != member.context
        || snapshot.catalog_queues.get(&member.binding.queue) != Some(&member.binding)
    {
        return "RETAIN_IDENTITY_MISMATCH";
    }
    if job.state == JobState::Failed
        && job.process.is_none()
        && matches!(job.result, Some(JobResult::LaunchError(_)))
    {
        "RELEASABLE_NO_PROCESS_FAILURE"
    } else {
        "RETAIN_EXECUTOR_OR_UNCERTAINTY"
    }
}
fn table(columns: &[&str], rows: Vec<Vec<Option<String>>>) -> ResultTable {
    ResultTable {
        columns: columns.iter().map(|s| (*s).into()).collect(),
        rows,
    }
}
fn display(session: &Session, snapshot: &Snapshot, state: &Option<State>) -> io::Result<Response> {
    let token = review(session, snapshot, state)?;
    let mut pools = vec![];
    let mut routes = vec![];
    if let Some(state) = state {
        for pool in state.pools().values() {
            let capacity = state.capacity(&pool.identity)?;
            pools.push(vec![
                Some(pool.identity.name.clone()),
                Some(pool.identity.generation.to_string()),
                pool.parent
                    .as_ref()
                    .map(|r| format!("{}:{}", r.name, r.generation)),
                Some(pool.policy.limits.cpu_quota_us.to_string()),
                Some(pool.policy.limits.memory_max_bytes.to_string()),
                Some(pool.policy.memory_high_bytes.to_string()),
                Some(pool.policy.limits.pids_max.to_string()),
                Some(pool.policy.cpu_weight.to_string()),
                Some(pool.policy.io_weight.to_string()),
                Some(capacity.unallocated.cpu_quota_us.to_string()),
                Some(capacity.unallocated.memory_max_bytes.to_string()),
                Some(capacity.unallocated.task_cap.to_string()),
                Some(capacity.member_jobs.to_string()),
            ]);
        }
    }
    for binding in snapshot.catalog_queues.values() {
        let route = state.as_ref().and_then(|s| s.routes().get(&binding.queue));
        routes.push(vec![
            Some(binding.queue.clone()),
            Some(binding.queue_id.clone()),
            Some(binding.subsystem.clone()),
            Some(binding.subsystem_id.clone()),
            route.map(|r| format!("{}:{}", r.pool.name, r.pool.generation)),
            Some(
                match route {
                    Some(r) if &r.binding != binding => "RETAIN_STALE_BINDING",
                    Some(_) => "ROUTED",
                    None => "UNROUTED",
                }
                .into(),
            ),
        ]);
    }
    // Also show stale routes whose queue is no longer in the scheduler catalog.
    if let Some(state) = state {
        for route in state.routes().values() {
            if !snapshot.catalog_queues.contains_key(&route.binding.queue) {
                routes.push(vec![
                    Some(route.binding.queue.clone()),
                    Some(route.binding.queue_id.clone()),
                    Some(route.binding.subsystem.clone()),
                    Some(route.binding.subsystem_id.clone()),
                    Some(format!("{}:{}", route.pool.name, route.pool.generation)),
                    Some("RETAIN_MISSING_QUEUE".into()),
                ]);
            }
        }
    }
    let numbers: std::collections::BTreeSet<u64> = snapshot
        .jobs
        .keys()
        .copied()
        .chain(state.iter().flat_map(|s| s.memberships().keys().copied()))
        .collect();
    let jobs = numbers
        .into_iter()
        .map(|n| {
            let member = state.as_ref().and_then(|s| s.memberships().get(&n));
            vec![
                Some(n.to_string()),
                snapshot.jobs.get(&n).map(|j| format!("{:?}", j.state)),
                member.map(|m| format!("{}:{}", m.pool.name, m.pool.generation)),
                Some(status(snapshot, n, member).into()),
            ]
        })
        .collect();
    Ok(Response {
        tables: vec![
            table(
                &["REVIEW", "POOL_REVISION", "PHYSICAL_BACKEND"],
                vec![vec![
                    Some(token),
                    state.as_ref().map(|s| s.revision().to_string()),
                    Some("UNAVAILABLE_DISPATCH_BLOCKED_WHEN_CONFIGURED".into()),
                ]],
            ),
            table(
                &[
                    "POOL",
                    "GEN",
                    "PARENT",
                    "CPU_US",
                    "MEM_BYTES",
                    "HIGH_BYTES",
                    "TASK_CAP",
                    "CPU_WEIGHT",
                    "IO_WEIGHT",
                    "UNALLOC_CPU_US",
                    "UNALLOC_MEM_BYTES",
                    "UNALLOC_TASKS",
                    "MEMBER_JOBS",
                ],
                pools,
            ),
            table(
                &["JOBQ", "OBJID", "SBS", "SBSID", "POOL", "ROUTE_STATE"],
                routes,
            ),
            table(&["JOB", "JOB_STATE", "POOL", "JOINT_STATE"], jobs),
        ],
        ..Response::status(
            "CPF0000",
            "Logical pool metadata only; physical join/enforcement unavailable. REVIEW and CONFIRM(*YES) required for changes; uncertainty retained.",
        )
    })
}
pub(in crate::service::batch) fn command(
    manager: &Manager,
    session: &Session,
    store: &mut Scheduler,
    fields: &BTreeMap<String, String>,
) -> io::Result<Response> {
    let action = fields.get("ACTION").map_or("*DSP", String::as_str);
    let snapshot = store.snapshot()?.clone();
    authorize(manager, session, &snapshot)?;
    let mut owner = locked(&manager.pools)?;
    let before = owner.as_ref().map(Backend::load).transpose()?;
    if before.as_ref().is_some_and(|s| !s.belongs_to(store)) {
        return Err(invalid("Pool scheduler domain changed"));
    }
    if action == "*DSP" {
        if fields.keys().any(|k| k != "ACTION") {
            return Err(invalid("*DSP accepts only ACTION"));
        }
        return display(session, &snapshot, &before);
    }
    let change = plan(action, fields)?;
    if required(fields, "CONFIRM")? != "*YES"
        || required(fields, "REVIEW")? != review(session, &snapshot, &before)?
    {
        return Err(invalid(
            "Pool review changed or confirmation absent; display both stores again",
        ));
    }
    if owner.is_none() {
        // Prevalidate a first root in memory before creating any persistent metadata.
        let Change::Create(name, None, policy) = &change else {
            return Err(invalid("Create an explicit root pool first"));
        };
        PoolManager::new(
            &mut *store,
            crate::scheduler::pools::FixtureBackend::default(),
        )?
        .create_pool(name, None, policy.clone())?;
        *owner = Some(FileBackend::open(&manager.root.join(".scheduler/pools"))?);
    }
    let mut pools = PoolManager::new(&mut *store, owner.as_mut().unwrap())?;
    match change {
        Change::Create(name, parent, policy) => {
            pools.create_pool(&name, parent.as_ref(), policy)?;
        }
        Change::Resize(pool, policy) => pools.resize_pool(&pool, policy)?,
        Change::Remove(pool) => pools.remove_pool(&pool)?,
        Change::Route(queue, pool) => {
            let binding = Manager::queue_binding(&snapshot, &queue)?;
            pools.route_queue(binding, &pool)?;
        }
        Change::Unroute(queue) => {
            let route = before
                .as_ref()
                .and_then(|s| s.routes().get(&queue))
                .ok_or_else(|| invalid("Route missing"))?;
            pools.unroute_queue(route)?;
        }
        Change::Reconcile(number) => {
            let member = before.as_ref().and_then(|s| s.memberships().get(&number));
            if status(&snapshot, number, member) != "RELEASABLE_NO_PROCESS_FAILURE" {
                return Err(invalid(
                    "Reconciliation retains this association: no matching no-process launch failure",
                ));
            }
            pools.release_launch_failure(number)?;
        }
    }
    let after = Some(pools.snapshot()?);
    display(session, &snapshot, &after)
}
