//! Pure owned Snapshot values only. No filesystem, Scheduler constructor,
//! persistence, Session, log/history, clock read, process inspection or launch.
use super::*;
use crate::scheduler::registry::{Reference, Registry};
fn context() -> JobContext {
    JobContext {
        uid: 7,
        gid: 8,
        supplementary_gids: vec![9],
        profile: "OWNER".into(),
        current_library: "APP".into(),
        library_list: vec!["APP".into()],
    }
}
fn policy() -> ExecutionPolicy {
    let reference = DefinitionRef {
        spec: "APP/DEF".into(),
        id: "own-fixture".into(),
        digest: "a".repeat(64),
    };
    ExecutionPolicy {
        jobd: reference.clone(),
        class: reference,
        cpu_seconds: 1,
        memory_mb: 64,
        elapsed_seconds: 1,
        run_priority: Some(50),
        aging_step: Some(1),
        routing: None,
    }
}
fn admission(queue: &str, priority: u8, aged: bool) -> calendar::Admission {
    calendar::Admission {
        name: "OWN".into(),
        queue: queue.into(),
        command: "OWN SYNTHETIC COMMAND".into(),
        context: context(),
        priority,
        policy: aged.then(policy),
        host_execution_seconds: 30,
    }
}
fn fixture() -> Snapshot {
    let mut s = Snapshot::default();
    for (name, id) in [("A", "s-a"), ("B", "s-b")] {
        s.subsystems.insert(
            name.into(),
            Subsystem {
                active: true,
                max_active: 2,
            },
        );
        s.catalog_subsystems.insert(name.into(), id.into());
    }
    for (q, sub, id, sid) in [
        ("WORK", "A", "q-a", "s-a"),
        ("OTHER", "B", "q-b", "s-b"),
        ("AUX", "A", "q-aux", "s-a"),
    ] {
        s.queues.insert(
            q.into(),
            JobQueue {
                subsystem: sub.into(),
                held: false,
                max_active: 2,
            },
        );
        s.catalog_queues.insert(
            q.into(),
            QueueBinding {
                queue: q.into(),
                queue_id: id.into(),
                subsystem: sub.into(),
                subsystem_id: sid.into(),
            },
        );
    }
    s.validate().unwrap();
    s
}
fn accept<T>(change: Change<T>) -> (Snapshot, T) {
    assert_eq!(
        serde_json::from_slice::<Snapshot>(change.encoded()).unwrap(),
        *change.snapshot()
    );
    let (state, _, result) = change.into_parts();
    (state, result)
}
fn put(s: &mut Snapshot, q: &str, p: u8, aged: bool) -> u64 {
    let (next, n) = accept(submit(s, admission(q, p, aged), None).unwrap());
    *s = next;
    n
}
fn qualified(s: &Snapshot) -> Snapshot {
    Registry::read(&serde_json::to_vec(s).unwrap())
        .unwrap()
        .snapshot()
        .clone()
}

