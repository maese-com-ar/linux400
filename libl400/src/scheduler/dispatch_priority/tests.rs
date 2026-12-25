use super::*;
use crate::scheduler::{DefinitionRef, ExecutionPolicy, JobResult, Snapshot, tests::*};

fn policy(step: Option<u16>) -> ExecutionPolicy {
    let definition = DefinitionRef {
        spec: "QGPL/DEF".into(),
        id: "test-definition".into(),
        digest: "a".repeat(64),
    };
    ExecutionPolicy {
        jobd: definition.clone(),
        class: definition,
        cpu_seconds: 1,
        memory_mb: 64,
        elapsed_seconds: 2,
        run_priority: Some(99),
        aging_step: step,
        routing: None,
    }
}

#[test]
fn decimal_bounds_are_explicit() {
    for value in 1..=99 {
        assert_eq!(parse(&value.to_string()).unwrap(), value);
    }
    for value in [
        "", "0", "100", "256", "-1", "+1", " 1", "1 ", "1.0", "*SAME", "１",
    ] {
        assert!(parse(value).is_err(), "{value}");
    }
}

#[test]
fn committed_change_preserves_snapshot_except_priority_and_changes_dispatch_order() {
    let (root, mut store) = fixture(1);
    store
        .bind_catalog_subsystem("QBATCH", "subsystem-id")
        .unwrap();
    store
        .bind_catalog_queue(
            "QBATCH",
            crate::scheduler::QueueBinding {
                queue: "QBATCH".into(),
                queue_id: "queue-id".into(),
                subsystem: "QBATCH".into(),
                subsystem_id: "subsystem-id".into(),
            },
        )
        .unwrap();
    let first = submit(&mut store, 20);
    let second = store
        .submit_with_policy(
            "SECOND",
            "QBATCH",
            "WRKSYSSTS",
            context(),
            50,
            Some(policy(None)),
        )
        .unwrap();
    let mut expected = store.snapshot().unwrap().clone();
    expected.jobs.get_mut(&second).unwrap().priority = 10;
    assert_eq!(
        store.change_pending_priority(second, 10).unwrap(),
        Change {
            previous: 50,
            current: 10,
            effective: 10
        }
    );
    assert_eq!(store.snapshot().unwrap(), &expected);
    let bytes = std::fs::read(root.path().join("scheduler/state.json")).unwrap();
    assert_eq!(
        serde_json::from_slice::<Snapshot>(&bytes).unwrap(),
        expected
    );
    // Claiming is a model transition only: no worker/process is launched.
    assert_eq!(store.claim_next_at(0).unwrap().unwrap().number, second);
    assert_eq!(
        store.snapshot().unwrap().jobs[&first].state,
        JobState::Queued
    );
    assert_eq!(store.snapshot().unwrap().jobs[&second].process, None);
}

#[test]
fn equal_priority_retains_durable_submission_order() {
    let (_root, mut store) = fixture(1);
    let first = submit(&mut store, 50);
    let second = submit(&mut store, 10);
    store.change_pending_priority(first, 10).unwrap();
    assert!(first < second);
    assert_eq!(store.claim_next_at(0).unwrap().unwrap().number, first);
}

#[test]
fn holds_and_disabled_dispatch_are_not_released_by_priority_changes() {
    let (_root, mut store) = fixture(1);
    let number = submit(&mut store, 50);
    store.hold_pending(number, true).unwrap();
    store.change_pending_priority(number, 1).unwrap();
    assert_eq!(
        store.snapshot().unwrap().jobs[&number].state,
        JobState::Held
    );
    assert!(store.claim_next_at(0).unwrap().is_none());
    store.hold_pending(number, false).unwrap();
    store
        .change(|s| {
            s.queues.get_mut("QBATCH").unwrap().held = true;
            Ok(())
        })
        .unwrap();
    store.change_pending_priority(number, 99).unwrap();
    assert!(store.claim_next_at(0).unwrap().is_none());
    store
        .change(|s| {
            s.queues.get_mut("QBATCH").unwrap().held = false;
            s.subsystems.get_mut("QBATCH").unwrap().active = false;
            Ok(())
        })
        .unwrap();
    store.change_pending_priority(number, 1).unwrap();
    assert!(store.claim_next_at(0).unwrap().is_none());
}

