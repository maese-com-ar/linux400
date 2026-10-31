//! Serialize service RPC admission with native process hold/control.
//! A stopped child alone never witnesses suspended service-side CL work.
use std::io;

#[derive(Default)]
pub(super) struct Activity {
    in_flight: u32,
    deliveries: u32,
    failed: bool,
    requested_stop: bool,
}
impl Activity {
    pub(super) fn enter(&mut self, held: bool) -> io::Result<()> {
        if self.failed || self.requested_stop {
            return Err(io::Error::other("Service RPC ownership uncertain"));
        }
        if held {
            return Err(io::Error::other(
                "Held native worker cannot enter service work",
            ));
        }
        self.in_flight = self
            .in_flight
            .checked_add(1)
            .ok_or_else(|| io::Error::other("Service RPC nesting exhausted"))?;
        Ok(())
    }
    pub(super) fn begin_delivery(&mut self) -> io::Result<()> {
        if self.failed || self.requested_stop || self.in_flight == 0 {
            return Err(io::Error::other(
                "No active usable service loan for delivery",
            ));
        }
        self.deliveries = self
            .deliveries
            .checked_add(1)
            .ok_or_else(|| io::Error::other("Delivery ownership exhausted"))?;
        Ok(())
    }
    pub(super) fn end_delivery(&mut self) -> io::Result<()> {
        if let Some(left) = self.deliveries.checked_sub(1) {
            self.deliveries = left;
            Ok(())
        } else {
            self.failed = true;
            Err(io::Error::other("Delivery ownership unbalanced"))
        }
    }
    pub(super) fn require_no_delivery(&self) -> io::Result<()> {
        if self.deliveries == 0 && !self.failed {
            Ok(())
        } else {
            Err(io::Error::other(
                "Delivery already reserved; controlled intent not accepted, inspect job",
            ))
        }
    }
    pub(super) fn leave(&mut self) -> io::Result<()> {
        match self.in_flight.checked_sub(1) {
            Some(remaining) => {
                self.in_flight = remaining;
                Ok(())
            }
            None => {
                self.failed = true;
                Err(io::Error::other("Service RPC ownership unbalanced"))
            }
        }
    }
    pub(super) fn require_idle_for_hold(&self) -> io::Result<()> {
        if self.idle() {
            Ok(())
        } else {
            Err(io::Error::other(
                "Service work active; process suspension cannot acknowledge a held job",
            ))
        }
    }
    /// Recognition is deliberately not terminal success or an idle/held state.
    /// An earlier unknown failure is sticky and cannot be healed by a late ack.
    pub(super) fn mark_requested_stop(&mut self) -> io::Result<()> {
        if self.failed {
            return Err(io::Error::other("Earlier service ownership failure"));
        }
        self.requested_stop = true;
        Ok(())
    }
    pub(super) fn quiescent_for_cleanup(&self) -> bool {
        self.in_flight == 0 && self.deliveries == 0 && !self.failed && self.requested_stop
    }
    pub(super) fn mark_uncertain(&mut self) {
        self.failed = true;
    }
    #[cfg(test)]
    pub(super) fn remaining(&self) -> u32 {
        self.in_flight
    }
    pub(super) fn idle(&self) -> bool {
        self.in_flight == 0 && self.deliveries == 0 && !self.failed && !self.requested_stop
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recognized_stop_releases_count_without_certifying_cleanup_or_hold() {
        let mut activity = Activity::default();
        activity.enter(false).unwrap();
        activity.mark_requested_stop().unwrap();
        activity.leave().unwrap();
        assert_eq!(activity.remaining(), 0);
        assert!(!activity.idle());
        assert!(activity.enter(false).is_err());
        assert!(activity.require_idle_for_hold().is_err());
    }
    #[test]
    fn late_stop_cannot_heal_a_transport_failure() {
        let mut activity = Activity::default();
        activity.enter(false).unwrap();
        activity.mark_uncertain();
        assert!(activity.mark_requested_stop().is_err());
        activity.leave().unwrap();
        assert!(activity.failed);
        assert!(!activity.requested_stop);
        assert!(!activity.idle());
    }
    #[test]
    fn nested_service_work_prevents_hold_until_the_last_exit() {
        let mut activity = Activity::default();
        activity.enter(false).unwrap();
        activity.enter(false).unwrap();
        assert!(activity.require_idle_for_hold().is_err());
        activity.leave().unwrap();
        assert!(activity.require_idle_for_hold().is_err());
        activity.leave().unwrap();
        assert!(activity.require_idle_for_hold().is_ok());
    }
    #[test]
    fn a_previously_held_process_cannot_admit_service_work() {
        let mut activity = Activity::default();
        assert!(activity.enter(true).is_err());
        assert!(activity.idle());
    }
    #[test]
    fn overflow_does_not_admit_or_change_activity() {
        let mut activity = Activity {
            in_flight: u32::MAX,
            ..Activity::default()
        };
        assert!(activity.enter(false).is_err());
        assert_eq!(activity.in_flight, u32::MAX);
    }
    #[test]
    fn unbalanced_exit_does_not_wrap_the_counter() {
        let mut activity = Activity::default();
        assert!(activity.leave().is_err());
        assert_eq!(activity.in_flight, 0);
        assert!(!activity.idle());
        assert!(activity.require_idle_for_hold().is_err());
        assert!(activity.enter(false).is_err());
    }

    #[test]
    fn incomplete_rpc_releases_count_without_certifying_terminal_success() {
        let mut activity = Activity::default();
        activity.enter(false).unwrap();
        activity.mark_uncertain();
        activity.leave().unwrap();
        assert_eq!(activity.in_flight, 0);
        assert!(!activity.idle());
        assert!(activity.enter(false).is_err());
        assert!(activity.require_idle_for_hold().is_err());
    }

    #[test]
    fn native_worker_rpc_uses_real_binding_and_naturally_reaps_before_settlement() {
        use super::super::{tests::*, *};
        use std::time::{Duration, Instant};
        if crate::isolated_process_test(
            "service::batch::service_activity::tests::native_worker_rpc_uses_real_binding_and_naturally_reaps_before_settlement",
        ) {
            return;
        }
        assert_ne!(unsafe { libc::geteuid() }, 0);
        for mode in ["metadata", "disconnect"] {
            let (root, manager, session) = fixture();
            let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../scripts/test/fixtures/native_private_rpc.c");
            let program = root.path().join("QGPL/RPC");
            let built = std::process::Command::new("/usr/bin/cc")
                .args(["-std=c11", "-O0", "-g0", "-Wall", "-Wextra", "-Werror"])
                .arg(&source)
                .arg("-o")
                .arg(&program)
                .output()
                .unwrap();
            assert!(
                built.status.success(),
                "{}",
                String::from_utf8_lossy(&built.stderr)
            );
            crate::catalog_object(&program, "*PGM", Some("C"), None).unwrap();
            crate::storage::write_toolchain_manifest(
                &program,
                "c400c",
                env!("CARGO_PKG_VERSION"),
                Some(source.to_str().unwrap()),
            )
            .unwrap();
            let gate = root.path().join("rpc-release");
            let ready = root.path().join("rpc-ready");
            struct Release(std::path::PathBuf);
            impl Drop for Release {
                fn drop(&mut self) {
                    let _ = fs::write(&self.0, b"release");
                }
            }
            let release = Release(gate.clone());
            let submitted = request(
                &manager,
                &session,
                "SBMJOB",
                &format!(
                    "CMD(CALL PGM(QGPL/RPC) PARM('{mode}' '{}' '{}')) JOB(RPCLEASE)",
                    gate.display(),
                    ready.display()
                ),
            )
            .unwrap();
            let number: u64 = submitted
                .message
                .split_whitespace()
                .nth(1)
                .unwrap()
                .parse()
                .unwrap();
            tick(&manager, Arc::new(AtomicBool::new(false)));
            wait(&manager, number, JobState::Running);
            let control = locked(&manager.controls).unwrap()[&number].clone();
            let deadline = Instant::now() + Duration::from_secs(3);
            while !ready.exists() || !locked(&control.state).unwrap().service_activity.idle() {
                assert!(Instant::now() < deadline, "Two real RPCs did not complete");
                std::thread::sleep(Duration::from_millis(1));
            }
            assert!(
                control.enter_service_work(&session).is_err(),
                "A real submitter Session cannot borrow the distinct worker's service ownership"
            );
            assert!(locked(&control.state).unwrap().service_activity.idle());
            let binding = locked(&manager.store)
                .unwrap()
                .session_binding(number)
                .unwrap()
                .unwrap()
                .clone();
            assert_ne!(binding.session.as_str(), session.job_id);
            drop(release);
            manager.join().unwrap();
            let store = locked(&manager.store).unwrap();
            let completed = &store.snapshot().unwrap().jobs[&number];
            assert_eq!(
                completed.state,
                if mode == "metadata" {
                    JobState::Completed
                } else {
                    JobState::Interrupted
                },
                "A zero child exit is not verified command success after a private RPC abort"
            );
            if mode == "metadata" {
                assert_eq!(completed.result, Some(JobResult::Exit(0)));
            }
            let processes = locked(&control.state).unwrap();
            assert!(processes.groups.is_empty());
            assert_eq!(processes.service_activity.in_flight, 0);
            assert_eq!(
                processes.service_activity.idle(),
                mode == "metadata",
                "An aborted RPC releases its loan but retains uncertainty for reconciliation"
            );
            assert_eq!(processes.outcome, Some(JobResult::Exit(0)));
            let log = fs::read_to_string(root.path().join(format!(".scheduler/logs/{number}.log")))
                .unwrap();
            let replies: Vec<Response> = log
                .lines()
                .filter(|s| s.starts_with('{'))
                .map(|s| serde_json::from_str(s).unwrap())
                .collect();
            assert_eq!(replies.len(), if mode == "metadata" { 2 } else { 0 });
            assert!(
                replies.iter().all(|r| r.succeeded()
                    && r.session.as_ref().unwrap().job_id == binding.session.as_str())
            );
        }
    }
    #[test]
    fn delivery_reservation_rejects_controlled_intent_without_holding_io_lock() {
        let mut activity = Activity::default();
        assert!(activity.begin_delivery().is_err());
        activity.enter(false).unwrap();
        activity.begin_delivery().unwrap();
        assert!(activity.require_no_delivery().is_err());
        activity.end_delivery().unwrap();
        assert!(activity.require_no_delivery().is_ok());
        activity.leave().unwrap();
        assert!(activity.idle());
    }
    #[test]
    fn failed_delivery_accounting_cannot_authorize_cleanup_or_another_delivery() {
        let mut activity = Activity::default();
        assert!(activity.end_delivery().is_err());
        assert!(activity.require_no_delivery().is_err());
        assert!(activity.enter(false).is_err());
        assert!(!activity.quiescent_for_cleanup());
    }
}