#[test]
fn ordinary_submission_hold_priority_release_cancel_has_identical_schema16_and17_semantics() {
    let mut a = fixture();
    let mut b = qualified(&a);
    let first = put(&mut a, "WORK", 50, true);
    let other = put(&mut b, "QSYS/WORK", 50, true);
    assert_eq!(first, other);
    a = accept(hold(&a, first, true).unwrap()).0;
    b = accept(hold(&b, first, true).unwrap()).0;
    let x = priority(&a, first, 20).unwrap();
    let y = priority(&b, first, 20).unwrap();
    assert_eq!(x.result(), y.result());
    a = accept(x).0;
    b = accept(y).0;
    a = accept(hold(&a, first, false).unwrap()).0;
    b = accept(hold(&b, first, false).unwrap()).0;
    assert_eq!(qualified(&a), b);
    a = accept(cancel(&a, first).unwrap()).0;
    b = accept(cancel(&b, first).unwrap()).0;
    assert_eq!(a.jobs[&first].result, Some(JobResult::Cancelled));
    assert_eq!(qualified(&a), b);
    assert!(cancel(&b, first).is_err());
    assert_eq!(put(&mut a, "WORK", 10, false), first + 1);
    assert_eq!(put(&mut b, "QSYS/WORK", 10, false), first + 1);
    assert_eq!(qualified(&a), b);
}
#[test]
fn exact_qualified_queue_names_separate_slots_and_aging_before_any_executor() {
    let mut s = Registry::default();
    for (lib, id) in [("APPA", "a"), ("APPB", "b")] {
        let sub = Reference::new(&format!("{lib}/SBS"), &format!("s-{id}")).unwrap();
        let q = Reference::new(&format!("{lib}/WORK"), &format!("q-{id}")).unwrap();
        s.register_subsystem(&sub, 1).unwrap();
        s.register_queue(&q, &sub, 1).unwrap();
        s.configure_subsystem(
            &sub,
            Subsystem {
                active: true,
                max_active: 1,
            },
        )
        .unwrap();
        s.configure_queue(
            &q,
            JobQueue {
                subsystem: sub.name.as_str().into(),
                held: false,
                max_active: 1,
            },
        )
        .unwrap();
    }
    let mut state = s.snapshot().clone();
    let low = put(&mut state, "APPA/WORK", 3, true);
    let high = put(&mut state, "APPA/WORK", 1, false);
    let other = put(&mut state, "APPB/WORK", 2, false);
    let before = state.clone();
    let first = claim(&state, 0).unwrap().unwrap();
    assert_eq!(first.result().number, high);
    assert_eq!(state, before);
    state = accept(first).0;
    assert_eq!(state.jobs[&low].dispatch_age, Some(1));
    assert_eq!(state.jobs[&high].state, JobState::Starting);
    assert!(state.jobs[&high].process.is_none());
    let second = claim(&state, 0).unwrap().unwrap();
    assert_eq!(second.result().number, other);
    state = accept(second).0;
    assert_eq!(state.jobs[&low].dispatch_age, Some(1));
    assert!(claim(&state, 0).unwrap().is_none());
    let before = state.clone();
    for n in [high, other] {
        assert!(hold(&state, n, true).is_err());
        assert!(priority(&state, n, 10).is_err());
        assert!(cancel(&state, n).is_err());
    }
    assert_eq!(state, before);
    assert!(
        Registry::read(&serde_json::to_vec(&state).unwrap())
            .unwrap()
            .encode_cold()
            .is_err()
    );
}
#[test]
fn rejection_does_not_consume_sequence_change_pins_or_invent_authority() {
    for mut s in [fixture(), qualified(&fixture())] {
        let q = if s.version == 16 { "WORK" } else { "QSYS/WORK" };
        let before = s.clone();
        for p in [0, 100] {
            assert!(submit(&s, admission(q, p, false), None).is_err());
        }
        for q in ["UNKNOWN", "OTHER/WORK", "QTEMP/WORK"] {
            assert!(submit(&s, admission(q, 50, false), None).is_err());
        }
        let mut a = admission(q, 50, false);
        a.command = "bad\0command".into();
        assert!(submit(&s, a, None).is_err());
        let mut a = admission(q, 50, false);
        a.context.supplementary_gids = vec![9, 9];
        assert!(submit(&s, a, None).is_err());
        assert_eq!(s, before);
        s.next_number = u64::MAX;
        let before = s.clone();
        assert!(submit(&s, admission(q, 50, false), None).is_err());
        assert_eq!(s, before);
    }
}
#[test]
fn declared_memory_and_profile_limits_and_pending_holds_are_shared_not_physical_enforcement() {
    let mut s = qualified(&fixture());
    resources::set(
        &mut s,
        resources::Scope::Queue,
        "QSYS/WORK",
        Some(resources::Budget {
            declared_as_mb: 128,
        }),
    )
    .unwrap();
    let a = put(&mut s, "QSYS/WORK", 3, true);
    let b = put(&mut s, "QSYS/WORK", 1, true);
    let mut big = admission("QSYS/WORK", 4, true);
    big.policy.as_mut().unwrap().memory_mb = 256;
    let before = s.clone();
    assert!(submit(&s, big, None).is_err());
    assert_eq!(s, before);
    s = accept(hold(&s, b, true).unwrap()).0;
    assert_eq!(claim(&s, 0).unwrap().unwrap().result().number, a);
    s = accept(hold(&s, b, false).unwrap()).0;
    s = accept(claim(&s, 0).unwrap().unwrap()).0;
    assert_eq!(s.jobs[&a].dispatch_age, Some(1));
    assert_eq!(claim(&s, 0).unwrap().unwrap().result().number, a);
    s.queues.get_mut("QSYS/WORK").unwrap().held = true;
    assert!(claim(&s, 0).unwrap().is_none());
    s.queues.get_mut("QSYS/WORK").unwrap().held = false;
    s.subsystems.get_mut("QSYS/A").unwrap().active = false;
    assert!(claim(&s, 0).unwrap().is_none());
    // Profile ceiling uses the captured profile/UID pair, never NSS/credentials.
    s.subsystems.get_mut("QSYS/A").unwrap().active = true;
    resources::set_profile_with_active_limit(
        &mut s,
        "OWNER",
        "profile-id",
        7,
        Some(resources::Budget {
            declared_as_mb: 128,
        }),
        resources::ActiveLimitChange::Limit(1),
    )
    .unwrap();
    let before = s.clone();
    assert!(claim(&s, 0).unwrap().is_none());
    assert_eq!(s, before);
}
#[test]
fn missed_occurrences_remain_an_explicit_first_phase_before_uncertainty_blocks_claim() {
    let mut s = qualified(&fixture());
    let o = calendar::resolve_bytes(
        "2026-10-20T00:00:00",
        "Etc/UTC",
        include_bytes!("../../../../tests/fixtures/timezone/utc.tzif"),
        calendar::Fold::Reject,
        0,
        calendar::MissedPolicy::Skip,
    )
    .unwrap();
    let now = o.due_utc + 1;
    let change = submit(&s, admission("QSYS/WORK", 10, false), Some(o)).unwrap();
    let missed = *change.result();
    s = accept(change).0;
    s = accept(hold(&s, missed, true).unwrap()).0;
    let uncertain = put(&mut s, "QSYS/OTHER", 20, false);
    let j = s.jobs.get_mut(&uncertain).unwrap();
    j.state = JobState::Interrupted;
    j.result = Some(JobResult::Interrupted);
    s.validate().unwrap();
    let before = s.clone();
    assert!(
        claim(&s, now)
            .err()
            .unwrap()
            .to_string()
            .contains("expiration phase")
    );
    assert_eq!(s, before);
    s = accept(expirations(&s, now).unwrap().unwrap()).0;
    assert_eq!(s.jobs[&missed].result, Some(JobResult::Missed));
    assert_eq!(s.jobs[&uncertain], before.jobs[&uncertain]);
    assert_eq!(
        claim(&s, now).err().unwrap().kind(),
        io::ErrorKind::WouldBlock
    );
    assert!(expirations(&s, now).unwrap().is_none());
    assert!(s.jobs.values().all(|j| j.process.is_none()));
}
#[test]
fn fifo_due_time_and_invalid_clock_preserve_input_and_never_award_read_credit() {
    let mut s = qualified(&fixture());
    let o = calendar::resolve_bytes(
        "2026-10-20T00:00:00",
        "Etc/UTC",
        include_bytes!("../../../../tests/fixtures/timezone/utc.tzif"),
        calendar::Fold::Reject,
        0,
        calendar::MissedPolicy::RunOnce,
    )
    .unwrap();
    let due = o.due_utc;
    let change = submit(&s, admission("QSYS/WORK", 1, true), Some(o)).unwrap();
    let future = *change.result();
    s = accept(change).0;
    let first = put(&mut s, "QSYS/WORK", 50, false);
    let second = put(&mut s, "QSYS/WORK", 50, false);
    let before = s.clone();
    for _ in 0..5 {
        assert_eq!(claim(&s, due - 1).unwrap().unwrap().result().number, first);
    }
    assert_eq!(s, before);
    assert!(claim(&s, -1).is_err());
    assert!(expirations(&s, -1).is_err());
    assert_eq!(s, before);
    s = accept(claim(&s, due - 1).unwrap().unwrap()).0;
    assert_eq!(s.jobs[&future].dispatch_age, Some(0));
    assert_eq!(claim(&s, due - 1).unwrap().unwrap().result().number, second);
}
#[test]
fn malformed_whole_state_and_oversized_next_document_fail_before_output() {
    let mut s = fixture();
    let n = put(&mut s, "WORK", 50, false);
    s.jobs.get_mut(&n).unwrap().number = 999;
    let before = s.clone();
    let called = std::cell::Cell::new(false);
    assert!(
        prepare_change(&s, |_| {
            called.set(true);
            Ok(())
        })
        .is_err()
    );
    assert!(!called.get());
    assert_eq!(s, before);
    let mut s = fixture();
    let n = put(&mut s, "WORK", 50, false);
    let mut j = s.jobs[&n].clone();
    j.command = "x".repeat(65536);
    s.jobs.clear();
    for n in 1..=256 {
        j.number = n;
        s.jobs.insert(n, j.clone());
    }
    s.next_number = 257;
    s.validate().unwrap();
    let before = s.next_number;
    assert!(
        submit(&s, admission("WORK", 50, false), None)
            .err()
            .unwrap()
            .to_string()
            .contains("capacity")
    );
    assert_eq!(s.next_number, before);
    assert_eq!(s.jobs.len(), 256);
}

