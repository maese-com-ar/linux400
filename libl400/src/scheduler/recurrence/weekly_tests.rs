use super::super::tests::{context, fixture};
use super::*;
use calendar::{Cadence, Fold, MissedPolicy, Recurrence};
fn weekly(
    local: &str,
    zone: &str,
    fold: Fold,
    missed: MissedPolicy,
    count: u16,
) -> io::Result<Vec<calendar::Occurrence>> {
    let bytes: &[u8] = if zone == "Etc/UTC" {
        include_bytes!("../../../tests/fixtures/timezone/utc.tzif")
    } else {
        include_bytes!("../../../tests/fixtures/timezone/new-york.tzif")
    };
    calendar::resolve_recurrence_bytes(
        local,
        zone,
        bytes,
        fold,
        10,
        missed,
        Recurrence {
            cadence: Cadence::Weekly,
            count,
        },
    )
}
fn admission() -> calendar::Admission {
    calendar::Admission {
        name: "WEEKLY".into(),
        queue: "QBATCH".into(),
        command: "CALL PGM(QGPL/TEST)".into(),
        context: context(),
        priority: 50,
        policy: None,
        host_execution_seconds: crate::scheduler::execution::DEFAULT_SECONDS,
    }
}
#[test]
fn weekly_civil_dates_preserve_wall_time_dst_fold_leap_and_year_boundary() {
    let spring = weekly(
        "2026-03-01T03:30:00",
        "America/New_York",
        Fold::Reject,
        MissedPolicy::RunOnce,
        3,
    )
    .unwrap();
    assert_eq!(spring[1].local, "2026-03-08T03:30:00");
    assert_eq!(spring[1].due_utc - spring[0].due_utc, 7 * 86400 - 3600);
    assert_eq!(spring[2].due_utc - spring[1].due_utc, 7 * 86400);
    let fall = weekly(
        "2026-10-25T03:30:00",
        "America/New_York",
        Fold::Reject,
        MissedPolicy::RunOnce,
        3,
    )
    .unwrap();
    assert_eq!(fall[1].due_utc - fall[0].due_utc, 7 * 86400 + 3600);
    let early = weekly(
        "2026-10-25T01:30:00",
        "America/New_York",
        Fold::First,
        MissedPolicy::RunOnce,
        3,
    )
    .unwrap();
    let late = weekly(
        "2026-10-25T01:30:00",
        "America/New_York",
        Fold::Last,
        MissedPolicy::RunOnce,
        3,
    )
    .unwrap();
    assert_eq!(early[0], late[0]);
    assert_eq!(late[1].due_utc - early[1].due_utc, 3600);
    assert_eq!(early[2], late[2]);
    let leap = weekly(
        "2024-02-25T12:00:00",
        "Etc/UTC",
        Fold::Reject,
        MissedPolicy::RunOnce,
        2,
    )
    .unwrap();
    assert_eq!(leap[1].local, "2024-03-03T12:00:00");
    let year = weekly(
        "2026-12-27T12:00:00",
        "Etc/UTC",
        Fold::Reject,
        MissedPolicy::RunOnce,
        2,
    )
    .unwrap();
    assert_eq!(year[1].local, "2027-01-03T12:00:00");
}
#[test]
fn weekly_future_gap_ambiguity_count_and_civil_horizon_reject_complete_expansion() {
    for (local, zone, fold, count) in [
        ("2026-03-01T02:30:00", "America/New_York", Fold::First, 3),
        ("2026-10-25T01:30:00", "America/New_York", Fold::Reject, 3),
        ("2099-12-28T12:00:00", "Etc/UTC", Fold::Reject, 2),
        ("2030-01-01T12:00:00", "Etc/UTC", Fold::Reject, 0),
        ("2030-01-01T12:00:00", "Etc/UTC", Fold::Reject, 1),
        ("2030-01-01T12:00:00", "Etc/UTC", Fold::Reject, 33),
        ("2030-01-01T12:00:00", "Etc/UTC", Fold::Reject, u16::MAX),
    ] {
        assert!(weekly(local, zone, fold, MissedPolicy::Skip, count).is_err());
    }
    assert_eq!(
        weekly(
            "2030-01-01T12:00:00",
            "Etc/UTC",
            Fold::Reject,
            MissedPolicy::RunOnce,
            32
        )
        .unwrap()
        .len(),
        32
    );
}
#[test]
fn cadence_mismatch_rejects_atomically_without_consuming_job_numbers() {
    let (r, mut s) = fixture(4);
    let path = r.path().join("scheduler/state.json");
    let dates = calendar::resolve_daily_bytes(
        "2030-01-01T12:00:00",
        "Etc/UTC",
        include_bytes!("../../../tests/fixtures/timezone/utc.tzif"),
        Fold::Reject,
        10,
        MissedPolicy::RunOnce,
        3,
    )
    .unwrap();
    let before = fs::read(&path).unwrap();
    let sequence = s.state.next_number;
    assert!(
        s.submit_recurring_series(admission(), dates, Cadence::Weekly)
            .is_err()
    );
    assert_eq!(fs::read(&path).unwrap(), before);
    assert_eq!(s.state.next_number, sequence);
    let dates = weekly(
        "2030-01-01T12:00:00",
        "Etc/UTC",
        Fold::Reject,
        MissedPolicy::RunOnce,
        3,
    )
    .unwrap();
    let first = s
        .submit_recurring_series(admission(), dates, Cadence::Weekly)
        .unwrap();
    let mut broken = s.state.clone();
    broken
        .jobs
        .get_mut(&(first + 1))
        .unwrap()
        .series
        .as_mut()
        .unwrap()
        .cadence = Some(Cadence::Daily);
    assert!(broken.validate().is_err());
    broken = s.state.clone();
    broken
        .jobs
        .get_mut(&first)
        .unwrap()
        .series
        .as_mut()
        .unwrap()
        .cadence = None;
    assert!(broken.validate().is_err());
    assert!(
        s.state
            .jobs
            .values()
            .all(|j| j.series.as_ref().unwrap().cadence == Some(Cadence::Weekly))
    );
}
#[test]
fn genuine_v8_daily_ledger_migrates_once_without_reinterpreting_admission_or_history() {
    let (r, mut s) = fixture(4);
    let path = r.path().join("scheduler/state.json");
    let dates = calendar::resolve_daily_bytes(
        "2030-01-01T12:00:00",
        "Etc/UTC",
        include_bytes!("../../../tests/fixtures/timezone/utc.tzif"),
        Fold::Reject,
        10,
        MissedPolicy::RunOnce,
        3,
    )
    .unwrap();
    let first = s.submit_series(admission(), dates).unwrap();
    s.cancel_pending(first).unwrap();
    let saved = s.state.clone();
    let token = s.review_series(first).unwrap().token;
    let mut legacy = serde_json::to_value(&saved).unwrap();
    legacy["version"] = serde_json::json!(8);
    for job in legacy["jobs"].as_object_mut().unwrap().values_mut() {
        job["series"].as_object_mut().unwrap().remove("cadence");
    }
    drop(s);
    crate::persistence::atomic_write(&path, &serde_json::to_vec(&legacy).unwrap(), 0o600).unwrap();
    let s = Scheduler::open(&r.path().join("scheduler")).unwrap();
    assert_eq!(s.state.version, super::super::VERSION);
    assert_eq!(s.state.jobs, saved.jobs);
    assert_eq!(s.state.resources, saved.resources);
    assert_eq!(s.state.next_number, saved.next_number);
    assert_ne!(s.review_series(first).unwrap().token, token);
    let bytes = fs::read(&path).unwrap();
    let token = s.review_series(first).unwrap().token;
    drop(s);
    let s = Scheduler::open(&r.path().join("scheduler")).unwrap();
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert_eq!(s.review_series(first).unwrap().token, token);
}
#[test]
fn mislabeled_v8_explicit_cadence_is_not_adopted_or_written() {
    for cadence in [Cadence::Daily, Cadence::Weekly] {
        let (r, mut s) = fixture(4);
        let dates = calendar::resolve_recurrence_bytes(
            "2030-01-01T12:00:00",
            "Etc/UTC",
            include_bytes!("../../../tests/fixtures/timezone/utc.tzif"),
            Fold::Reject,
            10,
            MissedPolicy::RunOnce,
            Recurrence { cadence, count: 3 },
        )
        .unwrap();
        s.submit_recurring_series(admission(), dates, cadence)
            .unwrap();
        let mut legacy = s.state.clone();
        legacy.version = 8;
        drop(s);
        let path = r.path().join("scheduler/state.json");
        let bytes = serde_json::to_vec(&legacy).unwrap();
        crate::persistence::atomic_write(&path, &bytes, 0o600).unwrap();
        assert!(Scheduler::open(&r.path().join("scheduler")).is_err());
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }
}
#[test]
fn weekly_recovery_review_and_skip_never_regenerate_or_retry_uncertain_member() {
    let (r, mut s) = fixture(4);
    let dates = weekly(
        "2030-01-01T12:00:00",
        "Etc/UTC",
        Fold::Reject,
        MissedPolicy::Skip,
        3,
    )
    .unwrap();
    let due = dates[0].due_utc;
    let second = dates[1].due_utc;
    let first = s
        .submit_recurring_series(admission(), dates, Cadence::Weekly)
        .unwrap();
    let original = s.state.clone();
    let review = s.review_series(first).unwrap();
    assert_eq!(s.claim_next_at(due).unwrap().unwrap().number, first);
    drop(s);
    let mut s = Scheduler::open(&r.path().join("scheduler")).unwrap();
    assert!(
        s.control_series(first, &review.token, SeriesAction::Cancel)
            .is_err()
    );
    let fresh = s.review_series(first).unwrap();
    assert!(!fresh.controllable());
    assert!(s.claim_next_at(due).is_err());
    s.acknowledge_interrupted(first).unwrap();
    let acknowledged = s.state.jobs[&first].clone();
    let review = s.review_series(first).unwrap();
    s.control_series(first, &review.token, SeriesAction::Hold)
        .unwrap();
    let held = s.review_series(first).unwrap();
    assert!(s.claim_next_at(second + 11).unwrap().is_none());
    assert_eq!(s.state.jobs[&(first + 1)].result, Some(JobResult::Missed));
    assert_eq!(s.state.jobs[&(first + 2)].state, JobState::Held);
    assert!(
        s.control_series(first, &held.token, SeriesAction::Release)
            .is_err()
    );
    let review = s.review_series(first).unwrap();
    assert_eq!(
        s.control_series(first, &review.token, SeriesAction::Cancel)
            .unwrap(),
        1
    );
    assert_eq!(s.state.jobs[&first], acknowledged);
    assert_eq!(s.state.next_number, original.next_number);
    assert_eq!(s.state.jobs.len(), 3);
    for n in first..first + 3 {
        assert_eq!(s.state.jobs[&n].series, original.jobs[&n].series);
        assert_eq!(s.state.jobs[&n].occurrence, original.jobs[&n].occurrence);
    }
    assert!(s.claim_next_at(second + 999999).unwrap().is_none());
}
