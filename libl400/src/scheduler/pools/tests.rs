use super::*;
use crate::scheduler::{
    JobResult, JobState,
    tests::{context, fixture, submit},
};

fn policy(cpu: u64, mb: u64, tasks: u64) -> PoolPolicy {
    PoolPolicy {
        limits: crate::cgroup::limits::Limits {
            cpu_quota_us: cpu,
            cpu_period_us: 100000,
            memory_max_bytes: mb * 1024 * 1024,
            pids_max: tasks,
        },
        cpu_weight: 100,
        io_weight: 100,
        memory_high_bytes: mb * 1024 * 1024 / 2,
    }
}
fn manager() -> (
    tempfile::TempDir,
    PoolManager<FixtureBackend>,
    FixtureBackend,
    QueueBinding,
) {
    let (root, mut scheduler) = fixture(4);
    scheduler
        .bind_catalog_subsystem("QBATCH", "sbs-id")
        .unwrap();
    let binding = QueueBinding {
        queue: "QBATCH".into(),
        queue_id: "queue-id".into(),
        subsystem: "QBATCH".into(),
        subsystem_id: "sbs-id".into(),
    };
    scheduler
        .bind_catalog_queue("QBATCH", binding.clone())
        .unwrap();
    let backend = FixtureBackend::default();
    let observer = backend.clone();
    (
        root,
        PoolManager::new(scheduler, backend).unwrap(),
        observer,
        binding,
    )
}
fn tree(manager: &mut PoolManager<FixtureBackend>) -> (PoolRef, PoolRef, PoolRef, PoolRef) {
    let root = manager
        .create_pool("SYSTEM", None, policy(100000, 512, 64))
        .unwrap();
    let group = manager
        .create_pool("WORK", Some(&root), policy(100000, 256, 32))
        .unwrap();
    let a = manager
        .create_pool("A", Some(&group), policy(50000, 128, 16))
        .unwrap();
    let b = manager
        .create_pool("B", Some(&group), policy(50000, 128, 16))
        .unwrap();
    (root, group, a, b)
}

#[test]
fn nested_capacity_counts_direct_child_caps_once_and_jobs_separately_from_tasks() {
    let (dir, mut manager, _, binding) = manager();
    let (root, group, a, _) = tree(&mut manager);
    let before = std::fs::read(dir.path().join("scheduler/state.json")).unwrap();
    let state = manager.snapshot().unwrap();
    let r = state.capacity(&root).unwrap();
    assert_eq!(
        r.allocated_to_children,
        Capacity {
            cpu_quota_us: 100000,
            memory_max_bytes: 256 * 1024 * 1024,
            task_cap: 32
        }
    );
    assert_eq!(
        r.unallocated,
        Capacity {
            cpu_quota_us: 0,
            memory_max_bytes: 256 * 1024 * 1024,
            task_cap: 32
        }
    );
    assert_eq!(
        state.capacity(&group).unwrap().unallocated,
        Capacity::default()
    );
    assert_eq!(
        std::fs::read(dir.path().join("scheduler/state.json")).unwrap(),
        before
    );
    manager.route_queue(&binding, &a).unwrap();
    let number = submit(manager.scheduler_mut(), 50);
    assert_eq!(
        manager
            .scheduler_mut()
            .claim_next_at(0)
            .unwrap()
            .unwrap()
            .number,
        number
    );
    manager.attach_claim(number).unwrap();
    let report = manager.snapshot().unwrap().capacity(&root).unwrap();
    assert_eq!(report.member_jobs, 1);
    assert_eq!(report.allocated_to_children, r.allocated_to_children);
    assert_eq!(
        manager
            .snapshot()
            .unwrap()
            .capacity(&a)
            .unwrap()
            .configured
            .task_cap,
        16
    );
}

#[test]
fn overallocated_cpu_memory_or_tasks_reject_whole_edit_and_scheduler_stays_unchanged() {
    let (dir, mut manager, backend, _) = manager();
    let (root, group, a, _) = tree(&mut manager);
    let before = backend.load().unwrap();
    let saved = std::fs::read(dir.path().join("scheduler/state.json")).unwrap();
    for candidate in [
        policy(50001, 128, 16),
        policy(50000, 129, 16),
        policy(50000, 128, 17),
    ] {
        assert!(manager.resize_pool(&a, candidate).is_err());
        assert_eq!(backend.load().unwrap(), before);
    }
    for (target, candidate) in [
        (&root, policy(99999, 512, 64)),
        (&group, policy(100000, 255, 32)),
    ] {
        assert!(manager.resize_pool(target, candidate).is_err());
        assert_eq!(backend.load().unwrap(), before);
    }
    assert!(
        manager
            .create_pool("EXCESS", Some(&group), policy(1000, 16, 2))
            .is_err()
    );
    assert_eq!(backend.load().unwrap(), before);
    assert_eq!(
        std::fs::read(dir.path().join("scheduler/state.json")).unwrap(),
        saved
    );
}