#[test]
fn ordinary_receipts_complete_the_same_in_memory_lifecycle_in_both_schemas() {
    let mut old = fixture();
    let n = put(&mut old, "WORK", 20, false);
    let mut new = qualified(&old);
    old = accept(claim(&old, 0).unwrap().unwrap()).0;
    new = accept(claim(&new, 0).unwrap().unwrap()).0;
    assert_eq!(qualified(&old), new);
    let process = ProcessIdentity {
        pid: 424242,
        boot_id: "synthetic-pure-fixture".into(),
        start_ticks: 55,
    };
    for s in [&old, &new] {
        assert!(finished(s, n, JobResult::Exit(0)).is_err());
        assert!(held(s, n, true).is_err());
        assert!(ending(s, n).is_err());
    }
    old = accept(started(&old, n, process.clone()).unwrap()).0;
    new = accept(started(&new, n, process).unwrap()).0;
    for s in [&old, &new] {
        assert!(started(s, n, s.jobs[&n].process.clone().unwrap()).is_err());
        assert!(cancel(s, n).is_err());
    }
    old = accept(held(&old, n, true).unwrap()).0;
    new = accept(held(&new, n, true).unwrap()).0;
    assert_eq!(new.jobs[&n].state, JobState::RunningHeld);
    old = accept(held(&old, n, false).unwrap()).0;
    new = accept(held(&new, n, false).unwrap()).0;
    old = accept(finished(&old, n, JobResult::Exit(0)).unwrap()).0;
    new = accept(finished(&new, n, JobResult::Exit(0)).unwrap()).0;
    assert_eq!(new.jobs[&n].state, JobState::Completed);
    assert_eq!(qualified(&old), new);
    for s in [&old, &new] {
        let before = s.clone();
        assert!(finished(s, n, JobResult::Exit(1)).is_err());
        assert!(held(s, n, true).is_err());
        assert!(ending(s, n).is_err());
        assert_eq!(*s, before);
    }
    assert!(
        Registry::read(&serde_json::to_vec(&new).unwrap())
            .unwrap()
            .encode_cold()
            .is_ok()
    );
}
#[test]
fn launch_failure_and_explicit_ending_receipts_never_reconcile_or_retry_uncertain_attempts() {
    let mut s = qualified(&fixture());
    let failed = put(&mut s, "QSYS/WORK", 10, false);
    s = accept(claim(&s, 0).unwrap().unwrap()).0;
    let before = s.clone();
    assert!(finished(&s, failed, JobResult::LaunchError(String::new())).is_err());
    assert_eq!(s, before);
    s = accept(
        finished(
            &s,
            failed,
            JobResult::LaunchError("own finite fixture error".into()),
        )
        .unwrap(),
    )
    .0;
    assert_eq!(s.jobs[&failed].state, JobState::Failed);
    assert!(s.jobs[&failed].process.is_none());
    let end = put(&mut s, "QSYS/WORK", 20, false);
    s = accept(claim(&s, 0).unwrap().unwrap()).0;
    let bad = ProcessIdentity {
        pid: 0,
        boot_id: "synthetic".into(),
        start_ticks: 55,
    };
    let before = s.clone();
    assert!(started(&s, end, bad).is_err());
    assert_eq!(s, before);
    s = accept(
        started(
            &s,
            end,
            ProcessIdentity {
                pid: 424243,
                boot_id: "synthetic".into(),
                start_ticks: 56,
            },
        )
        .unwrap(),
    )
    .0;
    s = accept(ending(&s, end).unwrap()).0;
    s = accept(finished(&s, end, JobResult::Exit(0)).unwrap()).0;
    assert_eq!(s.jobs[&end].state, JobState::Ended);
    assert_eq!(s.jobs[&end].result, Some(JobResult::Exit(0)));
    // A synthetic unresolved record is never accepted as a normal receipt.
    let uncertain = put(&mut s, "QSYS/OTHER", 30, false);
    let j = s.jobs.get_mut(&uncertain).unwrap();
    j.state = JobState::Interrupted;
    j.result = Some(JobResult::Interrupted);
    s.validate().unwrap();
    let before = s.clone();
    assert!(
        started(
            &s,
            uncertain,
            ProcessIdentity {
                pid: 424244,
                boot_id: "synthetic".into(),
                start_ticks: 57
            }
        )
        .is_err()
    );
    assert!(finished(&s, uncertain, JobResult::Exit(0)).is_err());
    assert!(ending(&s, uncertain).is_err());
    assert_eq!(s, before);
    assert_eq!(
        claim(&s, 0).err().unwrap().kind(),
        io::ErrorKind::WouldBlock
    );
}
