//! Finite daily civil recurrence, expanded atomically once at admission. The
//! persistent job numbers/ordinals are the occurrence ledger, never tick-generated.
use super::*;
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeriesBinding {
    pub first_number: u64,
    pub ordinal: u16,
    pub count: u16,
}
pub(super) fn validate(state: &Snapshot) -> io::Result<()> {
    for job in state.jobs.values().filter(|j| j.series.is_some()) {
        let b = job.series.as_ref().unwrap();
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
            || first.name != job.name
            || first.command != job.command
            || first.queue != job.queue
            || first.context != job.context
            || first.priority != job.priority
            || first.policy != job.policy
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
            local = calendar::next_local(&local)?;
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
impl Scheduler {
    /// Trusted core: service resolves/authenticates original dependencies once;
    /// every worker must still revalidate current authority before its own CALL.
    pub fn submit_series(
        &mut self,
        admission: calendar::Admission,
        occurrences: Vec<calendar::Occurrence>,
    ) -> io::Result<u64> {
        if !(2..=32).contains(&occurrences.len()) {
            return Err(invalid("Daily COUNT requires2..32"));
        }
        self.change(|state| {
            resources::admission(state, &admission.queue, admission.policy.as_ref())?;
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
                        policy: admission.policy.clone(),
                        binding: state.catalog_queues.get(&admission.queue).cloned(),
                        occurrence: Some(occurrence),
                        series: Some(SeriesBinding {
                            first_number,
                            ordinal,
                            count,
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
        }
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
        assert_eq!(migrated.snapshot().unwrap().version, 8);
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