#[test]
fn real_scheduler_claim_routes_to_leaf_and_known_no_process_failure_releases_only_membership() {
    let (dir, mut manager, _, binding) = manager();
    let (_, _, a, _) = tree(&mut manager);
    manager.route_queue(&binding, &a).unwrap();
    let first = submit(manager.scheduler_mut(), 50);
    let second = submit(manager.scheduler_mut(), 50);
    for id in [first, second] {
        assert_eq!(
            manager
                .scheduler_mut()
                .claim_next_at(0)
                .unwrap()
                .unwrap()
                .number,
            id
        );
        let saved = std::fs::read(dir.path().join("scheduler/state.json")).unwrap();
        let membership = manager.attach_claim(id).unwrap();
        assert_eq!(membership.job_number, id);
        assert_eq!(membership.binding, binding);
        assert_eq!(membership.context, context());
        assert_eq!(membership.pool, a);
        assert_eq!(
            std::fs::read(dir.path().join("scheduler/state.json")).unwrap(),
            saved
        );
        assert!(
            manager.scheduler().snapshot().unwrap().jobs[&id]
                .process
                .is_none()
        );
    }
    assert_eq!(manager.snapshot().unwrap().memberships().len(), 2);
    manager
        .scheduler_mut()
        .finish(
            first,
            JobResult::LaunchError("synthetic fixture: executor not invoked".into()),
        )
        .unwrap();
    let before = manager.scheduler().snapshot().unwrap().clone();
    let saved = std::fs::read(dir.path().join("scheduler/state.json")).unwrap();
    manager.release_launch_failure(first).unwrap();
    assert_eq!(manager.scheduler().snapshot().unwrap(), &before);
    assert_eq!(
        std::fs::read(dir.path().join("scheduler/state.json")).unwrap(),
        saved
    );
    assert!(
        !manager
            .snapshot()
            .unwrap()
            .memberships()
            .contains_key(&first)
    );
    assert!(
        manager
            .snapshot()
            .unwrap()
            .memberships()
            .contains_key(&second)
    );
    assert_eq!(before.jobs[&first].state, JobState::Failed);
}

#[test]
fn routed_or_occupied_leaf_cannot_become_internal_and_subtree_must_drain_before_resize() {
    let (_dir, mut manager, backend, binding) = manager();
    let (root, group, a, b) = tree(&mut manager);
    manager.route_queue(&binding, &a).unwrap();
    assert!(
        manager
            .create_pool("CHILD", Some(&a), policy(1000, 16, 2))
            .is_err()
    );
    assert!(manager.route_queue(&binding, &root).is_err());
    assert!(manager.route_queue(&binding, &group).is_err());
    let n = submit(manager.scheduler_mut(), 50);
    manager.scheduler_mut().claim_next_at(0).unwrap();
    manager.attach_claim(n).unwrap();
    let before = backend.load().unwrap();
    let route = before.routes()["QBATCH"].clone();
    assert!(manager.route_queue(&binding, &b).is_err());
    assert!(manager.unroute_queue(&route).is_err());
    assert!(manager.remove_pool(&a).is_err());
    assert!(
        manager
            .resize_pool(&root, policy(200000, 1024, 128))
            .is_err()
    );
    assert_eq!(backend.load().unwrap(), before);
    manager
        .scheduler_mut()
        .finish(n, JobResult::LaunchError("fixture no worker".into()))
        .unwrap();
    manager.release_launch_failure(n).unwrap();
    manager.unroute_queue(&route).unwrap();
    manager.remove_pool(&a).unwrap();
    manager
        .resize_pool(&root, policy(200000, 1024, 128))
        .unwrap();
    assert!(!manager.snapshot().unwrap().pools().contains_key("A"));
}

