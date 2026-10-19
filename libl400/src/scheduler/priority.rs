//! Bounded runtime execution priority, separate from JOBPTY dispatch ordering.
use std::io;

pub fn validate(priority: Option<u8>) -> io::Result<()> {
    if priority.is_some_and(|p| !(1..=99).contains(&p)) {
        return Err(super::invalid(
            "RUNPTY requires 1..99 or inherited priority",
        ));
    }
    Ok(())
}

pub fn parse(value: &str) -> io::Result<Option<u8>> {
    if value.eq_ignore_ascii_case("*INHERIT") {
        return Ok(None);
    }
    let priority = value.parse().map_err(super::invalid)?;
    validate(Some(priority))?;
    Ok(Some(priority))
}

/// Fair-policy Linux nice target, always within the normal/deprioritized range.
pub fn linux_nice(priority: u8) -> io::Result<i32> {
    validate(Some(priority))?;
    Ok(((i32::from(priority) - 1) * 19 + 97) / 98)
}

pub(crate) fn current_nice() -> io::Result<i32> {
    // The syscall returns20-nice, avoiding libc getpriority's legitimate -1/errno ambiguity.
    let raw = unsafe { libc::syscall(libc::SYS_getpriority, libc::PRIO_PROCESS, 0) };
    if raw < 0 {
        return Err(io::Error::last_os_error());
    }
    if !(1..=40).contains(&raw) {
        return Err(io::Error::from_raw_os_error(libc::EIO));
    }
    Ok(20 - raw as i32)
}

fn fair_policy() -> io::Result<()> {
    let policy = unsafe { libc::sched_getscheduler(0) };
    if policy < 0 {
        return Err(io::Error::last_os_error());
    }
    if policy != libc::SCHED_OTHER && policy != libc::SCHED_BATCH {
        return Err(io::Error::from_raw_os_error(libc::ENOTSUP));
    }
    Ok(())
}

/// Read-only parent check; the post-fork check remains authoritative.
pub(crate) fn preflight(target: i32) -> io::Result<()> {
    fair_policy().map_err(|_| super::invalid("RUNPTY requires a Linux fair scheduling policy"))?;
    if current_nice()? > target {
        return Err(super::invalid(
            "RUNPTY would raise inherited kernel priority; no privileged boost",
        ));
    }
    Ok(())
}

/// For the post-fork child only. Syscalls/errno values, no allocation or policy change.
pub(crate) fn apply_in_child(target: i32) -> io::Result<()> {
    if !(0..=19).contains(&target) {
        return Err(io::Error::from_raw_os_error(libc::EINVAL));
    }
    fair_policy()?;
    if current_nice()? > target {
        return Err(io::Error::from_raw_os_error(libc::EPERM));
    }
    if unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, target) } != 0 {
        return Err(io::Error::last_os_error());
    }
    if current_nice()? != target {
        return Err(io::Error::from_raw_os_error(libc::EIO));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn policy() -> super::super::ExecutionPolicy {
        let reference = super::super::DefinitionRef {
            spec: "QGPL/BOUND".into(),
            id: "class-id".into(),
            digest: "a".repeat(64),
        };
        super::super::ExecutionPolicy {
            jobd: reference.clone(),
            class: reference,
            cpu_seconds: 1,
            memory_mb: 64,
            elapsed_seconds: 5,
            run_priority: Some(99),
            aging_step: None,
            routing: None,
        }
    }
    #[test]
    fn snapshot_v13_preserves_priority_and_rejects_legacy_field_smuggling() {
        use super::super::{
            Scheduler,
            tests::{context, fixture},
        };
        let (root, mut store) = fixture(4);
        let number = store
            .submit_with_policy(
                "PRIORITY",
                "QBATCH",
                "CALL PGM(QGPL/TRUE)",
                context(),
                50,
                Some(policy()),
            )
            .unwrap();
        let path = root.path().join("scheduler/state.json");
        let original = std::fs::read(&path).unwrap();
        drop(store);
        let mut legacy: serde_json::Value = serde_json::from_slice(&original).unwrap();
        legacy["version"] = 12.into();
        let bad = serde_json::to_vec(&legacy).unwrap();
        crate::persistence::atomic_write(&path, &bad, 0o600).unwrap();
        let error = Scheduler::open(&root.path().join("scheduler"))
            .err()
            .unwrap();
        assert!(
            error
                .to_string()
                .contains("Legacy scheduler schema cannot contain runtime priority")
        );
        assert_eq!(std::fs::read(&path).unwrap(), bad);
        crate::persistence::atomic_write(&path, &original, 0o600).unwrap();
        let store = Scheduler::open(&root.path().join("scheduler")).unwrap();
        assert_eq!(
            store.snapshot().unwrap().jobs[&number]
                .policy
                .as_ref()
                .unwrap()
                .run_priority,
            Some(99)
        );
        drop(store);
        legacy["jobs"][number.to_string()]["policy"]
            .as_object_mut()
            .unwrap()
            .remove("run_priority");
        crate::persistence::atomic_write(&path, &serde_json::to_vec(&legacy).unwrap(), 0o600)
            .unwrap();
        let store = Scheduler::open(&root.path().join("scheduler")).unwrap();
        assert_eq!(store.snapshot().unwrap().version, super::super::VERSION);
        assert_eq!(
            store.snapshot().unwrap().jobs[&number]
                .policy
                .as_ref()
                .unwrap()
                .run_priority,
            None
        );
        assert_eq!(store.snapshot().unwrap().next_number, number + 1);
    }
    #[test]
    fn all_run_priorities_are_monotone_bounded_without_a_privileged_target() {
        let values = (1..=99).map(|p| linux_nice(p).unwrap()).collect::<Vec<_>>();
        assert_eq!((values[0], values[49], values[98]), (0, 10, 19));
        assert!(values.windows(2).all(|w| w[0] <= w[1]));
        assert!(values.iter().all(|v| (0..=19).contains(v)));
        for value in ["0", "100", "-1", "bad", ""] {
            assert!(parse(value).is_err());
        }
        assert_eq!(parse("*INHERIT").unwrap(), None);
    }
    #[test]
    fn priority_is_applied_only_in_isolated_child_and_a_raise_is_rejected() {
        let before = current_nice().unwrap();
        if crate::isolated_process_test(
            "scheduler::priority::tests::priority_is_applied_only_in_isolated_child_and_a_raise_is_rejected",
        ) {
            assert_eq!(current_nice().unwrap(), before);
            return;
        }
        apply_in_child(19).unwrap();
        assert_eq!(current_nice().unwrap(), 19);
        assert!(preflight(0).is_err());
        assert_eq!(
            apply_in_child(0).unwrap_err().raw_os_error(),
            Some(libc::EPERM)
        );
        assert_eq!(current_nice().unwrap(), 19);
    }
}
