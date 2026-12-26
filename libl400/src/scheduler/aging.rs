//! Aging counts confirmed eligible dispatch opportunities, never wall-clock time.
use super::{ExecutionPolicy, ScheduledJob, invalid};
use std::io;

pub fn validate_step(value: Option<u16>) -> io::Result<()> {
    if value.is_some_and(|v| !(1..=1000).contains(&v)) {
        return Err(invalid("AGESTEP requires1..1000 or *NONE"));
    }
    Ok(())
}
pub fn parse(value: &str) -> io::Result<Option<u16>> {
    if value.eq_ignore_ascii_case("*NONE") {
        return Ok(None);
    }
    let step = value.parse().map_err(invalid)?;
    validate_step(Some(step))?;
    Ok(Some(step))
}
pub(crate) fn step(policy: Option<&ExecutionPolicy>) -> Option<u16> {
    policy.and_then(|p| p.aging_step)
}
pub(crate) fn initial(policy: Option<&ExecutionPolicy>) -> Option<u32> {
    step(policy).map(|_| 0)
}
pub fn credit_limit(priority: u8, step: u16) -> io::Result<u32> {
    if !(1..=99).contains(&priority) {
        return Err(invalid("JOBPTY requires1..99"));
    }
    validate_step(Some(step))?;
    Ok(u32::from(priority - 1) * u32::from(step))
}
pub fn effective_priority(priority: u8, step: Option<u16>, credit: Option<u32>) -> io::Result<u8> {
    if !(1..=99).contains(&priority) {
        return Err(invalid("JOBPTY requires1..99"));
    }
    match (step, credit) {
        (None, None) => Ok(priority),
        (Some(step), Some(credit)) if credit <= credit_limit(priority, step)? => {
            Ok(priority - (credit / u32::from(step)) as u8)
        }
        _ => Err(invalid("Inconsistent dispatch aging policy or credit")),
    }
}
pub(crate) fn validate_job(job: &ScheduledJob) -> io::Result<()> {
    effective_priority(job.priority, step(job.policy.as_ref()), job.dispatch_age).map(|_| ())
}
pub fn effective(job: &ScheduledJob) -> u8 {
    // Every mutation and reopen validates the policy, counter and base together.
    effective_priority(job.priority, step(job.policy.as_ref()), job.dispatch_age)
        .expect("validated dispatch aging")
}
pub(crate) fn lost_opportunity(job: &mut ScheduledJob) {
    if let (Some(step), Some(credit)) = (step(job.policy.as_ref()), job.dispatch_age.as_mut()) {
        let limit = credit_limit(job.priority, step).expect("validated dispatch aging");
        *credit = credit.saturating_add(1).min(limit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scheduler::{DefinitionRef, JobResult, Scheduler, tests::*};

    fn policy(step: u16) -> ExecutionPolicy {
        let reference = DefinitionRef {
            spec: "QGPL/DEF".into(),
            id: "id".into(),
            digest: "a".repeat(64),
        };
        ExecutionPolicy {
            jobd: reference.clone(),
            class: reference,
            cpu_seconds: 1,
            memory_mb: 64,
            elapsed_seconds: 1,
            run_priority: Some(99),
            aging_step: Some(step),
            routing: None,
        }
    }
    fn aged(s: &mut Scheduler, priority: u8, step: u16) -> u64 {
        s.submit_with_policy(
            "OLD",
            "QBATCH",
            "WRKSYSSTS",
            context(),
            priority,
            Some(policy(step)),
        )
        .unwrap()
    }
    // Trusted core fixture models a known launch failure; no OS process is faked.
    fn finish(s: &mut Scheduler, id: u64) {
        s.finish(id, JobResult::LaunchError("synthetic fixture".into()))
            .unwrap();
    }
    #[test]
    fn readiness_reads_do_not_award_aging_credit_or_consume_a_number() {
        let (r, mut s) = fixture(1);
        let low = aged(&mut s, 3, 1);
        let high = submit(&mut s, 1);
        let path = r.path().join("scheduler/state.json");
        let before = std::fs::read(&path).unwrap();
        for _ in 0..100 {
            assert!(s.claim_work_pending_at(0).unwrap());
        }
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert_eq!(s.state.jobs[&low].dispatch_age, Some(0));
        assert_eq!(s.claim_next_at(0).unwrap().unwrap().number, high);
        assert_eq!(s.state.jobs[&low].dispatch_age, Some(1));
        for _ in 0..100 {
            assert!(!s.claim_work_pending_at(0).unwrap());
        }
        assert_eq!(s.state.jobs[&low].dispatch_age, Some(1));
        finish(&mut s, high);
        assert!(s.claim_work_pending_at(0).unwrap());
        assert_eq!(s.claim_next_at(0).unwrap().unwrap().number, low);
        assert_eq!(s.state.next_number, high + 1);
    }
    #[test]
    fn bounds_quantum_atomic_claim_and_fifo_prevent_priority_starvation() {
        for p in 1..=99 {
            for step in [1, 2, 1000] {
                let limit = credit_limit(p, step).unwrap();
                assert_eq!(effective_priority(p, Some(step), Some(0)).unwrap(), p);
                assert_eq!(effective_priority(p, Some(step), Some(limit)).unwrap(), 1);
                assert!(effective_priority(p, Some(step), Some(limit + 1)).is_err());
            }
        }
        for v in ["0", "1001", "-1", "", "x"] {
            assert!(parse(v).is_err());
        }
        assert_eq!(parse("*NONE").unwrap(), None);
        assert!(effective_priority(3, None, Some(0)).is_err());
        assert!(effective_priority(3, Some(0), Some(0)).is_err());
        let (_r, mut s) = fixture(1);
        let old = aged(&mut s, 3, 1);
        let first = submit(&mut s, 1);
        let second = submit(&mut s, 1);
        let third = submit(&mut s, 1);
        for (winner, credit) in [(first, 1), (second, 2), (old, 2), (third, 2)] {
            assert_eq!(s.claim_next().unwrap().unwrap().number, winner);
            assert_eq!(s.state.jobs[&old].dispatch_age, Some(credit));
            assert_eq!(s.state.jobs[&old].priority, 3);
            assert_eq!(
                s.state.jobs[&old].policy.as_ref().unwrap().run_priority,
                Some(99)
            );
            assert!(s.claim_next().unwrap().is_none()); // occupied slot earns no credit
            finish(&mut s, winner);
        }
    }
    #[test]
    fn held_queue_and_inactive_subsystem_earn_no_credit() {
        let (_r, mut s) = fixture(2);
        let old = aged(&mut s, 3, 1);
        s.hold_pending(old, true).unwrap();
        let first = submit(&mut s, 1);
        assert_eq!(s.claim_next().unwrap().unwrap().number, first);
        finish(&mut s, first);
        assert_eq!(s.state.jobs[&old].dispatch_age, Some(0));
        s.hold_pending(old, false).unwrap();
        s.change(|state| {
            state.queues.get_mut("QBATCH").unwrap().held = true;
            Ok(())
        })
        .unwrap();
        assert!(s.claim_next().unwrap().is_none());
        s.change(|state| {
            state.queues.get_mut("QBATCH").unwrap().held = false;
            state.subsystems.get_mut("QBATCH").unwrap().active = false;
            Ok(())
        })
        .unwrap();
        assert!(s.claim_next().unwrap().is_none());
        assert_eq!(s.state.jobs[&old].dispatch_age, Some(0));
    }
    #[test]
    fn partial_credit_persists_and_uncertain_claim_blocks_without_replay() {
        let (r, mut s) = fixture(1);
        let old = aged(&mut s, 4, 2);
        let first = submit(&mut s, 1);
        assert_eq!(s.claim_next().unwrap().unwrap().number, first);
        assert_eq!(s.state.jobs[&old].dispatch_age, Some(1));
        drop(s);
        let mut s = Scheduler::open(&r.path().join("scheduler")).unwrap();
        assert_eq!(s.state.jobs[&old].dispatch_age, Some(1));
        assert_eq!(s.state.jobs[&first].result, Some(JobResult::Interrupted));
        assert!(s.claim_next().is_err());
        assert_eq!(s.state.jobs[&old].dispatch_age, Some(1));
        s.acknowledge_interrupted(first).unwrap();
        assert_eq!(s.claim_next().unwrap().unwrap().number, old);
        assert_eq!(s.state.jobs[&old].dispatch_age, Some(1));
    }
    #[test]
    fn legacy_cannot_smuggle_credit_or_policy_and_migrates_without_inventing_age() {
        let (r, mut s) = fixture(1);
        let old = aged(&mut s, 99, 1000);
        let dir = r.path().join("scheduler");
        let path = dir.join("state.json");
        let original = std::fs::read(&path).unwrap();
        drop(s);
        let value: serde_json::Value = serde_json::from_slice(&original).unwrap();
        for version in 1..=13 {
            let mut v = value.clone();
            v["version"] = version.into();
            let bytes = serde_json::to_vec(&v).unwrap();
            crate::persistence::atomic_write(&path, &bytes, 0o600).unwrap();
            assert!(
                Scheduler::open(&dir)
                    .err()
                    .unwrap()
                    .to_string()
                    .contains("Legacy scheduler schema cannot contain dispatch aging")
            );
            assert_eq!(std::fs::read(&path).unwrap(), bytes);
        }
        let mut v = value;
        v["version"] = 13.into();
        let j = &mut v["jobs"][old.to_string()];
        j.as_object_mut().unwrap().remove("dispatch_age");
        j["policy"].as_object_mut().unwrap().remove("aging_step");
        crate::persistence::atomic_write(&path, &serde_json::to_vec(&v).unwrap(), 0o600).unwrap();
        let s = Scheduler::open(&dir).unwrap();
        assert_eq!(s.state.version, super::super::VERSION);
        assert_eq!(s.state.jobs[&old].dispatch_age, None);
        assert_eq!(effective(&s.state.jobs[&old]), 99);
    }
    #[test]
    fn not_due_or_resource_blocked_candidates_do_not_age_when_another_job_claims() {
        use crate::scheduler::{QueueBinding, calendar, resources};
        let (_r, mut s) = fixture(8);
        let future = aged(&mut s, 3, 1);
        let occurrence = calendar::resolve_bytes(
            "2026-10-20T00:00:00",
            "Etc/UTC",
            include_bytes!("../../tests/fixtures/timezone/utc.tzif"),
            calendar::Fold::Reject,
            0,
            calendar::MissedPolicy::RunOnce,
        )
        .unwrap();
        let due = occurrence.due_utc;
        s.change(|state| {
            state.jobs.get_mut(&future).unwrap().occurrence = Some(occurrence);
            Ok(())
        })
        .unwrap();
        let first = submit(&mut s, 1);
        assert_eq!(s.claim_next_at(due - 1).unwrap().unwrap().number, first);
        finish(&mut s, first);
        assert_eq!(s.state.jobs[&future].dispatch_age, Some(0));
        s.cancel_pending(future).unwrap();
        s.bind_catalog_subsystem("QBATCH", "sbs-id").unwrap();
        s.bind_catalog_queue(
            "QBATCH",
            QueueBinding {
                queue: "QBATCH".into(),
                queue_id: "q-id".into(),
                subsystem: "QBATCH".into(),
                subsystem_id: "sbs-id".into(),
            },
        )
        .unwrap();
        s.set_resource_budget(
            resources::Scope::Queue,
            "QBATCH",
            Some(resources::Budget {
                declared_as_mb: 128,
            }),
        )
        .unwrap();
        let mut big = policy(1);
        big.memory_mb = 128;
        let blocked = s
            .submit_with_policy("BIG", "QBATCH", "WRKSYSSTS", context(), 3, Some(big))
            .unwrap();
        let active = aged(&mut s, 1, 1);
        let other = aged(&mut s, 1, 1);
        assert_eq!(s.claim_next().unwrap().unwrap().number, active);
        assert_eq!(s.state.jobs[&blocked].dispatch_age, Some(1));
        assert_eq!(s.claim_next().unwrap().unwrap().number, other);
        assert_eq!(s.state.jobs[&blocked].dispatch_age, Some(1)); // only64MiB left; BIG is ineligible
    }
    #[test]
    fn failed_durable_claim_poisons_without_awarding_an_unconfirmed_credit() {
        let (r, mut s) = fixture(1);
        let old = aged(&mut s, 3, 1);
        let first = submit(&mut s, 1);
        let path = r.path().join("scheduler/state.json");
        let saved = r.path().join("saved.json");
        std::fs::rename(&path, &saved).unwrap();
        std::fs::create_dir(&path).unwrap();
        assert!(s.claim_next().is_err());
        assert!(s.snapshot().is_err());
        assert!(s.claim_next().is_err());
        drop(s);
        std::fs::remove_dir(&path).unwrap();
        std::fs::rename(saved, &path).unwrap();
        let mut s = Scheduler::open(&r.path().join("scheduler")).unwrap();
        assert_eq!(s.state.jobs[&old].dispatch_age, Some(0));
        assert_eq!(s.claim_next().unwrap().unwrap().number, first);
        assert_eq!(s.state.jobs[&old].dispatch_age, Some(1));
    }
}