#[test]
fn pending_held_missing_unrouted_or_duplicate_claims_never_mutate_fixture_state() {
    let (_dir, mut manager, backend, binding) = manager();
    let (_, _, a, _) = tree(&mut manager);
    let n = submit(manager.scheduler_mut(), 50);
    let before = backend.load().unwrap();
    assert!(manager.attach_claim(n).is_err());
    manager.scheduler_mut().hold_pending(n, true).unwrap();
    assert!(manager.attach_claim(n).is_err());
    assert!(manager.attach_claim(999).is_err());
    assert_eq!(backend.load().unwrap(), before);
    manager.scheduler_mut().hold_pending(n, false).unwrap();
    manager.scheduler_mut().claim_next_at(0).unwrap();
    assert!(manager.attach_claim(n).is_err());
    assert_eq!(backend.load().unwrap(), before);
    manager.route_queue(&binding, &a).unwrap();
    manager.attach_claim(n).unwrap();
    let before = backend.load().unwrap();
    assert!(manager.attach_claim(n).is_err());
    assert!(manager.release_launch_failure(n).is_err());
    assert_eq!(backend.load().unwrap(), before);
}

#[test]
fn stale_queue_subsystem_pool_and_route_reviews_never_adopt_replacements() {
    let (_dir, mut manager, backend, binding) = manager();
    let (_, _, a, b) = tree(&mut manager);
    for index in 0..3 {
        let mut wrong = binding.clone();
        match index {
            0 => wrong.queue_id = "other-q".into(),
            1 => wrong.subsystem_id = "other-sbs".into(),
            _ => wrong.subsystem = "OTHER".into(),
        }
        let before = backend.load().unwrap();
        assert!(manager.route_queue(&wrong, &a).is_err());
        assert_eq!(backend.load().unwrap(), before);
    }
    manager.route_queue(&binding, &a).unwrap();
    let old = manager.snapshot().unwrap().routes()["QBATCH"].clone();
    manager.route_queue(&binding, &b).unwrap();
    let before = backend.load().unwrap();
    assert!(manager.unroute_queue(&old).is_err());
    assert_eq!(backend.load().unwrap(), before);
    manager.remove_pool(&a).unwrap();
    let replacement = manager
        .create_pool(
            "A",
            Some(&manager.snapshot().unwrap().pools()["WORK"].identity.clone()),
            policy(50000, 128, 16),
        )
        .unwrap();
    assert_ne!(replacement, a);
    assert!(replacement.generation > a.generation);
    let before = backend.load().unwrap();
    assert!(manager.route_queue(&binding, &a).is_err());
    assert!(manager.resize_pool(&a, policy(50000, 128, 16)).is_err());
    assert_eq!(backend.load().unwrap(), before);
}

#[test]
fn backend_domain_binding_rejects_another_scheduler_without_reopening_or_changing_it() {
    let (_dir, manager, backend, _) = manager();
    let before = backend.load().unwrap();
    let (other_dir, other) = fixture(2);
    let saved = std::fs::read(other_dir.path().join("scheduler/state.json")).unwrap();
    assert!(PoolManager::new(other, backend.clone()).is_err());
    assert_eq!(backend.load().unwrap(), before);
    assert_eq!(
        std::fs::read(other_dir.path().join("scheduler/state.json")).unwrap(),
        saved
    );
    let (scheduler, backend) = manager.into_parts();
    let again = PoolManager::new(scheduler, backend).unwrap();
    assert_eq!(again.snapshot().unwrap(), before);
}

#[test]
fn atomic_fixture_compare_exchange_and_cycle_checks_reject_without_partial_edits() {
    let (_dir, mut manager, mut backend, _) = manager();
    let (root, group, a, _) = tree(&mut manager);
    let old = backend.load().unwrap();
    manager
        .resize_pool(&root, policy(200000, 1024, 128))
        .unwrap();
    let current = backend.load().unwrap();
    let mut stale = old.clone();
    stale.revision += 1;
    assert_eq!(
        backend
            .compare_exchange(old.revision(), stale)
            .unwrap_err()
            .kind(),
        io::ErrorKind::WouldBlock
    );
    assert_eq!(backend.load().unwrap(), current);
    let mut cycle = current.clone();
    cycle.revision += 1;
    cycle.pools.get_mut(&group.name).unwrap().parent = Some(a.clone());
    assert!(backend.compare_exchange(current.revision(), cycle).is_err());
    assert_eq!(backend.load().unwrap(), current);
    let mut second_root = current.clone();
    second_root.revision += 1;
    second_root.pools.get_mut(&a.name).unwrap().parent = None;
    assert!(
        backend
            .compare_exchange(current.revision(), second_root)
            .is_err()
    );
    assert_eq!(backend.load().unwrap(), current);
}

