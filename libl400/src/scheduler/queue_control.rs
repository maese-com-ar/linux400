//! Reviewed queue controls change dispatch settings, never existing job records.
use super::{JobQueue, Scheduler, Snapshot, invalid, registry};
use std::io;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueueChange {
    Hold(bool),
    MaxActive(u32),
}
impl Scheduler {
    /// Reject a stale reviewed queue identity inside the existing mutation lock.
    /// Caller still must authenticate/authorize and verify current catalog pins.
    pub fn change_reviewed_queue(
        &mut self,
        queue: &str,
        object_id: &str,
        change: QueueChange,
    ) -> io::Result<JobQueue> {
        self.change(|state| self::change(state, queue, object_id, change))
    }
}

pub(super) fn change(
    state: &mut Snapshot,
    queue: &str,
    object_id: &str,
    change: QueueChange,
) -> io::Result<JobQueue> {
    registry::validate_key(state, queue)?;
    let binding = state
        .catalog_queues
        .get(queue)
        .ok_or_else(|| invalid("Queue is not pinned"))?;
    if object_id.is_empty() || binding.queue_id != object_id {
        return Err(invalid(
            "Reviewed queue identity changed; refresh before control",
        ));
    }
    let settings = state
        .queues
        .get_mut(queue)
        .ok_or_else(|| invalid("Queue is not configured"))?;
    match change {
        QueueChange::Hold(held) => settings.held = held,
        QueueChange::MaxActive(maximum) => settings.max_active = maximum,
    }
    Ok(settings.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scheduler::{JobState, QueueBinding, tests::*};

    fn pinned() -> (tempfile::TempDir, Scheduler) {
        let (root, mut scheduler) = fixture(2);
        scheduler.bind_catalog_subsystem("QBATCH", "s-id").unwrap();
        scheduler
            .bind_catalog_queue(
                "QBATCH",
                QueueBinding {
                    queue: "QBATCH".into(),
                    queue_id: "q-id".into(),
                    subsystem: "QBATCH".into(),
                    subsystem_id: "s-id".into(),
                },
            )
            .unwrap();
        (root, scheduler)
    }
    #[test]
    fn stale_missing_or_zero_limit_reject_without_writes_or_job_changes() {
        let (root, mut scheduler) = pinned();
        submit(&mut scheduler, 50);
        let file = root.path().join("scheduler/state.json");
        for (queue, id, change) in [
            ("QBATCH", "old-id", QueueChange::Hold(true)),
            ("QBATCH", "", QueueChange::Hold(false)),
            ("UNKNOWN", "q-id", QueueChange::MaxActive(1)),
            ("QBATCH", "q-id", QueueChange::MaxActive(0)),
        ] {
            let before = std::fs::read(&file).unwrap();
            let snapshot = scheduler.snapshot().unwrap().clone();
            assert!(scheduler.change_reviewed_queue(queue, id, change).is_err());
            assert_eq!(scheduler.snapshot().unwrap(), &snapshot);
            assert_eq!(std::fs::read(&file).unwrap(), before);
        }
    }
    #[test]
    fn hold_release_and_limit_change_preserve_jobs_and_control_only_new_claims() {
        let (root, mut scheduler) = pinned();
        let first = submit(&mut scheduler, 50);
        let second = submit(&mut scheduler, 50);
        let mut expected = scheduler.snapshot().unwrap().clone();
        expected.queues.get_mut("QBATCH").unwrap().held = true;
        scheduler
            .change_reviewed_queue("QBATCH", "q-id", QueueChange::Hold(true))
            .unwrap();
        assert_eq!(scheduler.snapshot().unwrap(), &expected);
        assert!(scheduler.claim_next_at(0).unwrap().is_none());
        scheduler
            .change_reviewed_queue("QBATCH", "q-id", QueueChange::MaxActive(1))
            .unwrap();
        scheduler
            .change_reviewed_queue("QBATCH", "q-id", QueueChange::Hold(false))
            .unwrap();
        assert_eq!(scheduler.claim_next_at(0).unwrap().unwrap().number, first);
        assert!(scheduler.claim_next_at(0).unwrap().is_none());
        scheduler
            .change_reviewed_queue("QBATCH", "q-id", QueueChange::Hold(true))
            .unwrap();
        assert_eq!(
            scheduler.snapshot().unwrap().jobs[&first].state,
            JobState::Starting
        );
        scheduler
            .change_reviewed_queue("QBATCH", "q-id", QueueChange::MaxActive(u32::MAX))
            .unwrap();
        assert!(scheduler.claim_next_at(0).unwrap().is_none());
        scheduler
            .change_reviewed_queue("QBATCH", "q-id", QueueChange::Hold(false))
            .unwrap();
        assert_eq!(scheduler.claim_next_at(0).unwrap().unwrap().number, second);
        // No worker was launched. These Starting claims have no process identity.
        assert!(
            scheduler
                .snapshot()
                .unwrap()
                .jobs
                .values()
                .all(|job| job.process.is_none())
        );
        let saved: crate::scheduler::Snapshot = serde_json::from_slice(
            &std::fs::read(root.path().join("scheduler/state.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(&saved, scheduler.snapshot().unwrap());
    }
}