#[test]
fn priority_does_not_bypass_due_time_or_an_occupied_dispatch_slot() {
    let (_root, mut store) = fixture(1);
    let future = submit(&mut store, 50);
    let occurrence = crate::scheduler::calendar::resolve_bytes(
        "2026-10-24T00:00:00",
        "Etc/UTC",
        include_bytes!("../../../tests/fixtures/timezone/utc.tzif"),
        crate::scheduler::calendar::Fold::Reject,
        0,
        crate::scheduler::calendar::MissedPolicy::RunOnce,
    )
    .unwrap();
    let due = occurrence.due_utc;
    store
        .change(|s| {
            s.jobs.get_mut(&future).unwrap().occurrence = Some(occurrence);
            Ok(())
        })
        .unwrap();
    store.change_pending_priority(future, 1).unwrap();
    assert!(store.claim_next_at(due - 1).unwrap().is_none());
    let ready = submit(&mut store, 50);
    assert_eq!(store.claim_next_at(due - 1).unwrap().unwrap().number, ready);
    assert!(store.claim_next_at(due).unwrap().is_none());
    assert_eq!(
        store.snapshot().unwrap().jobs[&future].state,
        JobState::Queued
    );
}

#[test]
fn earned_aging_credit_is_preserved_or_capped_never_awarded() {
    let (_root, mut store) = fixture(1);
    let number = store
        .submit_with_policy(
            "AGED",
            "QBATCH",
            "WRKSYSSTS",
            context(),
            10,
            Some(policy(Some(2))),
        )
        .unwrap();
    store
        .change(|s| {
            s.jobs.get_mut(&number).unwrap().dispatch_age = Some(7);
            Ok(())
        })
        .unwrap();
    for (priority, credit, effective) in [(20, 7, 17), (3, 4, 1), (99, 4, 97), (1, 0, 1)] {
        let mut expected = store.snapshot().unwrap().clone();
        let job = expected.jobs.get_mut(&number).unwrap();
        job.priority = priority;
        job.dispatch_age = Some(credit);
        assert_eq!(
            store
                .change_pending_priority(number, priority)
                .unwrap()
                .effective,
            effective
        );
        assert_eq!(store.snapshot().unwrap(), &expected);
    }
}

#[test]
fn store_rejects_invalid_unknown_active_and_terminal_without_writes() {
    let (root, mut store) = fixture(1);
    let number = submit(&mut store, 50);
    let path = root.path().join("scheduler/state.json");
    for (id, priority) in [(number, 0), (number, 100), (0, 10), (number + 1, 10)] {
        let before = std::fs::read(&path).unwrap();
        let state = store.snapshot().unwrap().clone();
        assert!(store.change_pending_priority(id, priority).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert_eq!(store.snapshot().unwrap(), &state);
    }
    store.claim_next_at(0).unwrap().unwrap();
    let before = std::fs::read(&path).unwrap();
    assert!(store.change_pending_priority(number, 1).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), before);
    store
        .finish(
            number,
            JobResult::LaunchError("model fixture; not launched".into()),
        )
        .unwrap();
    let before = std::fs::read(&path).unwrap();
    assert!(store.change_pending_priority(number, 1).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[test]
fn template_members_and_inconsistent_records_are_rejected_before_mutation() {
    let (_root, mut store) = fixture(1);
    let number = submit(&mut store, 50);
    let ordinary = store.snapshot().unwrap().jobs[&number].clone();
    let mut cases = Vec::new();
    for state in [
        JobState::Starting,
        JobState::Running,
        JobState::RunningHeld,
        JobState::Ending,
        JobState::Ended,
        JobState::Completed,
        JobState::Failed,
        JobState::Cancelled,
        JobState::Interrupted,
    ] {
        let mut job = ordinary.clone();
        job.state = state;
        cases.push(job);
    }
    let mut job = ordinary.clone();
    job.series = Some(crate::scheduler::recurrence::SeriesBinding {
        first_number: number,
        ordinal: 1,
        count: 2,
        cadence: None,
    });
    cases.push(job);
    let mut job = ordinary.clone();
    job.cursor = Some(crate::scheduler::cursors::Member {
        cursor: 1,
        ordinal: 1,
    });
    cases.push(job);
    let mut job = ordinary.clone();
    job.result = Some(JobResult::Cancelled);
    cases.push(job);
    let mut job = ordinary.clone();
    job.dispatch_age = Some(0);
    cases.push(job);
    let mut job = ordinary.clone();
    job.policy = Some(policy(Some(1)));
    cases.push(job);
    for mut job in cases {
        let before = job.clone();
        assert!(apply(&mut job, 10).is_err());
        assert_eq!(job, before);
    }
}