struct RefusingBackend {
    inner: FixtureBackend,
    commits: usize,
}

#[test]
fn maximum_hierarchy_depth_and_pool_count_are_bounded_without_recursive_walks() {
    let (_dir, mut manager, backend, _) = manager();
    let mut parent = manager
        .create_pool("ROOT", None, policy(1000, 16, 2))
        .unwrap();
    for index in 1..128 {
        parent = manager
            .create_pool(&format!("P{index}"), Some(&parent), policy(1000, 16, 2))
            .unwrap();
    }
    let before = backend.load().unwrap();
    assert_eq!(before.pools().len(), 128);
    assert!(
        manager
            .create_pool("TOO_MANY", Some(&parent), policy(1000, 16, 2))
            .is_err()
    );
    assert_eq!(backend.load().unwrap(), before);
}

struct SnapshotBackend {
    state: State,
    commits: usize,
}
impl Backend for SnapshotBackend {
    fn load(&self) -> io::Result<State> {
        Ok(self.state.clone())
    }
    fn compare_exchange(&mut self, _: u64, _: State) -> io::Result<()> {
        self.commits += 1;
        Err(io::Error::other("unexpected commit"))
    }
}
#[test]
fn exhausted_revision_never_wraps_or_calls_the_configuration_backend() {
    let (_dir, mut manager, backend, _) = manager();
    let (root, _, _, _) = tree(&mut manager);
    let mut state = backend.load().unwrap();
    state.revision = u64::MAX;
    let (scheduler, _) = manager.into_parts();
    let mut manager = PoolManager::new(
        scheduler,
        SnapshotBackend {
            state: state.clone(),
            commits: 0,
        },
    )
    .unwrap();
    assert!(
        manager
            .resize_pool(&root, policy(200000, 1024, 128))
            .is_err()
    );
    assert_eq!(manager.snapshot().unwrap(), state);
    let (_, backend) = manager.into_parts();
    assert_eq!(backend.commits, 0);
}
impl Backend for RefusingBackend {
    fn load(&self) -> io::Result<State> {
        self.inner.load()
    }
    fn compare_exchange(&mut self, _: u64, _: State) -> io::Result<()> {
        self.commits += 1;
        Err(io::Error::other("synthetic precommit failure; no mutation"))
    }
}
#[test]
fn backend_precommit_error_is_not_retried_and_preserves_membership_and_scheduler() {
    let (dir, mut manager, backend, binding) = manager();
    let (_, _, a, _) = tree(&mut manager);
    manager.route_queue(&binding, &a).unwrap();
    let n = submit(manager.scheduler_mut(), 50);
    manager.scheduler_mut().claim_next_at(0).unwrap();
    let before = backend.load().unwrap();
    let saved = std::fs::read(dir.path().join("scheduler/state.json")).unwrap();
    let (scheduler, inner) = manager.into_parts();
    let mut manager = PoolManager::new(scheduler, RefusingBackend { inner, commits: 0 }).unwrap();
    assert!(
        manager
            .attach_claim(n)
            .unwrap_err()
            .to_string()
            .contains("precommit")
    );
    assert_eq!(backend.load().unwrap(), before);
    assert_eq!(
        std::fs::read(dir.path().join("scheduler/state.json")).unwrap(),
        saved
    );
    assert_eq!(
        manager.scheduler().snapshot().unwrap().jobs[&n].state,
        JobState::Starting
    );
    let (_, refusing) = manager.into_parts();
    assert_eq!(refusing.commits, 1);
}

#[test]
fn membership_identity_mismatch_is_retained_after_known_no_process_failure() {
    let (_dir, mut manager, mut backend, binding) = manager();
    let (_, _, a, _) = tree(&mut manager);
    manager.route_queue(&binding, &a).unwrap();
    let n = submit(manager.scheduler_mut(), 50);
    manager.scheduler_mut().claim_next_at(0).unwrap();
    manager.attach_claim(n).unwrap();
    manager
        .scheduler_mut()
        .finish(n, JobResult::LaunchError("fixture no worker".into()))
        .unwrap();
    let before = backend.load().unwrap();
    let mut corrupted = before.clone();
    corrupted.revision += 1;
    corrupted.members.get_mut(&n).unwrap().context.uid += 1;
    backend
        .compare_exchange(before.revision(), corrupted)
        .unwrap();
    let before = backend.load().unwrap();
    assert!(manager.release_launch_failure(n).is_err());
    assert_eq!(backend.load().unwrap(), before);
}
