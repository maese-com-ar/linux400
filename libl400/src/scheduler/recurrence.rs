//! Finite daily civil recurrence, expanded atomically once at admission. The
//! persistent job numbers/ordinals are the occurrence ledger, never tick-generated.
use super::*;
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeriesBinding {
    pub first_number: u64,
    pub ordinal: u16,
    pub count: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cadence: Option<calendar::Cadence>,
}
pub(super) fn validate(state: &Snapshot) -> io::Result<()> {
    for job in state.jobs.values().filter(|j| j.series.is_some()) {
        let b = job.series.as_ref().unwrap();
        let cadence = b
            .cadence
            .ok_or_else(|| invalid("Current recurrence lacks explicit cadence"))?;
        if b.first_number.checked_add(u64::from(b.count)).is_none()
            || !(2..=32).contains(&b.count)
            || b.ordinal == 0
            || b.ordinal > b.count
            || b.first_number.checked_add(u64::from(b.ordinal - 1)) != Some(job.number)
        {
            return Err(invalid("Invalid durable recurrence ordinal"));
        }
        let first = state
            .jobs
            .get(&b.first_number)
            .ok_or_else(|| invalid("Incomplete recurrence ledger"))?;
        let fb = first
            .series
            .as_ref()
            .ok_or_else(|| invalid("Missing recurrence origin"))?;
        if fb.first_number != b.first_number
            || fb.ordinal != 1
            || fb.count != b.count
            || fb.cadence != b.cadence
            || first.name != job.name
            || first.command != job.command
            || first.queue != job.queue
            || first.context != job.context
            || first.priority != job.priority
            || first.policy != job.policy
            || first.host_execution_seconds != job.host_execution_seconds
            || first.binding != job.binding
        {
            return Err(invalid("Recurrence admission changed"));
        }
        let start = first
            .occurrence
            .as_ref()
            .ok_or_else(|| invalid("Recurrence lacks calendar"))?;
        let o = job
            .occurrence
            .as_ref()
            .ok_or_else(|| invalid("Recurrence lacks occurrence"))?;
        let mut local = start.local.clone();
        for _ in 1..b.ordinal {
            local = cadence.next_local(&local)?;
        }
        if o.local != local
            || o.timezone != start.timezone
            || o.timezone_digest != start.timezone_digest
            || o.grace_seconds != start.grace_seconds
            || o.missed != start.missed
        {
            return Err(invalid("Recurrence temporal provenance changed"));
        }
        if b.ordinal > 1 {
            let previous = state
                .jobs
                .get(&(job.number - 1))
                .ok_or_else(|| invalid("Incomplete recurrence ledger"))?;
            let pb = previous
                .series
                .as_ref()
                .ok_or_else(|| invalid("Incomplete recurrence ledger"))?;
            if pb.first_number != b.first_number
                || pb.count != b.count
                || pb.ordinal != b.ordinal - 1
                || previous
                    .occurrence
                    .as_ref()
                    .is_none_or(|p| p.due_utc >= o.due_utc)
            {
                return Err(invalid("Duplicate or unordered recurrence occurrence"));
            }
        }
        if b.ordinal == 1 {
            for ordinal in 1..=b.count {
                let member = state
                    .jobs
                    .get(&(b.first_number + u64::from(ordinal - 1)))
                    .and_then(|j| j.series.as_ref());
                if member.is_none_or(|m| {
                    m.first_number != b.first_number || m.ordinal != ordinal || m.count != b.count
                }) {
                    return Err(invalid("Incomplete recurrence ledger"));
                }
            }
        }
    }
    Ok(())
}
/// A review is bound to the private store identity and every admission/state.
/// It is not an authorization credential. Service callers must authorize anew.
#[derive(Clone, Debug)]
pub struct SeriesReview {
    pub token: String,
    pub members: Vec<ScheduledJob>,
}
#[derive(Clone, Copy, Debug)]
pub enum SeriesAction {
    Hold,
    Release,
    Cancel,
}
fn members(state: &Snapshot, first: u64) -> io::Result<Vec<ScheduledJob>> {
    validate(state)?;
    let binding = state
        .jobs
        .get(&first)
        .and_then(|j| j.series.as_ref())
        .filter(|b| b.first_number == first && b.ordinal == 1)
        .ok_or_else(|| invalid("Original series number required"))?;
    Ok((0..u64::from(binding.count))
        .map(|i| state.jobs[&(first + i)].clone())
        .collect())
}
fn token(identity: [u64; 6], jobs: &[ScheduledJob]) -> io::Result<String> {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    hash.update(b"linux400-series-review-v1\0");
    for value in identity {
        hash.update(value.to_be_bytes());
    }
    hash.update(serde_json::to_vec(jobs).map_err(invalid)?);
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}
fn pending(job: &ScheduledJob) -> bool {
    matches!(job.state, JobState::Queued | JobState::Held)
}
fn uncertain(job: &ScheduledJob) -> bool {
    job.state.consumes_slot()
        || (job.state == JobState::Interrupted
            && job.result != Some(JobResult::InterruptedAcknowledged))
}
impl SeriesReview {
    pub fn pending_count(&self) -> usize {
        self.members.iter().filter(|j| pending(j)).count()
    }
    pub fn controllable(&self) -> bool {
        self.pending_count() > 0 && !self.members.iter().any(uncertain)
    }
}
impl Scheduler {
    pub(super) fn series_store_identity(&self) -> io::Result<[u64; 6]> {
        use std::os::unix::fs::MetadataExt;
        self.healthy()?;
        let m = std::fs::symlink_metadata(&self.directory)?;
        let state = std::fs::symlink_metadata(self.directory.join("state.json"))?;
        Ok([
            m.dev(),
            m.ino(),
            state.dev(),
            state.ino(),
            state.ctime() as u64,
            state.ctime_nsec() as u64,
        ])
    }
    pub fn review_series(&self, first: u64) -> io::Result<SeriesReview> {
        let identity = self.series_store_identity()?;
        let members = members(&self.state, first)?;
        Ok(SeriesReview {
            token: token(identity, &members)?,
            members,
        })
    }
    /// All-or-nothing pending-only control. Never signals, regenerates or erases.
    pub fn control_series(
        &mut self,
        first: u64,
        review: &str,
        action: SeriesAction,
    ) -> io::Result<usize> {
        let identity = self.series_store_identity()?;
        if review.len() != 64
            || !review
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(invalid("Exact series REVIEW required"));
        }
        self.change(|state| {
            let cohort = members(state, first)?;
            if token(identity, &cohort)? != review {
                return Err(invalid("Series changed since review"));
            }
            if cohort.iter().any(uncertain) || !cohort.iter().any(pending) {
                return Err(invalid(
                    "Series has active/uncertain members or no pending work",
                ));
            }
            let mut changed = 0;
            for original in cohort.iter().filter(|j| pending(j)) {
                let job = state.jobs.get_mut(&original.number).unwrap();
                let target = match action {
                    SeriesAction::Hold => JobState::Held,
                    SeriesAction::Release => JobState::Queued,
                    SeriesAction::Cancel => JobState::Cancelled,
                };
                if job.state != target {
                    job.state = target;
                    if matches!(action, SeriesAction::Cancel) {
                        job.result = Some(JobResult::Cancelled);
                    }
                    changed += 1;
                }
            }
            Ok(changed)
        })
    }
    /// Trusted core: service resolves/authenticates original dependencies once;
    /// every worker must still revalidate current authority before its own CALL.
    pub fn submit_series(
        &mut self,
        admission: calendar::Admission,
        occurrences: Vec<calendar::Occurrence>,
    ) -> io::Result<u64> {
        self.submit_recurring_series(admission, occurrences, calendar::Cadence::Daily)
    }
    pub fn submit_recurring_series(
        &mut self,
        admission: calendar::Admission,
        occurrences: Vec<calendar::Occurrence>,
        cadence: calendar::Cadence,
    ) -> io::Result<u64> {
        if !(2..=32).contains(&occurrences.len()) {
            return Err(invalid("Finite recurrence COUNT requires2..32"));
        }
        self.change(|state| {
            resources::admission(
                state,
                &admission.queue,
                &admission.context,
                admission.policy.as_ref(),
            )?;
            let first_number = state.next_number;
            let count = occurrences.len() as u16;
            state.next_number = first_number
                .checked_add(u64::from(count))
                .ok_or_else(|| invalid("Job sequence exhausted"))?;
            for (index, occurrence) in occurrences.into_iter().enumerate() {
                let ordinal = index as u16 + 1;
                let number = first_number + u64::from(ordinal - 1);
                state.jobs.insert(
                    number,
                    ScheduledJob {
                        number,
                        name: admission.name.clone(),
                        queue: admission.queue.clone(),
                        context: admission.context.clone(),
                        command: admission.command.clone(),
                        priority: admission.priority,
                        dispatch_age: super::aging::initial(admission.policy.as_ref()),
                        policy: admission.policy.clone(),
                        host_execution_seconds: admission.host_execution_seconds,
                        binding: state.catalog_queues.get(&admission.queue).cloned(),
                        occurrence: Some(occurrence),
                        cursor: None,
                        series: Some(SeriesBinding {
                            first_number,
                            ordinal,
                            count,
                            cadence: Some(cadence),
                        }),
                        state: JobState::Queued,
                        process: None,
                        result: None,
                    },
                );
            }
            Ok(first_number)
        })
    }
}
#[cfg(test)]
mod tests {
    use super::super::tests::{context, fixture};
    use super::*;
    use calendar::{Fold, MissedPolicy};
    fn daily(
        local: &str,
        zone: &str,
        count: u16,
        fold: Fold,
        missed: MissedPolicy,
    ) -> Vec<calendar::Occurrence> {
        let b: &[u8] = if zone == "Etc/UTC" {
            include_bytes!("../../tests/fixtures/timezone/utc.tzif")
        } else {
            include_bytes!("../../tests/fixtures/timezone/new-york.tzif")
        };
        calendar::resolve_daily_bytes(local, zone, b, fold, 10, missed, count).unwrap()
    }
    fn admission() -> calendar::Admission {
        calendar::Admission {
            name: "DAILY".into(),
            queue: "QBATCH".into(),
            command: "CALL PGM(QGPL/TEST)".into(),
            context: context(),
            priority: 50,
            policy: None,
            host_execution_seconds: execution::DEFAULT_SECONDS,
        }
    }
    #[test]
    fn finite_series_captures_same_host_limit_and_rejects_member_drift() {
        let (_root, mut scheduler) = fixture(4);
        let mut a = admission();
        a.host_execution_seconds = 45;
        let dates = daily(
            "2030-01-01T00:00:00",
            "Etc/UTC",
            3,
            Fold::Reject,
            MissedPolicy::RunOnce,
        );
        let id = scheduler.submit_series(a, dates).unwrap();
        assert!(
            scheduler
                .state
                .jobs
                .values()
                .all(|j| j.host_execution_seconds == 45)
        );
        let mut corrupt = scheduler.state.clone();
        corrupt
            .jobs
            .get_mut(&(id + 1))
            .unwrap()
            .host_execution_seconds = 30;
        assert!(corrupt.validate().is_err());
    }
    fn controlled() -> (tempfile::TempDir, Scheduler, u64, i64) {
        let (r, mut s) = fixture(4);
        let dates = daily(
            "2030-01-01T00:00:00",
            "Etc/UTC",
            3,
            Fold::Reject,
            MissedPolicy::RunOnce,
        );
        let due = dates[0].due_utc;
        let first = s.submit_series(admission(), dates).unwrap();
        (r, s, first, due)
    }
    #[test]
    fn reviewed_pending_controls_are_atomic_and_preserve_admissions_and_terminal_history() {
        let (_r, mut s, first, due) = controlled();
        s.claim_next_at(due).unwrap().unwrap();
        s.finish(
            first,
            JobResult::LaunchError("synthetic admission failure".into()),
        )
        .unwrap();
        let before = s.state.clone();
        let review = s.review_series(first).unwrap();
        assert_eq!(review.pending_count(), 2);
        assert!(review.controllable());
        assert_eq!(
            s.control_series(first, &review.token, SeriesAction::Hold)
                .unwrap(),
            2
        );
        assert_eq!(s.state.jobs[&first], before.jobs[&first]);
        assert!(
            s.control_series(first, &review.token, SeriesAction::Cancel)
                .is_err()
        );
        let held = s.review_series(first).unwrap();
        assert_eq!(
            s.control_series(first, &held.token, SeriesAction::Release)
                .unwrap(),
            2
        );
        assert!(
            s.control_series(first, &review.token, SeriesAction::Cancel)
                .is_err()
        );
        let fresh = s.review_series(first).unwrap();
        assert_eq!(
            s.control_series(first, &fresh.token, SeriesAction::Cancel)
                .unwrap(),
            2
        );
        for n in first + 1..first + 3 {
            let mut expected = before.jobs[&n].clone();
            expected.state = JobState::Cancelled;
            expected.result = Some(JobResult::Cancelled);
            assert_eq!(s.state.jobs[&n], expected);
        }
        assert_eq!(s.state.next_number, before.next_number);
        assert!(!s.review_series(first).unwrap().controllable());
        assert!(
            s.control_series(
                first,
                &s.review_series(first).unwrap().token,
                SeriesAction::Release
            )
            .is_err()
        );
        assert!(s.claim_next_at(due + 999999).unwrap().is_none());
    }
    #[test]
    fn stale_member_change_active_claim_and_recovery_cannot_partially_control_series() {
        let (r, mut s, first, due) = controlled();
        let token = s.review_series(first).unwrap().token;
        s.hold_pending(first + 1, true).unwrap();
        let path = r.path().join("scheduler/state.json");
        let before = fs::read(&path).unwrap();
        assert!(
            s.control_series(first, &token, SeriesAction::Cancel)
                .is_err()
        );
        assert_eq!(fs::read(&path).unwrap(), before);
        s.hold_pending(first + 1, false).unwrap();
        let review = s.review_series(first).unwrap();
        s.claim_next_at(due).unwrap().unwrap();
        assert!(
            s.control_series(first, &review.token, SeriesAction::Hold)
                .is_err()
        );
        let active = s.review_series(first).unwrap();
        assert!(!active.controllable());
        let before = fs::read(&path).unwrap();
        assert!(
            s.control_series(first, &active.token, SeriesAction::Cancel)
                .is_err()
        );
        assert_eq!(fs::read(&path).unwrap(), before);
        drop(s);
        let mut s = Scheduler::open(&r.path().join("scheduler")).unwrap();
        assert_ne!(s.review_series(first).unwrap().token, active.token);
        let recovered = s.review_series(first).unwrap();
        assert!(!recovered.controllable());
        assert!(
            s.control_series(first, &recovered.token, SeriesAction::Release)
                .is_err()
        );
        s.acknowledge_interrupted(first).unwrap();
        let ack = s.state.jobs[&first].clone();
        let reviewed = s.review_series(first).unwrap();
        s.control_series(first, &reviewed.token, SeriesAction::Cancel)
            .unwrap();
        assert_eq!(s.state.jobs[&first], ack);
        assert!(s.claim_next_at(due + 999999).unwrap().is_none());
    }
    #[test]
    fn reviewed_pending_restart_is_stable_but_token_cannot_cross_private_stores() {
        let (r, s, first, _) = controlled();
        let reviewed = s.review_series(first).unwrap();
        let bytes = fs::read(r.path().join("scheduler/state.json")).unwrap();
        drop(s);
        let mut s = Scheduler::open(&r.path().join("scheduler")).unwrap();
        assert_eq!(s.review_series(first).unwrap().token, reviewed.token);
        let other = tempfile::tempdir().unwrap();
        let directory = other.path().join("scheduler");
        drop(Scheduler::open(&directory).unwrap());
        crate::persistence::atomic_write(&directory.join("state.json"), &bytes, 0o600).unwrap();
        let mut copied = Scheduler::open(&directory).unwrap();
        assert_ne!(copied.review_series(first).unwrap().token, reviewed.token);
        assert!(
            copied
                .control_series(first, &reviewed.token, SeriesAction::Cancel)
                .is_err()
        );
        assert_eq!(fs::read(directory.join("state.json")).unwrap(), bytes);
        assert!(s.review_series(first + 1).is_err());
        assert!(s.review_series(0).is_err());
        assert!(
            s.control_series(first, "bad", SeriesAction::Cancel)
                .is_err()
        );
        s.control_series(first, &reviewed.token, SeriesAction::Hold)
            .unwrap();
    }
    #[test]
    fn concurrent_reviewed_controls_have_one_winner_and_never_duplicate_members() {
        use std::sync::{Arc, Barrier, Mutex};
        let (_r, s, first, _) = controlled();
        let review = s.review_series(first).unwrap().token;
        let store = Arc::new(Mutex::new(s));
        let barrier = Arc::new(Barrier::new(2));
        let handles: Vec<_> = [SeriesAction::Hold, SeriesAction::Cancel]
            .into_iter()
            .map(|action| {
                let store = store.clone();
                let barrier = barrier.clone();
                let review = review.clone();
                std::thread::spawn(move || {
                    barrier.wait();
                    store.lock().unwrap().control_series(first, &review, action)
                })
            })
            .collect();
        let results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
        assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
        let store = store.lock().unwrap();
        assert_eq!(store.state.jobs.len(), 3);
        assert_eq!(store.state.next_number, first + 3);
        assert!(
            store
                .state
                .jobs
                .values()
                .all(|j| j.state == store.state.jobs[&first].state)
        );
        validate(&store.state).unwrap();
    }
    #[test]
    fn civil_daily_dst_preserves_wall_time_not_86400_second_intervals() {
        let spring = daily(
            "2026-03-07T03:30:00",
            "America/New_York",
            3,
            Fold::Reject,
            MissedPolicy::RunOnce,
        );
        assert_eq!(spring[1].due_utc - spring[0].due_utc, 23 * 3600);
        assert_eq!(spring[2].due_utc - spring[1].due_utc, 86400);
        assert!(
            spring.iter().all(|o| o.local.ends_with("T03:30:00")
                && o.timezone_digest == spring[0].timezone_digest)
        );
        let fall = daily(
            "2026-10-31T03:30:00",
            "America/New_York",
            3,
            Fold::Reject,
            MissedPolicy::RunOnce,
        );
        assert_eq!(fall[1].due_utc - fall[0].due_utc, 25 * 3600);
        let first = daily(
            "2026-10-31T01:30:00",
            "America/New_York",
            3,
            Fold::First,
            MissedPolicy::RunOnce,
        );
        let last = daily(
            "2026-10-31T01:30:00",
            "America/New_York",
            3,
            Fold::Last,
            MissedPolicy::RunOnce,
        );
        assert_eq!(first[0], last[0]);
        assert_eq!(last[1].due_utc - first[1].due_utc, 3600);
        assert_eq!(first[2], last[2]);
    }
    #[test]
    fn gap_ambiguity_count_and_year_end_fail_closed_without_partial_series() {
        let b = include_bytes!("../../tests/fixtures/timezone/new-york.tzif");
        for (local, fold) in [
            ("2026-03-07T02:30:00", Fold::First),
            ("2026-10-31T01:30:00", Fold::Reject),
        ] {
            assert!(
                calendar::resolve_daily_bytes(
                    local,
                    "America/New_York",
                    b,
                    fold,
                    0,
                    MissedPolicy::Skip,
                    3
                )
                .is_err()
            );
        }
        let b = include_bytes!("../../tests/fixtures/timezone/utc.tzif");
        for count in [0, 1, 33, u16::MAX] {
            assert!(
                calendar::resolve_daily_bytes(
                    "2026-01-01T00:00:00",
                    "Etc/UTC",
                    b,
                    Fold::Reject,
                    0,
                    MissedPolicy::RunOnce,
                    count
                )
                .is_err()
            );
        }
        assert!(
            calendar::resolve_daily_bytes(
                "2099-12-31T00:00:00",
                "Etc/UTC",
                b,
                Fold::Reject,
                0,
                MissedPolicy::RunOnce,
                2
            )
            .is_err()
        );
        let leap = daily(
            "2024-02-28T12:00:00",
            "Etc/UTC",
            3,
            Fold::Reject,
            MissedPolicy::RunOnce,
        );
        assert_eq!(leap[1].local, "2024-02-29T12:00:00");
        assert_eq!(leap[2].local, "2024-03-01T12:00:00");
    }
    #[test]
    fn restart_clock_jumps_claim_once_and_reconciliation_preserves_complete_ledger() {
        let (r, mut s) = fixture(4);
        let occurrences = daily(
            "2026-10-09T12:00:00",
            "Etc/UTC",
            3,
            Fold::Reject,
            MissedPolicy::RunOnce,
        );
        let due = occurrences[0].due_utc;
        let first = s.submit_series(admission(), occurrences.clone()).unwrap();
        let original = s.snapshot().unwrap().clone();
        assert_eq!(original.next_number, first + 3);
        assert!(s.claim_next_at(due - 1).unwrap().is_none());
        assert_eq!(s.claim_next_at(due).unwrap().unwrap().number, first);
        assert!(s.claim_next_at(due - 1).unwrap().is_none());
        drop(s);
        let mut s = Scheduler::open(&r.path().join("scheduler")).unwrap();
        assert!(s.claim_next_at(due + 999999).is_err());
        s.acknowledge_interrupted(first).unwrap();
        for n in [first + 1, first + 2] {
            assert_eq!(s.claim_next_at(due + 999999).unwrap().unwrap().number, n);
            s.finish(
                n,
                JobResult::LaunchError("controlled before effects".into()),
            )
            .unwrap();
        }
        assert!(s.claim_next_at(due + 999999).unwrap().is_none());
        assert_eq!(s.snapshot().unwrap().next_number, first + 3);
        for (i, o) in occurrences.into_iter().enumerate() {
            let n = first + i as u64;
            assert_eq!(s.snapshot().unwrap().jobs[&n].occurrence, Some(o));
            assert_eq!(
                s.snapshot().unwrap().jobs[&n].series,
                original.jobs[&n].series
            );
        }
        drop(s);
        let mut s = Scheduler::open(&r.path().join("scheduler")).unwrap();
        assert!(s.claim_next_at(due + 999999).unwrap().is_none());
    }
    #[test]
    fn readiness_observes_future_due_and_missed_held_without_mutating_calendar_state() {
        let (r, mut s) = fixture(4);
        let occurrences = daily(
            "2026-10-09T12:00:00",
            "Etc/UTC",
            2,
            Fold::Reject,
            MissedPolicy::Skip,
        );
        let due = occurrences[0].due_utc;
        let first = s.submit_series(admission(), occurrences).unwrap();
        let path = r.path().join("scheduler/state.json");
        let before = std::fs::read(&path).unwrap();
        assert!(!s.claim_work_pending_at(due - 1).unwrap());
        assert!(s.claim_work_pending_at(due).unwrap());
        assert_eq!(std::fs::read(&path).unwrap(), before);
        s.hold_pending(first, true).unwrap();
        let before = std::fs::read(&path).unwrap();
        assert!(!s.claim_work_pending_at(due + 10).unwrap());
        assert!(s.claim_work_pending_at(due + 11).unwrap());
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert!(s.claim_next_at(due + 11).unwrap().is_none());
        assert_eq!(s.state.jobs[&first].result, Some(JobResult::Missed));
        assert!(!s.claim_work_pending_at(due + 11).unwrap());
        assert_eq!(s.state.jobs[&(first + 1)].state, JobState::Queued);
        assert_eq!(s.state.next_number, first + 2);
    }
    #[test]
    fn missed_series_expires_only_due_pending_members_and_never_replays_held() {
        let (r, mut s) = fixture(4);
        let o = daily(
            "2026-10-09T12:00:00",
            "Etc/UTC",
            3,
            Fold::Reject,
            MissedPolicy::Skip,
        );
        let due = o[0].due_utc;
        let first = s.submit_series(admission(), o).unwrap();
        s.hold_pending(first, true).unwrap();
        assert!(s.claim_next_at(due + 10).unwrap().is_none());
        assert!(s.claim_next_at(due + 11).unwrap().is_none());
        assert_eq!(
            s.snapshot().unwrap().jobs[&first].result,
            Some(JobResult::Missed)
        );
        assert_eq!(
            s.snapshot().unwrap().jobs[&(first + 1)].state,
            JobState::Queued
        );
        drop(s);
        let mut s = Scheduler::open(&r.path().join("scheduler")).unwrap();
        assert!(s.claim_next_at(due - 1).unwrap().is_none());
        assert!(s.claim_next_at(due + 3 * 86400).unwrap().is_none());
        for n in first..first + 3 {
            assert_eq!(
                s.snapshot().unwrap().jobs[&n].result,
                Some(JobResult::Missed)
            );
            assert!(s.snapshot().unwrap().jobs[&n].process.is_none());
        }
        assert_eq!(s.snapshot().unwrap().next_number, first + 3);
    }
    #[test]
    fn corrupt_duplicate_incomplete_or_changed_admission_is_rejected_atomically() {
        let (r, mut s) = fixture(4);
        let o = daily(
            "2026-10-09T12:00:00",
            "Etc/UTC",
            3,
            Fold::Reject,
            MissedPolicy::RunOnce,
        );
        let first = s.submit_series(admission(), o.clone()).unwrap();
        let before = fs::read(r.path().join("scheduler/state.json")).unwrap();
        let mut bad = o;
        bad[1] = bad[0].clone();
        assert!(s.submit_series(admission(), bad).is_err());
        assert_eq!(
            fs::read(r.path().join("scheduler/state.json")).unwrap(),
            before
        );
        let saved = s.snapshot().unwrap().clone();
        for change in 0..4 {
            let mut broken = saved.clone();
            match change {
                0 => {
                    broken.jobs.remove(&(first + 2));
                }
                1 => {
                    broken
                        .jobs
                        .get_mut(&(first + 1))
                        .unwrap()
                        .series
                        .as_mut()
                        .unwrap()
                        .ordinal = 1
                }
                2 => broken.jobs.get_mut(&(first + 1)).unwrap().context.uid += 1,
                _ => {
                    broken
                        .jobs
                        .get_mut(&first)
                        .unwrap()
                        .series
                        .as_mut()
                        .unwrap()
                        .first_number = u64::MAX
                }
            };
            assert!(broken.validate().is_err());
        }
        let mut legacy = saved;
        legacy.version = 7;
        drop(s);
        fs::write(
            r.path().join("scheduler/state.json"),
            serde_json::to_vec(&legacy).unwrap(),
        )
        .unwrap();
        assert!(Scheduler::open(&r.path().join("scheduler")).is_err());
        // A genuine v7 store has independently admitted one-shot jobs, no ledger.
        for job in legacy.jobs.values_mut() {
            job.series = None;
        }
        fs::write(
            r.path().join("scheduler/state.json"),
            serde_json::to_vec(&legacy).unwrap(),
        )
        .unwrap();
        let migrated = Scheduler::open(&r.path().join("scheduler")).unwrap();
        assert_eq!(migrated.snapshot().unwrap().version, super::VERSION);
        assert_eq!(migrated.snapshot().unwrap().jobs, legacy.jobs);
        assert_eq!(migrated.snapshot().unwrap().resources, legacy.resources);
    }
    #[test]
    fn atomic_series_admission_and_budgeted_claim_preserve_class_and_both_scopes() {
        let (_r, mut s) = fixture(4);
        s.bind_catalog_subsystem("QBATCH", "sid").unwrap();
        s.bind_catalog_queue(
            "QBATCH",
            QueueBinding {
                queue: "QBATCH".into(),
                queue_id: "qid".into(),
                subsystem: "QBATCH".into(),
                subsystem_id: "sid".into(),
            },
        )
        .unwrap();
        for scope in [resources::Scope::Queue, resources::Scope::Subsystem] {
            s.set_resource_budget(
                scope,
                "QBATCH",
                Some(resources::Budget { declared_as_mb: 64 }),
            )
            .unwrap();
        }
        let o = daily(
            "2026-10-09T12:00:00",
            "Etc/UTC",
            3,
            Fold::Reject,
            MissedPolicy::RunOnce,
        );
        let due = o[2].due_utc;
        let next = s.snapshot().unwrap().next_number;
        assert!(s.submit_series(admission(), o.clone()).is_err());
        assert_eq!(s.snapshot().unwrap().next_number, next);
        let mut a = admission();
        let r = DefinitionRef {
            spec: "QGPL/D".into(),
            id: "id".into(),
            digest: "a".repeat(64),
        };
        a.policy = Some(ExecutionPolicy {
            jobd: r.clone(),
            class: r,
            cpu_seconds: 1,
            memory_mb: 64,
            elapsed_seconds: 1,
            run_priority: None,
            aging_step: None,
            routing: None,
        });
        let first = s.submit_series(a, o).unwrap();
        for n in first..first + 3 {
            assert_eq!(s.claim_next_at(due).unwrap().unwrap().number, n);
            assert!(s.claim_next_at(due).unwrap().is_none());
            assert_eq!(
                resources::usage(s.snapshot().unwrap(), resources::Scope::Subsystem, "QBATCH")
                    .unwrap()
                    .declared_as_mb,
                64
            );
            s.finish(n, JobResult::LaunchError("controlled before effect".into()))
                .unwrap();
        }
        assert!(s.claim_next_at(due).unwrap().is_none());
    }
}
#[cfg(test)]
mod weekly_tests;
