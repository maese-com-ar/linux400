use super::super::tests::{context, fixture};
use super::*;
fn template(local: &str, ny: bool, window: u16) -> Template {
    let (name, bytes): (&str, &[u8]) = if ny {
        (
            "America/New_York",
            include_bytes!("../../../tests/fixtures/timezone/new-york.tzif"),
        )
    } else {
        (
            "Etc/UTC",
            include_bytes!("../../../tests/fixtures/timezone/utc.tzif"),
        )
    };
    Template {
        admission: Admission {
            name: "CURSOR".into(),
            queue: "QBATCH".into(),
            command: "CALL PGM(QGPL/TEST)".into(),
            context: context(),
            priority: 50,
            policy: None,
            host_execution_seconds: crate::scheduler::execution::DEFAULT_SECONDS,
        },
        start_local: local.into(),
        zone: CapturedZone::from_bytes(name, bytes).unwrap(),
        cadence: Cadence::Daily,
        fold: Fold::Reject,
        grace: 10,
        missed: MissedPolicy::RunOnce,
        window,
    }
}
fn complete(s: &mut Scheduler, id: u64) {
    let due = s.state.jobs[&id].occurrence.as_ref().unwrap().due_utc;
    assert_eq!(s.claim_next_at(due).unwrap().unwrap().number, id);
    s.finish(id, JobResult::LaunchError("synthetic fixture".into()))
        .unwrap();
}
#[test]
fn legacy_cursor_template_cannot_smuggle_runtime_priority() {
    let (r, mut s) = fixture(4);
    let mut t = template("2026-01-01T00:00:00", false, 1);
    let reference = DefinitionRef {
        spec: "QGPL/BOUND".into(),
        id: "class-id".into(),
        digest: "a".repeat(64),
    };
    t.admission.policy = Some(ExecutionPolicy {
        jobd: reference.clone(),
        class: reference,
        cpu_seconds: 1,
        memory_mb: 64,
        elapsed_seconds: 5,
        run_priority: Some(99),
        aging_step: None,
        routing: None,
    });
    let id = s.submit_cursor(t).unwrap();
    let path = r.path().join("scheduler/state.json");
    let original = std::fs::read(&path).unwrap();
    drop(s);
    let mut legacy: serde_json::Value = serde_json::from_slice(&original).unwrap();
    legacy["version"] = 12.into();
    for job in legacy["jobs"].as_object_mut().unwrap().values_mut() {
        job["policy"]
            .as_object_mut()
            .unwrap()
            .remove("run_priority");
    }
    let bad = serde_json::to_vec(&legacy).unwrap();
    crate::persistence::atomic_write(&path, &bad, 0o600).unwrap();
    let error = Scheduler::open(&r.path().join("scheduler")).err().unwrap();
    assert!(
        error
            .to_string()
            .contains("Legacy scheduler schema cannot contain runtime priority")
    );
    assert_eq!(std::fs::read(&path).unwrap(), bad);
    crate::persistence::atomic_write(&path, &original, 0o600).unwrap();
    let s = Scheduler::open(&r.path().join("scheduler")).unwrap();
    assert_eq!(
        s.state.cursors[&id]
            .template
            .admission
            .policy
            .as_ref()
            .unwrap()
            .run_priority,
        Some(99)
    );
    assert_eq!(
        s.state.jobs[&id].policy.as_ref().unwrap().run_priority,
        Some(99)
    );
}
#[test]
fn legacy_cursor_template_cannot_smuggle_dispatch_aging() {
    let (r, mut s) = fixture(4);
    let mut t = template("2026-01-01T00:00:00", false, 1);
    let reference = DefinitionRef {
        spec: "QGPL/BOUND".into(),
        id: "id".into(),
        digest: "a".repeat(64),
    };
    t.admission.policy = Some(ExecutionPolicy {
        jobd: reference.clone(),
        class: reference,
        cpu_seconds: 1,
        memory_mb: 64,
        elapsed_seconds: 5,
        run_priority: None,
        aging_step: Some(2),
        routing: None,
    });
    let id = s.submit_cursor(t).unwrap();
    let path = r.path().join("scheduler/state.json");
    let original = std::fs::read(&path).unwrap();
    drop(s);
    let mut v: serde_json::Value = serde_json::from_slice(&original).unwrap();
    v["version"] = 13.into();
    for job in v["jobs"].as_object_mut().unwrap().values_mut() {
        job.as_object_mut().unwrap().remove("dispatch_age");
        job["policy"].as_object_mut().unwrap().remove("aging_step");
    }
    let bad = serde_json::to_vec(&v).unwrap();
    crate::persistence::atomic_write(&path, &bad, 0o600).unwrap();
    assert!(
        Scheduler::open(&r.path().join("scheduler"))
            .err()
            .unwrap()
            .to_string()
            .contains("Legacy scheduler schema cannot contain dispatch aging")
    );
    assert_eq!(std::fs::read(&path).unwrap(), bad);
    crate::persistence::atomic_write(&path, &original, 0o600).unwrap();
    let s = Scheduler::open(&r.path().join("scheduler")).unwrap();
    assert_eq!(
        s.state.cursors[&id]
            .template
            .admission
            .policy
            .as_ref()
            .unwrap()
            .aging_step,
        Some(2)
    );
    assert_eq!(s.state.jobs[&id].dispatch_age, Some(0));
}
#[test]
fn initial_window_rejects_invalid_bound_and_gap_atomically() {
    let (r, mut s) = fixture(4);
    let path = r.path().join("scheduler/state.json");
    let before = std::fs::read(&path).unwrap();
    for t in [
        template("2026-03-07T02:30:00", true, 2),
        template("2026-01-01T00:00:00", false, 0),
        template("2026-01-01T00:00:00", false, 33),
    ] {
        assert!(s.submit_cursor(t).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert!(s.state.cursors.is_empty());
        assert!(s.state.jobs.is_empty());
    }
}
#[test]
fn full_window_and_restart_do_not_write_or_recreate() {
    let (r, mut s) = fixture(4);
    let id = s
        .submit_cursor(template("2026-01-01T00:00:00", false, 2))
        .unwrap();
    let review = s.review_cursor(id).unwrap();
    for _ in 0..20 {
        assert_eq!(s.materialize_cursor(id, 32).unwrap().inserted, 0);
    }
    assert_eq!(s.review_cursor(id).unwrap().token, review.token);
    drop(s);
    let mut s = Scheduler::open(&r.path().join("scheduler")).unwrap();
    assert_eq!(s.review_cursor(id).unwrap().token, review.token);
    assert_eq!(s.materialize_cursor(id, 1).unwrap().inserted, 0);
    assert_eq!(s.state.jobs.len(), 2);
}
#[test]
fn stable_ordinals_allow_interleaved_jobs_and_preserve_admission() {
    let (_r, mut s) = fixture(4);
    let id = s
        .submit_cursor(template("2026-01-01T00:00:00", false, 3))
        .unwrap();
    let unrelated = super::super::tests::submit(&mut s, 99);
    assert_eq!(unrelated, 4);
    complete(&mut s, id);
    assert_eq!(s.materialize_cursor(id, 1).unwrap().inserted, 1);
    let r = s.review_cursor(id).unwrap();
    assert_eq!(
        r.members.iter().map(|j| j.number).collect::<Vec<_>>(),
        vec![1, 2, 3, 5]
    );
    assert_eq!(r.members[3].cursor.as_ref().unwrap().ordinal, 4);
    assert_eq!(
        r.members[3].occurrence.as_ref().unwrap().local,
        "2026-01-04T00:00:00"
    );
    assert_eq!(r.members[0].context, r.members[3].context);
}
#[test]
fn uncertain_recovery_holds_window_until_explicit_acknowledgement() {
    let (r, mut s) = fixture(4);
    let id = s
        .submit_cursor(template("2026-01-01T00:00:00", false, 1))
        .unwrap();
    let due = s.state.jobs[&id].occurrence.as_ref().unwrap().due_utc;
    s.claim_next_at(due).unwrap();
    drop(s);
    let mut s = Scheduler::open(&r.path().join("scheduler")).unwrap();
    assert_eq!(s.state.jobs[&id].state, JobState::Interrupted);
    assert!(!s.review_cursor(id).unwrap().controllable());
    assert_eq!(s.materialize_cursor(id, 1).unwrap().inserted, 0);
    s.acknowledge_interrupted(id).unwrap();
    assert_eq!(s.materialize_cursor(id, 1).unwrap().inserted, 1);
    assert_eq!(
        s.state.jobs[&id].result,
        Some(JobResult::InterruptedAcknowledged)
    );
    assert_eq!(s.claim_next_at(due - 1).unwrap(), None);
}
#[test]
fn reviewed_hold_release_cancel_stop_generation_and_reject_stale_tokens() {
    let (_r, mut s) = fixture(4);
    let id = s
        .submit_cursor(template("2026-01-01T00:00:00", false, 1))
        .unwrap();
    let token = s.review_cursor(id).unwrap().token;
    assert_eq!(s.control_cursor(id, &token, Action::Hold).unwrap(), 1);
    assert!(s.control_cursor(id, &token, Action::Release).is_err());
    assert_eq!(s.materialize_cursor(id, 1).unwrap().inserted, 0);
    let token = s.review_cursor(id).unwrap().token;
    s.control_cursor(id, &token, Action::Release).unwrap();
    complete(&mut s, id);
    let token = s.review_cursor(id).unwrap().token;
    assert_eq!(s.control_cursor(id, &token, Action::Hold).unwrap(), 0);
    assert_eq!(s.materialize_cursor(id, 1).unwrap().inserted, 0);
    let token = s.review_cursor(id).unwrap().token;
    s.control_cursor(id, &token, Action::Release).unwrap();
    s.materialize_cursor(id, 1).unwrap();
    let token = s.review_cursor(id).unwrap().token;
    s.control_cursor(id, &token, Action::Cancel).unwrap();
    assert_eq!(s.materialize_cursor(id, 1).unwrap().inserted, 0);
    assert_eq!(s.state.jobs.len(), 2);
    assert_eq!(s.state.jobs[&id].state, JobState::Failed);
}
#[test]
fn later_gap_blocks_at_exact_civil_position_without_skip_or_retry() {
    let (r, mut s) = fixture(4);
    let id = s
        .submit_cursor(template("2026-03-07T02:30:00", true, 1))
        .unwrap();
    complete(&mut s, id);
    let result = s.materialize_cursor(id, 1).unwrap();
    assert_eq!(
        result,
        Materialized {
            inserted: 0,
            status: Status::Blocked,
            block: Some(Block::Calendar)
        }
    );
    assert_eq!(
        s.state.cursors[&id].next_local.as_deref(),
        Some("2026-03-08T02:30:00")
    );
    assert_eq!(s.state.cursors[&id].next_ordinal, 2);
    let before = std::fs::read(r.path().join("scheduler/state.json")).unwrap();
    assert_eq!(s.materialize_cursor(id, 1).unwrap().inserted, 0);
    assert_eq!(
        std::fs::read(r.path().join("scheduler/state.json")).unwrap(),
        before
    );
    let token = s.review_cursor(id).unwrap().token;
    assert!(s.control_cursor(id, &token, Action::Release).is_err());
    s.control_cursor(id, &token, Action::Cancel).unwrap();
}
#[test]
fn later_batch_commits_valid_prefix_with_explicit_block_report() {
    let (_r, mut s) = fixture(4);
    let id = s
        .submit_cursor(template("2026-03-04T02:30:00", true, 3))
        .unwrap();
    for number in 1..=3 {
        complete(&mut s, number);
    }
    assert_eq!(
        s.materialize_cursor(id, 3).unwrap(),
        Materialized {
            inserted: 1,
            status: Status::Blocked,
            block: Some(Block::Calendar)
        }
    );
    assert_eq!(s.state.jobs.len(), 4);
    assert_eq!(s.state.cursors[&id].next_ordinal, 5);
    assert_eq!(
        s.state.jobs[&4].occurrence.as_ref().unwrap().local,
        "2026-03-07T02:30:00"
    );
}
#[test]
fn civil_horizon_is_explicit_and_history_is_retained() {
    let (_r, mut s) = fixture(4);
    let id = s
        .submit_cursor(template("2099-12-29T00:00:00", false, 1))
        .unwrap();
    complete(&mut s, 1);
    s.materialize_cursor(id, 1).unwrap();
    complete(&mut s, 2);
    assert_eq!(
        s.materialize_cursor(id, 1).unwrap(),
        Materialized {
            inserted: 1,
            status: Status::Blocked,
            block: Some(Block::CivilHorizon)
        }
    );
    assert_eq!(s.state.cursors[&id].next_local, None);
    assert_eq!(s.state.jobs.len(), 3);
}
#[test]
fn tampered_position_origin_and_timezone_reject_without_rewrite() {
    let (r, mut s) = fixture(4);
    let id = s
        .submit_cursor(template("2026-01-01T00:00:00", false, 2))
        .unwrap();
    let original = s.state.clone();
    drop(s);
    let path = r.path().join("scheduler/state.json");
    for variant in 0..6 {
        let mut corrupt = original.clone();
        match variant {
            0 => corrupt.cursors.get_mut(&id).unwrap().next_ordinal = 99,
            1 => {
                corrupt.jobs.remove(&id);
            }
            2 => {
                corrupt
                    .jobs
                    .get_mut(&2)
                    .unwrap()
                    .cursor
                    .as_mut()
                    .unwrap()
                    .ordinal = 1
            }
            3 => {
                corrupt.cursors.get_mut(&id).unwrap().next_local =
                    Some("2026-01-10T00:00:00".into())
            }
            _ => corrupt.version = 9,
        };
        let mut value = serde_json::to_value(&corrupt).unwrap();
        if variant == 5 {
            value["cursors"][id.to_string()]["template"]["zone"]["digest"] =
                serde_json::json!("0".repeat(64));
            value["version"] = serde_json::json!(10);
        }
        let bytes = serde_json::to_vec(&value).unwrap();
        crate::persistence::atomic_write(&path, &bytes, 0o600).unwrap();
        assert!(Scheduler::open(&r.path().join("scheduler")).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
    }
}
#[test]
fn competing_reviewed_controls_have_one_winner_and_survive_reopen() {
    let (root, mut scheduler) = fixture(4);
    let id = scheduler
        .submit_cursor(template("2026-01-01T00:00:00", false, 2))
        .unwrap();
    let review = scheduler.review_cursor(id).unwrap();
    let shared = std::sync::Arc::new(std::sync::Mutex::new(scheduler));
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
    let handles: Vec<_> = [Action::Hold, Action::Cancel]
        .into_iter()
        .map(|action| {
            let shared = shared.clone();
            let barrier = barrier.clone();
            let token = review.token.clone();
            std::thread::spawn(move || {
                barrier.wait();
                shared.lock().unwrap().control_cursor(id, &token, action)
            })
        })
        .collect();
    let results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
    assert_eq!(results.iter().filter(|result| result.is_err()).count(), 1);
    let scheduler = std::sync::Arc::try_unwrap(shared)
        .ok()
        .unwrap()
        .into_inner()
        .unwrap();
    let persisted = scheduler.review_cursor(id).unwrap();
    assert_ne!(persisted.token, review.token);
    assert_eq!(persisted.members.len(), 2);
    assert!(
        persisted
            .members
            .iter()
            .all(|job| matches!(job.state, JobState::Held | JobState::Cancelled))
    );
    drop(scheduler);
    let mut reopened = Scheduler::open(&root.path().join("scheduler")).unwrap();
    assert_eq!(reopened.review_cursor(id).unwrap().token, persisted.token);
    assert!(
        reopened
            .control_cursor(id, &review.token, Action::Release)
            .is_err()
    );
    assert_eq!(reopened.materialize_cursor(id, 32).unwrap().inserted, 0);
    assert_eq!(
        reopened.review_cursor(id).unwrap().members,
        persisted.members
    );
}

#[test]
fn serialized_concurrent_materializers_fill_only_one_available_slot() {
    let (_r, mut s) = fixture(4);
    let id = s
        .submit_cursor(template("2026-01-01T00:00:00", false, 1))
        .unwrap();
    complete(&mut s, id);
    let shared = std::sync::Arc::new(std::sync::Mutex::new(s));
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
    let handles: Vec<_> = (0..2)
        .map(|_| {
            let shared = shared.clone();
            let barrier = barrier.clone();
            std::thread::spawn(move || {
                barrier.wait();
                shared
                    .lock()
                    .unwrap()
                    .materialize_cursor(id, 1)
                    .unwrap()
                    .inserted
            })
        })
        .collect();
    assert_eq!(
        handles
            .into_iter()
            .map(|h| u32::from(h.join().unwrap()))
            .sum::<u32>(),
        1
    );
    assert_eq!(shared.lock().unwrap().state.jobs.len(), 2);
}
#[test]
fn v9_migration_preserves_weekly_cadence_without_inventing_cursors() {
    let (r, mut s) = fixture(4);
    let t = template("2026-01-01T00:00:00", false, 1);
    let first = t
        .zone
        .resolve(&t.start_local, t.fold, t.grace, t.missed)
        .unwrap();
    let second = t
        .zone
        .resolve("2026-01-08T00:00:00", t.fold, t.grace, t.missed)
        .unwrap();
    s.submit_recurring_series(t.admission, vec![first, second], Cadence::Weekly)
        .unwrap();
    let jobs = s.state.jobs.clone();
    let mut old = s.state.clone();
    old.version = 9;
    drop(s);
    let path = r.path().join("scheduler/state.json");
    crate::persistence::atomic_write(&path, &serde_json::to_vec(&old).unwrap(), 0o600).unwrap();
    let s = Scheduler::open(&r.path().join("scheduler")).unwrap();
    assert_eq!(s.state.version, super::super::VERSION);
    assert!(s.state.cursors.is_empty());
    assert_eq!(s.state.jobs, jobs);
    let bytes = std::fs::read(&path).unwrap();
    drop(s);
    Scheduler::open(&r.path().join("scheduler")).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
}
#[test]
fn both_current_budgets_are_rechecked_without_changing_captured_policy() {
    let (r, mut s) = fixture(4);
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
    let mut t = template("2026-01-01T00:00:00", false, 1);
    let reference = DefinitionRef {
        spec: "QGPL/DEF".into(),
        id: "id".into(),
        digest: "a".repeat(64),
    };
    t.admission.policy = Some(ExecutionPolicy {
        jobd: reference.clone(),
        class: reference,
        cpu_seconds: 1,
        memory_mb: 128,
        elapsed_seconds: 1,
        run_priority: None,
        aging_step: None,
        routing: None,
    });
    let id = s.submit_cursor(t).unwrap();
    complete(&mut s, id);
    for scope in [resources::Scope::Queue, resources::Scope::Subsystem] {
        s.set_resource_budget(
            scope,
            "QBATCH",
            Some(resources::Budget { declared_as_mb: 64 }),
        )
        .unwrap();
        let bytes = std::fs::read(r.path().join("scheduler/state.json")).unwrap();
        assert!(s.materialize_cursor(id, 1).is_err());
        assert_eq!(
            std::fs::read(r.path().join("scheduler/state.json")).unwrap(),
            bytes
        );
        assert_eq!(s.state.next_number, 2);
        s.set_resource_budget(
            scope,
            "QBATCH",
            Some(resources::Budget {
                declared_as_mb: 128,
            }),
        )
        .unwrap();
    }
    assert_eq!(s.materialize_cursor(id, 1).unwrap().inserted, 1);
    assert_eq!(s.state.jobs[&2].policy, s.state.jobs[&1].policy);
}
#[test]
fn review_is_bound_to_private_store_identity_and_active_members() {
    let (r, mut s) = fixture(4);
    let id = s
        .submit_cursor(template("2026-01-01T00:00:00", false, 1))
        .unwrap();
    let token = s.review_cursor(id).unwrap().token;
    let copy = tempfile::tempdir().unwrap();
    let mut other = Scheduler::open(&copy.path().join("scheduler")).unwrap();
    drop(other);
    crate::persistence::atomic_write(
        &copy.path().join("scheduler/state.json"),
        &std::fs::read(r.path().join("scheduler/state.json")).unwrap(),
        0o600,
    )
    .unwrap();
    other = Scheduler::open(&copy.path().join("scheduler")).unwrap();
    assert!(other.control_cursor(id, &token, Action::Cancel).is_err());
    let due = s.state.jobs[&id].occurrence.as_ref().unwrap().due_utc;
    s.claim_next_at(due).unwrap();
    let current = s.review_cursor(id).unwrap();
    assert!(!current.controllable());
    assert!(s.control_cursor(id, &current.token, Action::Hold).is_err());
}

#[test]
fn host_limit_is_captured_for_future_cursor_members_and_cannot_drift() {
    let (root, mut scheduler) = fixture(4);
    let mut t = template("2026-01-01T00:00:00", false, 1);
    t.admission.host_execution_seconds = 45;
    let id = scheduler.submit_cursor(t).unwrap();
    complete(&mut scheduler, id);
    scheduler.materialize_cursor(id, 1).unwrap();
    assert!(
        scheduler
            .review_cursor(id)
            .unwrap()
            .members
            .iter()
            .all(|j| j.host_execution_seconds == 45)
    );
    let mut corrupt = scheduler.state.clone();
    corrupt.jobs.get_mut(&2).unwrap().host_execution_seconds = 30;
    assert!(corrupt.validate().is_err());
    drop(scheduler);
    let scheduler = Scheduler::open(&root.path().join("scheduler")).unwrap();
    assert_eq!(
        scheduler
            .review_cursor(id)
            .unwrap()
            .cursor
            .template
            .admission
            .host_execution_seconds,
        45
    );
}
