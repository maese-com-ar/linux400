//! Finite Linux integration budgets, not IBM CPUTIME/MAXTMPSTG/DFTWAIT.
use super::{ExecutionPolicy, invalid};
use std::io;
pub const DEFAULT_SECONDS: u64 = 30;
/// Preview host ceiling; opt-in only, no unlimited representation.
pub const MAX_SECONDS: u64 = 120;
pub fn default_seconds() -> u64 {
    DEFAULT_SECONDS
}
pub fn validate(seconds: u64) -> io::Result<()> {
    if !(1..=MAX_SECONDS).contains(&seconds) {
        return Err(invalid("Linux batch host execution seconds must be1..120"));
    }
    Ok(())
}
pub fn effective(seconds: u64, policy: Option<&ExecutionPolicy>) -> io::Result<u64> {
    validate(seconds)?;
    if let Some(policy) = policy {
        policy.validate()?;
        Ok(seconds.min(policy.elapsed_seconds))
    } else {
        Ok(seconds)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn host_budget_is_finite_and_never_raises_explicit_class_limit() {
        for value in [0, 121, u64::MAX] {
            assert!(validate(value).is_err());
        }
        for value in [1, 30, 45, 120] {
            assert_eq!(effective(value, None).unwrap(), value);
        }
        let reference = super::super::DefinitionRef {
            spec: "QGPL/BOUND".into(),
            id: "bound-id".into(),
            digest: "a".repeat(64),
        };
        let p = ExecutionPolicy {
            jobd: reference.clone(),
            class: reference,
            cpu_seconds: 1,
            memory_mb: 64,
            elapsed_seconds: 5,
            run_priority: None,
            aging_step: None,
            routing: None,
        };
        assert_eq!(effective(45, Some(&p)).unwrap(), 5);
        assert_eq!(effective(1, Some(&p)).unwrap(), 1);
    }
    #[test]
    fn captured_limit_and_legacy_default_survive_reopen_without_adoption() {
        use super::super::{
            Scheduler,
            calendar::Admission,
            tests::{context, fixture},
        };
        let (root, mut scheduler) = fixture(4);
        let admission = Admission {
            name: "LONG".into(),
            queue: "QBATCH".into(),
            command: "CALL PGM(QGPL/P)".into(),
            context: context(),
            priority: 50,
            policy: None,
            host_execution_seconds: 45,
        };
        let number = scheduler
            .submit_occurrence(admission.clone(), None)
            .unwrap();
        let before = scheduler.snapshot().unwrap().clone();
        let mut bad = admission;
        bad.host_execution_seconds = 0;
        assert!(scheduler.submit_occurrence(bad, None).is_err());
        assert_eq!(scheduler.snapshot().unwrap(), &before);
        let directory = root.path().join("scheduler");
        drop(scheduler);
        let scheduler = Scheduler::open(&directory).unwrap();
        assert_eq!(
            scheduler.snapshot().unwrap().jobs[&number].host_execution_seconds,
            45
        );
        let mut old = serde_json::to_value(scheduler.snapshot().unwrap()).unwrap();
        drop(scheduler);
        old["version"] = serde_json::json!(10);
        old["jobs"][number.to_string()]
            .as_object_mut()
            .unwrap()
            .remove("host_execution_seconds");
        crate::persistence::atomic_write(
            &directory.join("state.json"),
            &serde_json::to_vec(&old).unwrap(),
            0o600,
        )
        .unwrap();
        let scheduler = Scheduler::open(&directory).unwrap();
        assert_eq!(
            scheduler.snapshot().unwrap().jobs[&number].host_execution_seconds,
            30
        );
        assert_eq!(scheduler.snapshot().unwrap().version, super::super::VERSION);
    }
    #[test]
    fn old_schema_cannot_smuggle_extended_budget() {
        use super::super::{
            Scheduler,
            calendar::Admission,
            tests::{context, fixture},
        };
        let (root, mut scheduler) = fixture(4);
        scheduler
            .submit_occurrence(
                Admission {
                    name: "LONG".into(),
                    queue: "QBATCH".into(),
                    command: "CALL PGM(QGPL/P)".into(),
                    context: context(),
                    priority: 50,
                    policy: None,
                    host_execution_seconds: 45,
                },
                None,
            )
            .unwrap();
        let mut old = scheduler.snapshot().unwrap().clone();
        old.version = 10;
        drop(scheduler);
        let path = root.path().join("scheduler/state.json");
        let bytes = serde_json::to_vec(&old).unwrap();
        crate::persistence::atomic_write(&path, &bytes, 0o600).unwrap();
        assert!(Scheduler::open(path.parent().unwrap()).is_err());
        assert_eq!(std::fs::read(path).unwrap(), bytes);
    }
    #[test]
    fn old_scheduler_cannot_smuggle_extended_class_policy_and_current_recovers_exactly() {
        if crate::isolated_process_test(
            "scheduler::execution::tests::old_scheduler_cannot_smuggle_extended_class_policy_and_current_recovers_exactly",
        ) {
            return;
        }
        use super::super::{
            DefinitionRef, Scheduler,
            calendar::Admission,
            tests::{context, fixture},
        };
        let (root, mut s) = fixture(4);
        let reference = DefinitionRef {
            spec: "QGPL/LONG".into(),
            id: "long-id".into(),
            digest: "a".repeat(64),
        };
        s.submit_occurrence(
            Admission {
                name: "LONG".into(),
                queue: "QBATCH".into(),
                command: "CALL PGM(QGPL/P)".into(),
                context: context(),
                priority: 50,
                policy: Some(ExecutionPolicy {
                    jobd: reference.clone(),
                    class: reference,
                    cpu_seconds: 1,
                    memory_mb: 64,
                    elapsed_seconds: 45,
                    run_priority: None,
                    aging_step: None,
                    routing: None,
                }),
                host_execution_seconds: 45,
            },
            None,
        )
        .unwrap();
        let current = s.snapshot().unwrap().clone();
        drop(s);
        let directory = root.path().join("scheduler");
        let restored = Scheduler::open(&directory).unwrap();
        assert_eq!(restored.snapshot().unwrap(), &current);
        drop(restored);
        let mut old = current.clone();
        old.version = 11;
        let path = directory.join("state.json");
        let bytes = serde_json::to_vec(&old).unwrap();
        crate::persistence::atomic_write(&path, &bytes, 0o600).unwrap();
        assert!(Scheduler::open(&directory).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        old.jobs
            .values_mut()
            .next()
            .unwrap()
            .policy
            .as_mut()
            .unwrap()
            .elapsed_seconds = 30;
        crate::persistence::atomic_write(&path, &serde_json::to_vec(&old).unwrap(), 0o600).unwrap();
        let restored = Scheduler::open(&directory).unwrap();
        assert_eq!(restored.snapshot().unwrap().version, super::super::VERSION);
    }
}
