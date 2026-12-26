//! Controlled-ending intent and at-most-once cleanup claims in state.json.
//! This trusted-core ledger never signals, deletes, calls SQL, grants authority,
//! or constructs an Ended result from a persisted observation.
use super::{JobState, ProcessIdentity, Scheduler, SessionId, Snapshot, invalid};
use serde::{Deserialize, Serialize};
use std::{
    io,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub(super) const VERSION: u32 = 18;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Delay {
    seconds: u32,
}
impl Delay {
    /// Accept an explicit delay within the caller's remaining host budget.
    /// The delay must be finite. There is no default or `*NOLIMIT` option.
    pub fn bounded(seconds: u32, remaining_host_seconds: u32) -> io::Result<Self> {
        if u64::from(remaining_host_seconds) > super::execution::MAX_SECONDS
            || seconds > remaining_host_seconds
        {
            return Err(invalid("DELAY exceeds the existing finite host budget"));
        }
        Ok(Self { seconds })
    }
    pub fn seconds(self) -> u32 {
        self.seconds
    }
}

/// Live monotonic accounting cannot be deserialized or reconstructed on restart.
pub struct Grace {
    began: Instant,
    delay: Delay,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deadline {
    CleanupOpportunity,
    ImmediateRequired,
}
impl Grace {
    fn start(delay: Delay) -> Self {
        Self {
            began: Instant::now(),
            delay,
        }
    }
    pub fn decision(&self) -> Deadline {
        self.after(self.began.elapsed())
    }
    pub(crate) fn require_cleanup_opportunity(&self) -> io::Result<()> {
        if self.decision() == Deadline::CleanupOpportunity {
            Ok(())
        } else {
            Err(invalid(
                "Original controlled cleanup grace expired; no cleanup receipt",
            ))
        }
    }
    fn after(&self, elapsed: Duration) -> Deadline {
        if elapsed < Duration::from_secs(u64::from(self.delay.seconds)) {
            Deadline::CleanupOpportunity
        } else {
            Deadline::ImmediateRequired
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stage {
    Requested,
    EngineStopped,
    CleanupClaimed,
    ResourcesClosed,
    ChildReaped,
    SessionRetained,
    RecoveryRequired,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    number: u64,
    session: SessionId,
    process: ProcessIdentity,
    delay: Delay,
    requested_unix: u64,
    expires_unix: u64,
    stage: Stage,
    cleanup_claimed: bool,
    recovered_from: Option<Stage>,
}
impl Record {
    pub fn stage(&self) -> Stage {
        self.stage
    }
    pub fn cleanup_claimed(&self) -> bool {
        self.cleanup_claimed
    }
    pub fn session(&self) -> &SessionId {
        &self.session
    }
    pub fn delay(&self) -> Delay {
        self.delay
    }
    pub fn recovered_from(&self) -> Option<Stage> {
        self.recovered_from
    }
    fn advance(&mut self, next: Stage) -> io::Result<()> {
        let allowed = matches!(
            (self.stage, next),
            (Stage::Requested, Stage::EngineStopped)
                | (Stage::CleanupClaimed, Stage::ResourcesClosed)
                | (Stage::ResourcesClosed, Stage::ChildReaped)
                | (Stage::ChildReaped, Stage::SessionRetained)
        );
        if !allowed {
            return Err(invalid("Ending progress out of order or already consumed"));
        }
        self.stage = next;
        Ok(())
    }
    fn claim(&mut self) -> io::Result<()> {
        if self.stage != Stage::EngineStopped || self.cleanup_claimed {
            return Err(invalid(
                "Cleanup absent, busy, already claimed or recovery required",
            ));
        }
        self.cleanup_claimed = true;
        self.stage = Stage::CleanupClaimed;
        Ok(())
    }
    pub(super) fn recover(&mut self) {
        if self.stage != Stage::RecoveryRequired {
            self.recovered_from = Some(self.stage);
        }
        self.stage = Stage::RecoveryRequired;
    }
}

/// Pure validated plan; not serializable and not a committed cleanup claim.
pub(crate) struct Prepared {
    change: super::registry::decisions::Change<Grace>,
    deadline: Instant,
}
impl Prepared {
    pub(crate) fn deadline(&self) -> Instant {
        self.deadline
    }
}

/// Returned only after the claim commit succeeds. No cleanup/Ended authority
/// can be reconstructed from this record on restart.
pub struct Claim {
    number: u64,
    session: SessionId,
    process: ProcessIdentity,
}
impl Claim {
    pub fn number(&self) -> u64 {
        self.number
    }
    pub fn session(&self) -> &SessionId {
        &self.session
    }
    pub fn process(&self) -> &ProcessIdentity {
        &self.process
    }
}

pub(super) fn validate(state: &Snapshot) -> io::Result<()> {
    if state.version == VERSION && state.endings.is_empty() {
        return Err(invalid(
            "Schema18 without an ending ledger is incomplete; no legacy fallback",
        ));
    }
    if !state.endings.is_empty() && state.version != VERSION {
        return Err(invalid(
            "Controlled endings require schema18; no legacy injection",
        ));
    }
    for (number, record) in &state.endings {
        let job = state
            .jobs
            .get(number)
            .ok_or_else(|| invalid("Orphan ending intent"))?;
        let observed = record.recovered_from.unwrap_or(record.stage);
        if record.number != *number
            || job.process.as_ref() != Some(&record.process)
            || record.expires_unix.checked_sub(record.requested_unix)
                != Some(u64::from(record.delay.seconds))
            || u64::from(record.delay.seconds) > job.host_execution_seconds
            || !matches!(job.state, JobState::Ending | JobState::Interrupted)
            || (job.state == JobState::Interrupted && record.stage != Stage::RecoveryRequired)
            || (record.stage == Stage::RecoveryRequired && job.state != JobState::Interrupted)
            || ((record.stage == Stage::RecoveryRequired) != record.recovered_from.is_some())
            || record.recovered_from == Some(Stage::RecoveryRequired)
            || (matches!(
                observed,
                Stage::CleanupClaimed
                    | Stage::ResourcesClosed
                    | Stage::ChildReaped
                    | Stage::SessionRetained
            ) && !record.cleanup_claimed)
            || (matches!(observed, Stage::Requested | Stage::EngineStopped)
                && record.cleanup_claimed)
        {
            return Err(invalid(
                "Ending intent/progress differs from immutable attempt",
            ));
        }
    }
    Ok(())
}

impl Scheduler {
    /// Internal no-SQL candidate only. Not called by normal ENDJOB admission.
    /// Intent and Ending transition commit together, before a runtime stop request.
    pub fn begin_controlled_end(
        &mut self,
        number: u64,
        session: &SessionId,
        delay: Delay,
    ) -> io::Result<Grace> {
        let prepared = self.prepare_controlled_end(number, session, delay)?;
        self.commit_controlled_end(prepared)
    }
    /// Pure admission before a live Control arms its preservation latch. No
    /// persistence, signalling or cancellation on invalid input.
    pub(crate) fn prepare_controlled_end(
        &self,
        number: u64,
        session: &SessionId,
        delay: Delay,
    ) -> io::Result<Prepared> {
        let binding = self
            .session_binding(number)?
            .ok_or_else(|| invalid("Bound worker required"))?;
        if binding.session != *session || binding.database_context != Some(false) {
            return Err(invalid("Exact known no-SQL worker association required"));
        }
        if self.state.endings.contains_key(&number) {
            return Err(invalid(
                "Ending intent already exists; no deadline extension or replay",
            ));
        }
        let job = self
            .state
            .jobs
            .get(&number)
            .ok_or_else(|| invalid("Unknown ending job"))?;
        if job.state != JobState::Running || u64::from(delay.seconds) > job.host_execution_seconds {
            return Err(invalid("Running bounded attempt required"));
        }
        let process = job
            .process
            .clone()
            .ok_or_else(|| invalid("Actual primary identity required"))?;
        let grace = Grace::start(delay);
        let deadline = grace
            .began
            .checked_add(Duration::from_secs(u64::from(delay.seconds)))
            .ok_or_else(|| invalid("Controlled monotonic deadline overflow"))?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(invalid)?
            .as_secs();
        let expires_unix = now
            .checked_add(u64::from(delay.seconds))
            .ok_or_else(|| invalid("Ending clock overflow"))?;
        let record = Record {
            number,
            session: session.clone(),
            process,
            delay,
            requested_unix: now,
            expires_unix,
            stage: Stage::Requested,
            cleanup_claimed: false,
            recovered_from: None,
        };
        // Validate/serialize the complete next document and capacity before the
        // live owner arms preservation. No rejected input cancels an attempt.
        let change = super::registry::decisions::prepare_change(&self.state, |state| {
            super::registry::decisions::apply_ending(state, record.number)?;
            state.version = VERSION;
            state.endings.insert(record.number, record);
            Ok(grace)
        })?;
        self.validate_end_bindings(change.snapshot())?;
        Ok(Prepared { change, deadline })
    }
    /// Logical preimage comparison is not authority or a durable CAS: the live
    /// owner still holds the scheduler and Control locks across prepare/commit.
    pub(crate) fn commit_controlled_end(&mut self, prepared: Prepared) -> io::Result<Grace> {
        self.healthy()?;
        if !prepared.change.is_based_on(&self.state)? {
            return Err(invalid("Prepared ending attempt changed; not committed"));
        }
        self.validate_end_bindings(prepared.change.snapshot())?;
        let (next, bytes, grace) = prepared.change.into_parts();
        if let Err(error) =
            crate::persistence::atomic_write(&self.directory.join("state.json"), &bytes, 0o600)
        {
            // Same uncertain-after-rename rule as the ordinary commit path.
            self.poisoned = true;
            return Err(error);
        }
        self.state = next;
        Ok(grace)
    }
    pub(super) fn validate_end_bindings(&self, state: &Snapshot) -> io::Result<()> {
        for (number, record) in &state.endings {
            let binding = self
                .sessions
                .get(*number)?
                .ok_or_else(|| invalid("Orphan ending Session reference"))?;
            let job = state
                .jobs
                .get(number)
                .ok_or_else(|| invalid("Orphan ending job"))?;
            if binding.session != record.session
                || binding.context != job.context
                || binding.queue != job.queue
                || binding.database_context != Some(false)
            {
                return Err(invalid(
                    "Ending ledger differs from durable executor binding",
                ));
            }
        }
        Ok(())
    }
    /// Observations are diagnostics, not Ended capabilities. The actual adapter
    /// must supply its typed stop/cleanup/reap receipts; plain data cannot finish.
    pub fn record_end_progress(
        &mut self,
        number: u64,
        session: &SessionId,
        next: Stage,
    ) -> io::Result<()> {
        self.change(|state| {
            let record = state
                .endings
                .get_mut(&number)
                .ok_or_else(|| invalid("No ending intent"))?;
            if record.session != *session {
                return Err(invalid("Ending Session changed"));
            }
            record.advance(next)
        })
    }
    pub fn claim_end_cleanup(&mut self, number: u64, session: &SessionId) -> io::Result<Claim> {
        self.change(|state| {
            let record = state
                .endings
                .get_mut(&number)
                .ok_or_else(|| invalid("No ending intent"))?;
            if record.session != *session {
                return Err(invalid("Ending Session changed"));
            }
            record.claim()?;
            Ok(Claim {
                number,
                session: record.session.clone(),
                process: record.process.clone(),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explicit_zero_delay_requires_escalation_without_inventing_success() {
        let grace = Grace::start(Delay::bounded(0, 3).unwrap());
        assert_eq!(grace.after(Duration::ZERO), Deadline::ImmediateRequired);
    }
    #[test]
    fn delay_cannot_extend_host_budget_or_reset_when_polled() {
        assert!(Delay::bounded(4, 3).is_err());
        let grace = Grace::start(Delay::bounded(3, 3).unwrap());
        assert_eq!(
            grace.after(Duration::from_secs(2)),
            Deadline::CleanupOpportunity
        );
        assert_eq!(
            grace.after(Duration::from_secs(3)),
            Deadline::ImmediateRequired
        );
        assert_eq!(
            grace.after(Duration::from_secs(4)),
            Deadline::ImmediateRequired
        );
    }
    #[test]
    fn expired_grace_cannot_authorize_cleanup_or_reset_after_a_check() {
        let expired = Grace::start(Delay::bounded(0, 3).unwrap());
        assert!(expired.require_cleanup_opportunity().is_err());
        assert!(expired.require_cleanup_opportunity().is_err());
        let elapsed = Grace {
            began: Instant::now() - Duration::from_secs(2),
            delay: Delay::bounded(1, 3).unwrap(),
        };
        assert!(elapsed.require_cleanup_opportunity().is_err());
        assert_eq!(
            elapsed.after(Duration::from_secs(1)),
            Deadline::ImmediateRequired
        );
    }
    // Actual persistence and the test process's authentic identity, not evidence
    // of a runtime engine, foreign UID, native child or successful termination.
    fn running() -> (tempfile::TempDir, Scheduler, u64, SessionId) {
        let (root, mut store) = super::super::tests::fixture(1);
        let number = super::super::tests::submit(&mut store, 5);
        assert_eq!(store.claim_next().unwrap().unwrap().number, number);
        let id = SessionId::try_from("1234567890abcdef1234567890abcdef".to_string()).unwrap();
        let context = store.snapshot().unwrap().jobs[&number].context.clone();
        store
            .bind_session_database(number, id.clone(), &context, false)
            .unwrap();
        store
            .mark_started(number, ProcessIdentity::read(std::process::id()).unwrap())
            .unwrap();
        (root, store, number, id)
    }
    #[test]
    fn intent_and_claim_are_persisted_and_cannot_be_repeated_or_extended() {
        let (root, mut store, number, id) = running();
        let _grace = store
            .begin_controlled_end(number, &id, Delay::bounded(1, 1).unwrap())
            .unwrap();
        let initial = std::fs::read(root.path().join("scheduler/state.json")).unwrap();
        assert!(
            store
                .begin_controlled_end(number, &id, Delay::bounded(0, 1).unwrap())
                .is_err()
        );
        assert_eq!(
            std::fs::read(root.path().join("scheduler/state.json")).unwrap(),
            initial
        );
        store
            .record_end_progress(number, &id, Stage::EngineStopped)
            .unwrap();
        let claim = store.claim_end_cleanup(number, &id).unwrap();
        assert_eq!(claim.number(), number);
        let bytes = std::fs::read(root.path().join("scheduler/state.json")).unwrap();
        let disk: Snapshot = serde_json::from_slice(&bytes).unwrap();
        assert!(disk.endings[&number].cleanup_claimed());
        assert!(store.claim_end_cleanup(number, &id).is_err());
        assert_eq!(
            std::fs::read(root.path().join("scheduler/state.json")).unwrap(),
            bytes
        );
    }
    #[test]
    fn reopening_every_stage_preserves_claim_and_never_replays_or_promotes_ended() {
        for depth in 0..=5 {
            let (root, mut store, number, id) = running();
            let _grace = store
                .begin_controlled_end(number, &id, Delay::bounded(1, 1).unwrap())
                .unwrap();
            if depth >= 1 {
                store
                    .record_end_progress(number, &id, Stage::EngineStopped)
                    .unwrap();
            }
            if depth >= 2 {
                let _claim = store.claim_end_cleanup(number, &id).unwrap();
            }
            for (threshold, stage) in [
                (3, Stage::ResourcesClosed),
                (4, Stage::ChildReaped),
                (5, Stage::SessionRetained),
            ] {
                if depth >= threshold {
                    store.record_end_progress(number, &id, stage).unwrap();
                }
            }
            let before = store.snapshot().unwrap().endings[&number].clone();
            assert!(
                store
                    .finish(number, super::super::JobResult::Exit(0))
                    .is_err()
            );
            drop(store);
            let mut reopened = Scheduler::open(&root.path().join("scheduler")).unwrap();
            let state = reopened.snapshot().unwrap();
            assert_eq!(state.jobs[&number].state, JobState::Interrupted);
            assert_eq!(state.endings[&number].stage(), Stage::RecoveryRequired);
            assert_eq!(
                state.endings[&number].recovered_from(),
                Some(before.stage())
            );
            assert_eq!(state.endings[&number].cleanup_claimed(), depth >= 2);
            assert!(reopened.claim_end_cleanup(number, &id).is_err());
            // The authentic process is still live; reopening is not a reap.
            assert!(reopened.acknowledge_interrupted(number).is_err());
        }
    }
    #[test]
    fn wrong_session_and_out_of_order_observation_leave_durable_bytes_unchanged() {
        let (root, mut store, number, id) = running();
        let other = SessionId::try_from("fedcba0987654321fedcba0987654321".to_string()).unwrap();
        assert!(
            store
                .begin_controlled_end(number, &other, Delay::bounded(1, 1).unwrap())
                .is_err()
        );
        let _grace = store
            .begin_controlled_end(number, &id, Delay::bounded(1, 1).unwrap())
            .unwrap();
        let bytes = std::fs::read(root.path().join("scheduler/state.json")).unwrap();
        assert!(
            store
                .record_end_progress(number, &other, Stage::EngineStopped)
                .is_err()
        );
        assert!(
            store
                .record_end_progress(number, &id, Stage::SessionRetained)
                .is_err()
        );
        assert!(store.claim_end_cleanup(number, &id).is_err());
        assert_eq!(
            std::fs::read(root.path().join("scheduler/state.json")).unwrap(),
            bytes
        );
    }
    #[test]
    fn legacy_record_injection_is_rejected_before_any_upgrade() {
        let (_root, mut store, number, id) = running();
        let _grace = store
            .begin_controlled_end(number, &id, Delay::bounded(1, 1).unwrap())
            .unwrap();
        for version in [16, 17] {
            let mut state = store.snapshot().unwrap().clone();
            state.version = version;
            assert!(state.validate().is_err());
        }
    }
    #[test]
    fn ordinary_open_stays_schema16_until_atomic_controlled_admission() {
        let (root, store) = super::super::tests::fixture(1);
        assert_eq!(store.snapshot().unwrap().version, 16);
        let path = root.path().join("scheduler/state.json");
        let bytes = std::fs::read(&path).unwrap();
        drop(store);
        let store = Scheduler::open(&root.path().join("scheduler")).unwrap();
        assert_eq!(store.snapshot().unwrap().version, 16);
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        drop(store);
        let (_root, mut store, number, id) = running();
        let _grace = store
            .begin_controlled_end(number, &id, Delay::bounded(1, 1).unwrap())
            .unwrap();
        assert_eq!(store.snapshot().unwrap().version, VERSION);
        assert_eq!(
            store.snapshot().unwrap().endings[&number].stage(),
            Stage::Requested
        );
        assert_eq!(
            super::super::registry::exact_key(store.snapshot().unwrap(), "QSYS/QBATCH").unwrap(),
            "QBATCH"
        );
        assert!(
            super::super::registry::exact_key(store.snapshot().unwrap(), "APP/QBATCH").is_err()
        );
        assert_eq!(
            super::super::registry::query_key(store.snapshot().unwrap(), "qsys/qbatch").unwrap(),
            "QBATCH"
        );
    }
    #[test]
    fn stale_prepared_request_cannot_upgrade_or_change_the_newer_attempt_state() {
        let (root, mut store, number, id) = running();
        let plan = store
            .prepare_controlled_end(number, &id, Delay::bounded(1, 1).unwrap())
            .unwrap();
        store.mark_ending(number).unwrap();
        let path = root.path().join("scheduler/state.json");
        let before = std::fs::read(&path).unwrap();
        assert!(store.commit_controlled_end(plan).is_err());
        assert_eq!(std::fs::read(path).unwrap(), before);
        assert_eq!(store.snapshot().unwrap().version, 16);
        assert!(store.snapshot().unwrap().endings.is_empty());
    }
    #[test]
    fn ending_orphan_or_changed_process_epoch_is_not_a_valid_snapshot() {
        let (_root, mut store, number, id) = running();
        let _grace = store
            .begin_controlled_end(number, &id, Delay::bounded(1, 1).unwrap())
            .unwrap();
        let mut orphan = store.snapshot().unwrap().clone();
        orphan.jobs.remove(&number);
        assert!(orphan.validate().is_err());
        let mut stale = store.snapshot().unwrap().clone();
        // Negative metadata corruption only, never a substitute for native reap.
        stale.endings.get_mut(&number).unwrap().process.start_ticks ^= 1;
        assert!(stale.validate().is_err());
    }
    #[test]
    fn startup_rejects_mismatched_durable_session_before_recovery_write() {
        let (root, mut store, number, id) = running();
        let _grace = store
            .begin_controlled_end(number, &id, Delay::bounded(1, 1).unwrap())
            .unwrap();
        let mut broken = store.snapshot().unwrap().clone();
        broken.endings.get_mut(&number).unwrap().session =
            SessionId::try_from("fedcba0987654321fedcba0987654321".to_string()).unwrap();
        let path = root.path().join("scheduler/state.json");
        drop(store);
        let bytes = serde_json::to_vec(&broken).unwrap();
        std::fs::write(&path, &bytes).unwrap();
        assert!(Scheduler::open(&root.path().join("scheduler")).is_err());
        assert_eq!(
            std::fs::read(&path).unwrap(),
            bytes,
            "A bad reference cannot be repaired by recovery"
        );
    }
    #[test]
    fn second_reopen_does_not_erase_last_observation_or_restart_cleanup() {
        let (root, mut store, number, id) = running();
        let _grace = store
            .begin_controlled_end(number, &id, Delay::bounded(1, 1).unwrap())
            .unwrap();
        store
            .record_end_progress(number, &id, Stage::EngineStopped)
            .unwrap();
        let _claim = store.claim_end_cleanup(number, &id).unwrap();
        drop(store);
        let store = Scheduler::open(&root.path().join("scheduler")).unwrap();
        assert_eq!(
            store.snapshot().unwrap().endings[&number].recovered_from(),
            Some(Stage::CleanupClaimed)
        );
        drop(store);
        let path = root.path().join("scheduler/state.json");
        let bytes = std::fs::read(&path).unwrap();
        let mut reopened = Scheduler::open(&root.path().join("scheduler")).unwrap();
        assert_eq!(
            reopened.snapshot().unwrap().endings[&number].recovered_from(),
            Some(Stage::CleanupClaimed)
        );
        assert!(reopened.claim_end_cleanup(number, &id).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
    }

    #[test]
    fn missing_state_beside_history_is_not_recreated_or_reinterpreted() {
        let (root, store) = super::super::tests::fixture(1);
        let path = root.path().join("scheduler/state.json");
        let saved = root.path().join("scheduler/state.saved");
        let bytes = std::fs::read(&path).unwrap();
        drop(store);
        std::fs::rename(&path, &saved).unwrap();
        assert!(Scheduler::open(&root.path().join("scheduler")).is_err());
        assert!(!path.exists());
        assert_eq!(std::fs::read(saved).unwrap(), bytes);
    }
    #[test]
    fn known_rename_error_poisoning_preserves_requested_intent_without_replay() {
        let (root, mut store, number, id) = running();
        let path = root.path().join("scheduler/state.json");
        let before = std::fs::read(&path).unwrap();
        let _fault = crate::persistence::fail_after_rename_once(&path);
        assert!(
            store
                .begin_controlled_end(number, &id, Delay::bounded(1, 1).unwrap())
                .is_err()
        );
        let bytes = std::fs::read(&path).unwrap();
        assert_ne!(bytes, before);
        let disk: Snapshot = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(disk.version, VERSION);
        assert_eq!(disk.endings[&number].stage(), Stage::Requested);
        assert!(!disk.endings[&number].cleanup_claimed());
        assert!(store.snapshot().is_err());
        drop(store);
        let mut reopened = Scheduler::open(&root.path().join("scheduler")).unwrap();
        assert_eq!(
            reopened.snapshot().unwrap().jobs[&number].state,
            JobState::Interrupted
        );
        assert_eq!(
            reopened.snapshot().unwrap().endings[&number].recovered_from(),
            Some(Stage::Requested)
        );
        assert!(reopened.claim_end_cleanup(number, &id).is_err());
    }
    #[test]
    fn uncertain_claim_after_actual_rename_is_never_reissued_on_reopen() {
        let (root, mut store, number, id) = running();
        store
            .begin_controlled_end(number, &id, Delay::bounded(1, 1).unwrap())
            .unwrap();
        store
            .record_end_progress(number, &id, Stage::EngineStopped)
            .unwrap();
        let path = root.path().join("scheduler/state.json");
        let _fault = crate::persistence::fail_after_rename_once(&path);
        assert!(store.claim_end_cleanup(number, &id).is_err());
        let disk: Snapshot = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(disk.endings[&number].stage(), Stage::CleanupClaimed);
        assert!(disk.endings[&number].cleanup_claimed());
        assert!(store.snapshot().is_err());
        drop(store);
        let mut reopened = Scheduler::open(&root.path().join("scheduler")).unwrap();
        let observed = &reopened.snapshot().unwrap().endings[&number];
        assert_eq!(observed.stage(), Stage::RecoveryRequired);
        assert_eq!(observed.recovered_from(), Some(Stage::CleanupClaimed));
        assert!(observed.cleanup_claimed());
        assert!(reopened.claim_end_cleanup(number, &id).is_err());
    }
}
