//! Logical admission reservations of declared class RLIMIT_AS caps, not RSS or
//! kernel/job-tree enforcement. Interrupted attempts retain reservations until
//! explicit reviewed acknowledgement. This trusted core does not authorize users.
use super::*;
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Budget {
    pub declared_as_mb: u64,
}
impl Budget {
    fn validate(&self) -> io::Result<()> {
        if !(64..=1_048_576).contains(&self.declared_as_mb) {
            return Err(invalid("Declared AS budget must be 64..1048576 MiB"));
        }
        Ok(())
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Budgets {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub queues: BTreeMap<String, Budget>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub subsystems: BTreeMap<String, Budget>,
}
impl Budgets {
    pub fn is_empty(&self) -> bool {
        self.queues.is_empty() && self.subsystems.is_empty()
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Queue,
    Subsystem,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    pub declared_as_mb: u64,
    pub unclassified: u64,
}
fn contains(state: &Snapshot, scope: Scope, target: &str, job: &ScheduledJob) -> bool {
    match scope {
        Scope::Queue => job.queue == target,
        Scope::Subsystem => state
            .queues
            .get(&job.queue)
            .is_some_and(|q| q.subsystem == target),
    }
}
fn reserved(job: &ScheduledJob) -> bool {
    job.state.consumes_slot()
        || (job.state == JobState::Interrupted && job.result == Some(JobResult::Interrupted))
}
pub fn usage(state: &Snapshot, scope: Scope, target: &str) -> io::Result<Usage> {
    let mut total = Usage::default();
    for job in state
        .jobs
        .values()
        .filter(|j| reserved(j) && contains(state, scope, target, j))
    {
        match &job.policy {
            Some(p) => {
                p.validate()?;
                total.declared_as_mb = total
                    .declared_as_mb
                    .checked_add(p.memory_mb)
                    .ok_or_else(|| invalid("Resource reservation overflow"))?;
            }
            None => {
                total.unclassified = total
                    .unclassified
                    .checked_add(1)
                    .ok_or_else(|| invalid("Resource count overflow"))?
            }
        }
    }
    Ok(total)
}
pub fn budget<'a>(state: &'a Snapshot, scope: Scope, target: &str) -> Option<&'a Budget> {
    match scope {
        Scope::Queue => state.resources.queues.get(target),
        Scope::Subsystem => state.resources.subsystems.get(target),
    }
}
fn pinned(state: &Snapshot, scope: Scope, target: &str) -> bool {
    match scope {
        Scope::Queue => state.catalog_queues.contains_key(target),
        Scope::Subsystem => state.catalog_subsystems.contains_key(target),
    }
}
pub(super) fn validate(state: &Snapshot) -> io::Result<()> {
    for (scope, map) in [
        (Scope::Queue, &state.resources.queues),
        (Scope::Subsystem, &state.resources.subsystems),
    ] {
        for (target, b) in map {
            name(target)?;
            b.validate()?;
            if !pinned(state, scope, target) {
                return Err(invalid("Budget target lacks pinned catalog identity"));
            }
            let u = usage(state, scope, target)?;
            if u.unclassified != 0 || u.declared_as_mb > b.declared_as_mb {
                return Err(invalid(
                    "Budget cannot cover reserved or uncertain attempts",
                ));
            }
        }
    }
    Ok(())
}
pub(super) fn set(
    state: &mut Snapshot,
    scope: Scope,
    target: &str,
    limit: Option<Budget>,
) -> io::Result<()> {
    name(target)?;
    if !pinned(state, scope, target) {
        return Err(invalid("Resource target must be pinned"));
    }
    let map = match scope {
        Scope::Queue => &mut state.resources.queues,
        Scope::Subsystem => &mut state.resources.subsystems,
    };
    if let Some(limit) = limit {
        limit.validate()?;
        map.insert(target.into(), limit);
    } else {
        map.remove(target);
    }
    validate(state)
}
pub(super) fn admission(
    state: &Snapshot,
    queue: &str,
    policy: Option<&ExecutionPolicy>,
) -> io::Result<()> {
    let q = state
        .queues
        .get(queue)
        .ok_or_else(|| invalid("Queue not configured"))?;
    for (scope, target) in [
        (Scope::Queue, queue),
        (Scope::Subsystem, q.subsystem.as_str()),
    ] {
        if let Some(b) = budget(state, scope, target) {
            let p = policy
                .ok_or_else(|| invalid("Configured budget requires captured class policy"))?;
            p.validate()?;
            if p.memory_mb > b.declared_as_mb {
                return Err(invalid(
                    "Captured class exceeds configured declared AS budget",
                ));
            }
        }
    }
    Ok(())
}
pub(super) fn eligible(state: &Snapshot, job: &ScheduledJob) -> bool {
    if admission(state, &job.queue, job.policy.as_ref()).is_err() {
        return false;
    }
    let q = &state.queues[&job.queue];
    [
        (Scope::Queue, job.queue.as_str()),
        (Scope::Subsystem, q.subsystem.as_str()),
    ]
    .into_iter()
    .all(|(scope, target)| {
        budget(state, scope, target).is_none_or(|b| {
            usage(state, scope, target).is_ok_and(|u| {
                u.unclassified == 0
                    && job.policy.as_ref().is_some_and(|p| {
                        u.declared_as_mb
                            .checked_add(p.memory_mb)
                            .is_some_and(|n| n <= b.declared_as_mb)
                    })
            })
        })
    })
}

#[cfg(test)]
mod tests {
    use super::super::tests::{context, fixture};
    use super::*;
    fn setup() -> (tempfile::TempDir, Scheduler) {
        let (root, mut s) = fixture(8);
        s.bind_catalog_subsystem("QBATCH", "sbs-id").unwrap();
        s.bind_catalog_queue(
            "QBATCH",
            QueueBinding {
                queue: "QBATCH".into(),
                queue_id: "queue-id".into(),
                subsystem: "QBATCH".into(),
                subsystem_id: "sbs-id".into(),
            },
        )
        .unwrap();
        (root, s)
    }
    fn policy(mb: u64) -> ExecutionPolicy {
        let r = DefinitionRef {
            spec: "QGPL/DEF".into(),
            id: "id".into(),
            digest: "a".repeat(64),
        };
        ExecutionPolicy {
            jobd: r.clone(),
            class: r,
            cpu_seconds: 1,
            memory_mb: mb,
            elapsed_seconds: 1,
            run_priority: None,
            aging_step: None,
            routing: None,
        }
    }
    fn submit(s: &mut Scheduler, mb: u64, priority: u8) -> u64 {
        s.submit_with_policy(
            "TEST",
            "QBATCH",
            "CALL PGM(QGPL/P)",
            context(),
            priority,
            Some(policy(mb)),
        )
        .unwrap()
    }
    fn limit(s: &mut Scheduler, scope: Scope, mb: u64) {
        s.set_resource_budget(scope, "QBATCH", Some(Budget { declared_as_mb: mb }))
            .unwrap();
    }
    #[test]
    fn starting_claims_reserve_atomically_and_terminal_failure_releases_capacity() {
        let (_r, mut s) = setup();
        limit(&mut s, Scope::Queue, 128);
        let a = submit(&mut s, 64, 10);
        let b = submit(&mut s, 64, 20);
        let c = submit(&mut s, 64, 30);
        assert_eq!(s.claim_next().unwrap().unwrap().number, a);
        assert_eq!(s.claim_next().unwrap().unwrap().number, b);
        assert!(s.claim_next().unwrap().is_none());
        assert_eq!(
            usage(s.snapshot().unwrap(), Scope::Queue, "QBATCH")
                .unwrap()
                .declared_as_mb,
            128
        );
        s.finish(a, JobResult::LaunchError("synthetic".into()))
            .unwrap();
        assert_eq!(s.claim_next().unwrap().unwrap().number, c);
    }
    #[test]
    fn subsystem_ceiling_spans_queues_and_recovery_retains_uncertain_reservations() {
        let (r, mut s) = setup();
        s.register_catalog_queue(
            QueueBinding {
                queue: "OTHER".into(),
                queue_id: "other-id".into(),
                subsystem: "QBATCH".into(),
                subsystem_id: "sbs-id".into(),
            },
            8,
        )
        .unwrap();
        s.configure_queue(
            "OTHER",
            JobQueue {
                subsystem: "QBATCH".into(),
                held: false,
                max_active: 8,
            },
        )
        .unwrap();
        limit(&mut s, Scope::Subsystem, 128);
        let a = submit(&mut s, 128, 10);
        let b = s
            .submit_with_policy(
                "TEST",
                "OTHER",
                "CALL PGM(QGPL/P)",
                context(),
                20,
                Some(policy(64)),
            )
            .unwrap();
        assert_eq!(s.claim_next().unwrap().unwrap().number, a);
        assert!(s.claim_next().unwrap().is_none());
        drop(s);
        let mut s = Scheduler::open(&r.path().join("scheduler")).unwrap();
        assert_eq!(
            usage(s.snapshot().unwrap(), Scope::Subsystem, "QBATCH")
                .unwrap()
                .declared_as_mb,
            128
        );
        assert!(s.claim_next().is_err());
        s.acknowledge_interrupted(a).unwrap();
        assert_eq!(s.claim_next().unwrap().unwrap().number, b);
    }
    #[test]
    fn invalid_reduction_unknown_cost_and_oversize_admission_do_not_write_or_allocate() {
        let (r, mut s) = setup();
        limit(&mut s, Scope::Queue, 128);
        let a = submit(&mut s, 128, 10);
        s.claim_next().unwrap();
        let file = r.path().join("scheduler/state.json");
        let before = fs::read(&file).unwrap();
        assert!(
            s.set_resource_budget(Scope::Queue, "QBATCH", Some(Budget { declared_as_mb: 64 }))
                .is_err()
        );
        assert!(
            s.submit("TEST", "QBATCH", "CALL PGM(QGPL/P)", context(), 50)
                .is_err()
        );
        assert!(
            s.submit_with_policy(
                "TEST",
                "QBATCH",
                "CALL PGM(QGPL/P)",
                context(),
                50,
                Some(policy(256))
            )
            .is_err()
        );
        assert_eq!(fs::read(&file).unwrap(), before);
        assert_eq!(s.snapshot().unwrap().next_number, a + 1);
        assert!(
            s.set_resource_budget(Scope::Queue, "QBATCH", Some(Budget { declared_as_mb: 1 }))
                .is_err()
        );
    }
    #[test]
    fn budget_change_blocks_old_pending_cost_without_refreshing_policy_or_unclassified_jobs() {
        let (_r, mut s) = setup();
        let old = submit(&mut s, 128, 10);
        let small = submit(&mut s, 64, 20);
        let unclassified = s
            .submit("TEST", "QBATCH", "CALL PGM(QGPL/P)", context(), 1)
            .unwrap();
        let original = s.snapshot().unwrap().jobs[&old].clone();
        limit(&mut s, Scope::Queue, 64);
        assert_eq!(s.claim_next().unwrap().unwrap().number, small);
        assert!(s.claim_next().unwrap().is_none());
        assert_eq!(s.snapshot().unwrap().jobs[&old], original);
        assert_eq!(s.snapshot().unwrap().jobs[&unclassified].policy, None);
        s.finish(small, JobResult::LaunchError("synthetic".into()))
            .unwrap();
        s.set_resource_budget(Scope::Queue, "QBATCH", None).unwrap();
        assert_eq!(s.claim_next().unwrap().unwrap().number, unclassified);
    }
    #[test]
    fn held_and_ending_attempts_keep_reservations_and_active_unknown_cost_denies_configuration() {
        let (_r, mut s) = setup();
        limit(&mut s, Scope::Queue, 64);
        let a = submit(&mut s, 64, 10);
        submit(&mut s, 64, 20);
        s.claim_next().unwrap();
        s.mark_started(a, ProcessIdentity::read(std::process::id()).unwrap())
            .unwrap();
        s.acknowledge_hold(a, true).unwrap();
        assert!(s.claim_next().unwrap().is_none());
        assert_eq!(
            usage(s.snapshot().unwrap(), Scope::Queue, "QBATCH")
                .unwrap()
                .declared_as_mb,
            64
        );
        s.mark_ending(a).unwrap();
        assert!(s.claim_next().unwrap().is_none());
        let (_r, mut unknown) = setup();
        unknown
            .submit("TEST", "QBATCH", "CALL PGM(QGPL/P)", context(), 1)
            .unwrap();
        unknown.claim_next().unwrap();
        assert!(
            unknown
                .set_resource_budget(Scope::Queue, "QBATCH", Some(Budget { declared_as_mb: 64 }))
                .is_err()
        );
    }
    #[test]
    fn schema_five_preserves_routing_and_old_tags_cannot_invent_budgets() {
        let (r, mut s) = setup();
        let n = submit(&mut s, 64, 10);
        let mut old = s.snapshot().unwrap().clone();
        old.version = 5;
        let binding = old.jobs[&n].binding.clone().unwrap();
        old.jobs
            .get_mut(&n)
            .unwrap()
            .policy
            .as_mut()
            .unwrap()
            .routing = Some(crate::scheduler::routing::RoutingAdmission {
            rule: DefinitionRef {
                spec: "QGPL/ROUTE".into(),
                id: "rtg-id".into(),
                digest: "b".repeat(64),
            },
            data: "DATA".into(),
            subsystem: binding.subsystem,
            subsystem_id: binding.subsystem_id,
        });
        drop(s);
        let path = r.path().join("scheduler/state.json");
        fs::write(&path, serde_json::to_vec(&old).unwrap()).unwrap();
        let recovered = Scheduler::open(&r.path().join("scheduler")).unwrap();
        old.version = VERSION;
        assert_eq!(recovered.snapshot().unwrap(), &old);
        drop(recovered);
        old.resources
            .queues
            .insert("QBATCH".into(), Budget { declared_as_mb: 64 });
        for version in 1..=5 {
            old.version = version;
            let bytes = serde_json::to_vec(&old).unwrap();
            fs::write(&path, &bytes).unwrap();
            assert!(Scheduler::open(&r.path().join("scheduler")).is_err());
            assert_eq!(fs::read(&path).unwrap(), bytes);
        }
    }
}
