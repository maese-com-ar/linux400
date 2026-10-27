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
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub profiles: BTreeMap<String, ProfileBudget>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProfileBudget {
    pub uid: u32,
    pub object_id: String,
    pub limit: Budget,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_active_jobs: Option<u32>,
}
/// Explicit update; legacy AS-only callers preserve the active-attempt ceiling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActiveLimitChange {
    Keep,
    Clear,
    Limit(u32),
}
impl Budgets {
    pub fn is_empty(&self) -> bool {
        self.queues.is_empty() && self.subsystems.is_empty() && self.profiles.is_empty()
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Queue,
    Subsystem,
    Profile,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    pub reserved_jobs: u64,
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
        Scope::Profile => {
            job.context.profile == target
                || state
                    .resources
                    .profiles
                    .get(target)
                    .is_some_and(|b| b.uid == job.context.uid)
        }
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
        total.reserved_jobs = total
            .reserved_jobs
            .checked_add(1)
            .ok_or_else(|| invalid("Resource active-attempt count overflow"))?;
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
        Scope::Profile => state.resources.profiles.get(target).map(|p| &p.limit),
    }
}
fn pinned(state: &Snapshot, scope: Scope, target: &str) -> bool {
    match scope {
        Scope::Queue => state.catalog_queues.contains_key(target),
        Scope::Subsystem => state.catalog_subsystems.contains_key(target),
        Scope::Profile => state.resources.profiles.contains_key(target),
    }
}
pub(super) fn validate(state: &Snapshot) -> io::Result<()> {
    if state.resources.profiles.len() > 128 {
        return Err(invalid("Profile budget capacity exceeded"));
    }
    let mut uids = BTreeSet::new();
    let mut ids = BTreeSet::new();
    for (profile, binding) in &state.resources.profiles {
        name(profile)?;
        catalog_id(&binding.object_id)?;
        binding.limit.validate()?;
        if binding
            .max_active_jobs
            .is_some_and(|n| !(1..=1024).contains(&n))
        {
            return Err(invalid("Profile MAXACTIVE must be 1..1024"));
        }
        if profile != &profile.to_ascii_uppercase()
            || !uids.insert(binding.uid)
            || !ids.insert(&binding.object_id)
            || state
                .catalog_subsystems
                .values()
                .chain(state.catalog_queues.values().map(|b| &b.queue_id))
                .any(|id| id == &binding.object_id)
        {
            return Err(invalid("Ambiguous profile resource identity"));
        }
        for job in state.jobs.values().filter(|j| {
            (reserved(j) || matches!(j.state, JobState::Queued | JobState::Held))
                && contains(state, Scope::Profile, profile, j)
        }) {
            if job.context.uid != binding.uid || job.context.profile != *profile {
                return Err(invalid(
                    "Captured job profile differs from resource UID binding",
                ));
            }
        }
        let used = usage(state, Scope::Profile, profile)?;
        if used.unclassified != 0
            || used.declared_as_mb > binding.limit.declared_as_mb
            || binding
                .max_active_jobs
                .is_some_and(|n| used.reserved_jobs > u64::from(n))
        {
            return Err(invalid(
                "Profile budget cannot cover reserved or uncertain attempts",
            ));
        }
    }
    for (scope, map) in [
        (Scope::Queue, &state.resources.queues),
        (Scope::Subsystem, &state.resources.subsystems),
    ] {
        for (target, b) in map {
            registry::compatible_name(target)?;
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
    match scope {
        Scope::Profile => name(target)?,
        Scope::Queue | Scope::Subsystem => registry::validate_key(state, target)?,
    }
    if !pinned(state, scope, target) {
        return Err(invalid("Resource target must be pinned"));
    }
    let map = match scope {
        Scope::Queue => &mut state.resources.queues,
        Scope::Subsystem => &mut state.resources.subsystems,
        Scope::Profile => {
            if let Some(limit) = limit {
                limit.validate()?;
                state.resources.profiles.get_mut(target).unwrap().limit = limit;
            } else {
                state.resources.profiles.remove(target);
            }
            return validate(state);
        }
    };
    if let Some(limit) = limit {
        limit.validate()?;
        map.insert(target.into(), limit);
    } else {
        map.remove(target);
    }
    validate(state)
}
pub(super) fn set_profile(
    state: &mut Snapshot,
    profile: &str,
    object_id: &str,
    uid: u32,
    limit: Option<Budget>,
) -> io::Result<()> {
    set_profile_with_active_limit(
        state,
        profile,
        object_id,
        uid,
        limit,
        ActiveLimitChange::Keep,
    )
}
pub(super) fn set_profile_with_active_limit(
    state: &mut Snapshot,
    profile: &str,
    object_id: &str,
    uid: u32,
    limit: Option<Budget>,
    active: ActiveLimitChange,
) -> io::Result<()> {
    name(profile)?;
    catalog_id(object_id)?;
    if state
        .resources
        .profiles
        .get(profile)
        .is_some_and(|b| b.uid != uid || b.object_id != object_id)
    {
        return Err(invalid(
            "Profile budget identity changed; no replacement adoption",
        ));
    }
    let previous = state
        .resources
        .profiles
        .get(profile)
        .and_then(|b| b.max_active_jobs);
    let max_active_jobs = match active {
        ActiveLimitChange::Keep => previous,
        ActiveLimitChange::Clear => None,
        ActiveLimitChange::Limit(n) if (1..=1024).contains(&n) => Some(n),
        ActiveLimitChange::Limit(_) => return Err(invalid("Profile MAXACTIVE must be 1..1024")),
    };
    if limit.is_none() && active != ActiveLimitChange::Keep {
        return Err(invalid(
            "ASMB(*NONE) requires MAXACTIVE(*KEEP); remove the whole budget explicitly",
        ));
    }
    if let Some(limit) = limit {
        limit.validate()?;
        state.resources.profiles.insert(
            profile.into(),
            ProfileBudget {
                uid,
                object_id: object_id.into(),
                limit,
                max_active_jobs,
            },
        );
    } else {
        state.resources.profiles.remove(profile);
    }
    validate(state)
}
pub(super) fn admission(
    state: &Snapshot,
    queue: &str,
    context: &JobContext,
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
    for (profile, binding) in &state.resources.profiles {
        if profile == &context.profile || binding.uid == context.uid {
            if profile != &context.profile || binding.uid != context.uid {
                return Err(invalid("Profile resource UID/name binding differs"));
            }
            let p =
                policy.ok_or_else(|| invalid("Profile budget requires captured class policy"))?;
            p.validate()?;
            if p.memory_mb > binding.limit.declared_as_mb {
                return Err(invalid("Captured class exceeds profile declared AS budget"));
            }
        }
    }
    Ok(())
}
pub(super) fn eligible(state: &Snapshot, job: &ScheduledJob) -> bool {
    if admission(state, &job.queue, &job.context, job.policy.as_ref()).is_err() {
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
    }) && state
        .resources
        .profiles
        .iter()
        .filter(|(profile, b)| *profile == &job.context.profile || b.uid == job.context.uid)
        .all(|(profile, b)| {
            usage(state, Scope::Profile, profile).is_ok_and(|u| {
                u.unclassified == 0
                    && b.max_active_jobs
                        .is_none_or(|n| u.reserved_jobs < u64::from(n))
                    && job.policy.as_ref().is_some_and(|p| {
                        u.declared_as_mb
                            .checked_add(p.memory_mb)
                            .is_some_and(|n| n <= b.limit.declared_as_mb)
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
    fn profile_limit(s: &mut Scheduler, mb: u64) {
        s.set_profile_resource_budget(
            "TEST",
            "profile-id",
            context().uid,
            Some(Budget { declared_as_mb: mb }),
        )
        .unwrap();
    }
    fn second_subsystem(s: &mut Scheduler) {
        s.register_catalog_subsystem("OTHERSBS", "other-sbs-id", 8)
            .unwrap();
        s.register_catalog_queue(
            QueueBinding {
                queue: "OTHER".into(),
                queue_id: "other-q-id".into(),
                subsystem: "OTHERSBS".into(),
                subsystem_id: "other-sbs-id".into(),
            },
            8,
        )
        .unwrap();
        s.configure_subsystem(
            "OTHERSBS",
            Subsystem {
                active: true,
                max_active: 8,
            },
        )
        .unwrap();
        s.configure_queue(
            "OTHER",
            JobQueue {
                subsystem: "OTHERSBS".into(),
                held: false,
                max_active: 8,
            },
        )
        .unwrap();
    }
    fn active_limit(s: &mut Scheduler, n: ActiveLimitChange) -> io::Result<()> {
        s.set_profile_resource_budget_with_active_limit(
            "TEST",
            "profile-id",
            context().uid,
            Some(Budget {
                declared_as_mb: 512,
            }),
            n,
        )
    }
    #[test]
    fn readiness_composes_profile_capacity_and_uncertainty_without_adopting_a_claim() {
        let (r, mut s) = setup();
        active_limit(&mut s, ActiveLimitChange::Limit(1)).unwrap();
        let first = submit(&mut s, 64, 1);
        let next = submit(&mut s, 64, 2);
        assert!(s.claim_work_pending_at(0).unwrap());
        assert_eq!(s.claim_next_at(0).unwrap().unwrap().number, first);
        let path = r.path().join("scheduler/state.json");
        let before = fs::read(&path).unwrap();
        assert!(!s.claim_work_pending_at(0).unwrap());
        assert!(s.claim_work_pending_at(-1).is_err());
        assert_eq!(fs::read(&path).unwrap(), before);
        s.interrupt(first).unwrap();
        assert!(!s.claim_work_pending_at(0).unwrap());
        assert_eq!(
            usage(s.snapshot().unwrap(), Scope::Profile, "TEST")
                .unwrap()
                .reserved_jobs,
            1
        );
        s.acknowledge_interrupted(first).unwrap();
        assert!(s.claim_work_pending_at(0).unwrap());
        assert_eq!(s.claim_next_at(0).unwrap().unwrap().number, next);
    }
    #[test]
    fn active_profile_count_spans_queues_when_as_has_spare_capacity_and_isolates_other_uid() {
        let (_r, mut s) = setup();
        second_subsystem(&mut s);
        active_limit(&mut s, ActiveLimitChange::Limit(1)).unwrap();
        let a = submit(&mut s, 64, 1);
        let b = s
            .submit_with_policy(
                "B",
                "OTHER",
                "CALL PGM(QGPL/P)",
                context(),
                2,
                Some(policy(64)),
            )
            .unwrap();
        let mut other = context();
        other.uid += 1;
        other.profile = "SECOND".into();
        let c = s
            .submit_with_policy("C", "OTHER", "CALL PGM(QGPL/P)", other, 3, Some(policy(64)))
            .unwrap();
        assert_eq!(s.claim_next().unwrap().unwrap().number, a);
        assert_eq!(s.claim_next().unwrap().unwrap().number, c);
        assert!(s.claim_next().unwrap().is_none());
        let used = usage(s.snapshot().unwrap(), Scope::Profile, "TEST").unwrap();
        assert_eq!((used.reserved_jobs, used.declared_as_mb), (1, 64));
        assert_eq!(s.snapshot().unwrap().jobs[&b].state, JobState::Queued);
        s.finish(a, JobResult::LaunchError("synthetic terminal".into()))
            .unwrap();
        assert_eq!(s.claim_next().unwrap().unwrap().number, b);
    }
    #[test]
    fn active_limit_keep_clear_reduction_and_invalid_changes_are_atomic() {
        let (r, mut s) = setup();
        active_limit(&mut s, ActiveLimitChange::Limit(2)).unwrap();
        let a = submit(&mut s, 64, 1);
        let b = submit(&mut s, 64, 2);
        let c = submit(&mut s, 64, 3);
        assert_eq!(s.claim_next().unwrap().unwrap().number, a);
        assert_eq!(s.claim_next().unwrap().unwrap().number, b);
        let path = r.path().join("scheduler/state.json");
        let bytes = fs::read(&path).unwrap();
        for n in [0, 1, 1025] {
            assert!(active_limit(&mut s, ActiveLimitChange::Limit(n)).is_err());
            assert_eq!(fs::read(&path).unwrap(), bytes);
        }
        assert!(
            s.set_profile_resource_budget_with_active_limit(
                "TEST",
                "profile-id",
                context().uid,
                None,
                ActiveLimitChange::Clear
            )
            .is_err()
        );
        assert_eq!(fs::read(&path).unwrap(), bytes);
        s.set_profile_resource_budget(
            "TEST",
            "profile-id",
            context().uid,
            Some(Budget {
                declared_as_mb: 256,
            }),
        )
        .unwrap();
        assert_eq!(
            s.snapshot().unwrap().resources.profiles["TEST"].max_active_jobs,
            Some(2)
        );
        assert!(s.claim_next().unwrap().is_none());
        active_limit(&mut s, ActiveLimitChange::Clear).unwrap();
        assert_eq!(s.claim_next().unwrap().unwrap().number, c);
    }
    #[test]
    fn active_count_retains_running_held_ending_and_uncertain_reservations_until_ack() {
        let (_r, mut s) = setup();
        active_limit(&mut s, ActiveLimitChange::Limit(1)).unwrap();
        let a = submit(&mut s, 64, 1);
        let _b = submit(&mut s, 64, 2);
        s.claim_next().unwrap();
        // Synthetic process identity; no process or host PID is inspected/signaled.
        s.mark_started(
            a,
            ProcessIdentity {
                pid: 42,
                start_ticks: 123,
                boot_id: "synthetic-boot".into(),
            },
        )
        .unwrap();
        s.acknowledge_hold(a, true).unwrap();
        for ending in [false, true] {
            if ending {
                s.mark_ending(a).unwrap();
            }
            assert_eq!(
                usage(s.snapshot().unwrap(), Scope::Profile, "TEST")
                    .unwrap()
                    .reserved_jobs,
                1
            );
            assert!(s.claim_next().unwrap().is_none());
        }
        s.interrupt(a).unwrap();
        assert_eq!(
            usage(s.snapshot().unwrap(), Scope::Profile, "TEST")
                .unwrap()
                .reserved_jobs,
            1
        );
        assert!(s.claim_next().is_err());
        s.acknowledge_interrupted(a).unwrap();
        assert_eq!(
            usage(s.snapshot().unwrap(), Scope::Profile, "TEST")
                .unwrap()
                .reserved_jobs,
            0
        );
        assert!(s.claim_next().unwrap().is_some());
    }
    #[test]
    fn schema_fifteen_profile_budget_migrates_without_count_and_old_tags_reject_new_count() {
        let (r, mut s) = setup();
        profile_limit(&mut s, 128);
        let mut snapshot = s.snapshot().unwrap().clone();
        drop(s);
        snapshot.version = 15;
        let path = r.path().join("scheduler/state.json");
        fs::write(&path, serde_json::to_vec(&snapshot).unwrap()).unwrap();
        let mut s = Scheduler::open(&r.path().join("scheduler")).unwrap();
        assert_eq!(s.snapshot().unwrap().version, 16);
        assert_eq!(
            s.snapshot().unwrap().resources.profiles,
            snapshot.resources.profiles
        );
        active_limit(&mut s, ActiveLimitChange::Limit(1)).unwrap();
        let n = submit(&mut s, 64, 1);
        s.claim_next().unwrap();
        let mut snapshot = s.snapshot().unwrap().clone();
        drop(s);
        snapshot.version = 15;
        let bytes = serde_json::to_vec(&snapshot).unwrap();
        fs::write(&path, &bytes).unwrap();
        assert!(Scheduler::open(&r.path().join("scheduler")).is_err());
        assert_eq!(fs::read(&path).unwrap(), bytes);
        snapshot.version = 16;
        fs::write(&path, serde_json::to_vec(&snapshot).unwrap()).unwrap();
        let s = Scheduler::open(&r.path().join("scheduler")).unwrap();
        assert_eq!(s.snapshot().unwrap().jobs[&n].state, JobState::Interrupted);
        assert_eq!(
            usage(s.snapshot().unwrap(), Scope::Profile, "TEST")
                .unwrap()
                .reserved_jobs,
            1
        );
        assert_eq!(
            s.snapshot().unwrap().resources.profiles["TEST"].max_active_jobs,
            Some(1)
        );
    }
    #[test]
    fn profile_ceiling_spans_queues_and_subsystems_without_charging_other_uid() {
        let (_r, mut s) = setup();
        second_subsystem(&mut s);
        profile_limit(&mut s, 128);
        let a = submit(&mut s, 128, 1);
        let b = s
            .submit_with_policy(
                "B",
                "OTHER",
                "CALL PGM(QGPL/P)",
                context(),
                2,
                Some(policy(64)),
            )
            .unwrap();
        let mut other = context();
        other.uid += 1;
        other.profile = "SECOND".into();
        let c = s
            .submit_with_policy("C", "OTHER", "CALL PGM(QGPL/P)", other, 3, Some(policy(64)))
            .unwrap();
        assert_eq!(s.claim_next().unwrap().unwrap().number, a);
        assert_eq!(s.claim_next().unwrap().unwrap().number, c);
        assert!(s.claim_next().unwrap().is_none());
        assert_eq!(
            usage(s.snapshot().unwrap(), Scope::Profile, "TEST")
                .unwrap()
                .declared_as_mb,
            128
        );
        assert_eq!(s.snapshot().unwrap().jobs[&b].state, JobState::Queued);
        s.finish(a, JobResult::LaunchError("synthetic terminal".into()))
            .unwrap();
        assert_eq!(s.claim_next().unwrap().unwrap().number, b);
    }
    #[test]
    fn profile_reductions_aliases_and_unknown_cost_admission_preserve_bytes_and_sequence() {
        let (r, mut s) = setup();
        profile_limit(&mut s, 128);
        let a = submit(&mut s, 128, 1);
        s.claim_next().unwrap();
        let path = r.path().join("scheduler/state.json");
        let bytes = fs::read(&path).unwrap();
        for (profile, id, uid, mb) in [
            ("TEST", "profile-id", context().uid, 64),
            ("TEST", "replacement", context().uid, 128),
            ("ALIAS", "other-id", context().uid, 128),
            ("SECOND", "profile-id", context().uid + 1, 128),
            ("TEST", "profile-id", context().uid + 1, 128),
        ] {
            assert!(
                s.set_profile_resource_budget(
                    profile,
                    id,
                    uid,
                    Some(Budget { declared_as_mb: mb })
                )
                .is_err()
            );
            assert_eq!(fs::read(&path).unwrap(), bytes);
        }
        assert!(
            s.submit("NOCLASS", "QBATCH", "CALL PGM(QGPL/P)", context(), 2)
                .is_err()
        );
        assert!(
            s.submit_with_policy(
                "BIG",
                "QBATCH",
                "CALL PGM(QGPL/P)",
                context(),
                2,
                Some(policy(256))
            )
            .is_err()
        );
        let mut mismatch = context();
        mismatch.profile = "ALIAS".into();
        assert!(
            s.submit_with_policy(
                "ALIAS",
                "QBATCH",
                "CALL PGM(QGPL/P)",
                mismatch,
                2,
                Some(policy(64))
            )
            .is_err()
        );
        let mut mismatch = context();
        mismatch.uid += 1;
        assert!(
            s.submit_with_policy(
                "UID",
                "QBATCH",
                "CALL PGM(QGPL/P)",
                mismatch,
                2,
                Some(policy(64))
            )
            .is_err()
        );
        assert_eq!(s.snapshot().unwrap().next_number, a + 1);
        assert_eq!(fs::read(path).unwrap(), bytes);
    }
    #[test]
    fn profile_interrupted_reservation_survives_reopen_until_reviewed_acknowledgement() {
        let (r, mut s) = setup();
        second_subsystem(&mut s);
        profile_limit(&mut s, 64);
        let a = submit(&mut s, 64, 1);
        let b = s
            .submit_with_policy(
                "NEXT",
                "OTHER",
                "CALL PGM(QGPL/P)",
                context(),
                2,
                Some(policy(64)),
            )
            .unwrap();
        s.claim_next().unwrap();
        drop(s);
        let mut s = Scheduler::open(&r.path().join("scheduler")).unwrap();
        assert_eq!(
            usage(s.snapshot().unwrap(), Scope::Profile, "TEST")
                .unwrap()
                .declared_as_mb,
            64
        );
        assert!(s.claim_next().is_err());
        assert!(
            s.set_profile_resource_budget(
                "TEST",
                "other-id",
                context().uid,
                Some(Budget { declared_as_mb: 64 })
            )
            .is_err()
        );
        s.acknowledge_interrupted(a).unwrap();
        assert_eq!(
            usage(s.snapshot().unwrap(), Scope::Profile, "TEST")
                .unwrap()
                .declared_as_mb,
            0
        );
        assert_eq!(s.claim_next().unwrap().unwrap().number, b);
    }
    #[test]
    fn new_profile_policy_blocks_old_pending_cost_without_refreshing_it_and_composes_with_queue_cap()
     {
        let (_r, mut s) = setup();
        let old = submit(&mut s, 256, 1);
        let small = submit(&mut s, 64, 2);
        let original = s.snapshot().unwrap().jobs[&old].clone();
        profile_limit(&mut s, 128);
        limit(&mut s, Scope::Queue, 64);
        assert_eq!(s.claim_next().unwrap().unwrap().number, small);
        assert!(s.claim_next().unwrap().is_none());
        assert_eq!(s.snapshot().unwrap().jobs[&old], original);
        s.finish(small, JobResult::LaunchError("synthetic".into()))
            .unwrap();
        s.set_profile_resource_budget("TEST", "profile-id", context().uid, None)
            .unwrap();
        assert!(s.claim_next().unwrap().is_none());
        s.set_resource_budget(Scope::Queue, "QBATCH", None).unwrap();
        assert_eq!(s.claim_next().unwrap().unwrap().number, old);
    }
    #[test]
    fn schema_fourteen_migrates_without_profile_state_but_old_tags_cannot_invent_it() {
        let (r, mut s) = setup();
        let n = submit(&mut s, 64, 1);
        profile_limit(&mut s, 128);
        let mut snapshot = s.snapshot().unwrap().clone();
        drop(s);
        let path = r.path().join("scheduler/state.json");
        for version in 1..15 {
            snapshot.version = version;
            let bytes = serde_json::to_vec(&snapshot).unwrap();
            fs::write(&path, &bytes).unwrap();
            assert!(Scheduler::open(&r.path().join("scheduler")).is_err());
            assert_eq!(fs::read(&path).unwrap(), bytes);
        }
        snapshot.version = 14;
        snapshot.resources.profiles.clear();
        fs::write(&path, serde_json::to_vec(&snapshot).unwrap()).unwrap();
        let mut migrated = Scheduler::open(&r.path().join("scheduler")).unwrap();
        assert_eq!(migrated.snapshot().unwrap().version, 16);
        assert_eq!(migrated.snapshot().unwrap().jobs[&n], snapshot.jobs[&n]);
        assert!(migrated.snapshot().unwrap().resources.profiles.is_empty());
        profile_limit(&mut migrated, 64);
        assert_eq!(migrated.claim_next().unwrap().unwrap().number, n);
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
