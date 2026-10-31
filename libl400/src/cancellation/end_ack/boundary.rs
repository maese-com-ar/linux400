//! Live, one-shot controlled-stop arbitration. Never serialized or a receipt.
//! Metadata locks are released before validation, effects or persistence. The
//! reader count is an admission lease, not permission to finish or replay work.
use std::{
    io,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Instant,
};

enum Phase {
    Open,
    Publishing(Instant),
}
pub(super) struct Gate {
    phase: Mutex<Phase>,
    readers: AtomicUsize,
    engines: AtomicUsize,
    failed: AtomicBool,
    published: AtomicBool,
}
fn unavailable() -> io::Error {
    io::Error::other("Controlled-stop boundary unavailable; no acknowledgement")
}
impl Gate {
    pub(super) fn new() -> Arc<Self> {
        Arc::new(Self {
            phase: Mutex::new(Phase::Open),
            readers: AtomicUsize::new(0),
            engines: AtomicUsize::new(0),
            failed: AtomicBool::new(false),
            published: AtomicBool::new(false),
        })
    }
    pub(super) fn failed(&self) -> bool {
        self.failed.load(Ordering::Acquire)
    }
    fn probe(self: &Arc<Self>) -> io::Result<Option<Boundary>> {
        if self.failed() {
            return Err(unavailable());
        }
        let phase = match self.phase.try_lock() {
            Ok(phase) => phase,
            Err(std::sync::TryLockError::WouldBlock) => return Ok(None),
            Err(_) => return Err(unavailable()),
        };
        match *phase {
            Phase::Open => {
                self.readers
                    .try_update(Ordering::AcqRel, Ordering::Acquire, |n| n.checked_add(1))
                    .map_err(|_| unavailable())?;
                Ok(Some(Boundary(Some(self.clone()))))
            }
            Phase::Publishing(deadline) => {
                // Release/acquire publishes the already committed intent and job
                // flag without a final lock acquisition in the publisher. This
                // is not a Stop/receipt; failed above remains an independent veto.
                if self.published.load(Ordering::Acquire) {
                    Ok(Some(Boundary::untracked()))
                } else if Instant::now() >= deadline {
                    Err(unavailable())
                } else {
                    Ok(None)
                }
            }
        }
    }
    pub(super) fn enter(self: &Arc<Self>) -> io::Result<Boundary> {
        loop {
            // The job flag is deliberately not an ambient cause. It remains
            // visible to the following actual Context typed-stop check.
            if super::super::ambient_requested() {
                return Err(unavailable());
            }
            if let Some(lease) = self.probe()? {
                return Ok(lease);
            }
            // No unbounded wait, added timeout, grace reset or witness pause.
            // Only the existing finite host deadline permits retrying metadata.
            if super::super::bound_deadline().is_none() {
                return Err(unavailable());
            }
            std::thread::yield_now();
        }
    }
    pub(super) fn engine(self: &Arc<Self>) -> io::Result<EngineBoundary> {
        let phase = self.phase.try_lock().map_err(|_| unavailable())?;
        if self.failed()
            || !matches!(*phase, Phase::Open)
            || self.readers.load(Ordering::Acquire) == 0
        {
            return Err(unavailable());
        }
        self.engines
            .try_update(Ordering::AcqRel, Ordering::Acquire, |n| n.checked_add(1))
            .map_err(|_| unavailable())?;
        Ok(EngineBoundary {
            gate: Some(self.clone()),
        })
    }
    pub(super) fn admit(
        self: &Arc<Self>,
        deadline: Instant,
        preserve: &AtomicBool,
    ) -> io::Result<Admission> {
        let mut phase = match self.phase.try_lock() {
            Ok(phase) => phase,
            Err(std::sync::TryLockError::WouldBlock) => {
                return Err(io::Error::new(
                    io::ErrorKind::WouldBlock,
                    super::BoundaryBusy,
                ));
            }
            Err(_) => return Err(unavailable()),
        };
        if self.failed()
            || !matches!(*phase, Phase::Open)
            || self.engines.load(Ordering::Acquire) == 0
        {
            return Err(unavailable());
        }
        if self.readers.load(Ordering::Acquire) != 0 {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                super::BoundaryBusy,
            ));
        }
        // A final engine retirement may have happened between the first engine
        // observation and the last reader's release. Recheck AFTER acquiring
        // that release; the metadata mutex now excludes another boundary entry.
        if self.failed() || self.engines.load(Ordering::Acquire) == 0 {
            return Err(unavailable());
        }
        // Publication may expire immediately (DELAY0). Arm preservation under
        // the same metadata lock BEFORE a worker can observe Publishing/expiry.
        // Rejected/busy admission never arms it; no callback runs here.
        preserve.store(true, Ordering::Release);
        *phase = Phase::Publishing(deadline);
        Ok(Admission {
            gate: self.clone(),
            published: false,
        })
    }
}

/// Opaque public type solely for the public JobPort trait's default no-op.
/// Clients cannot create a lease on the actual Control's private Gate.
pub struct Boundary(Option<Arc<Gate>>);
impl Boundary {
    pub(crate) fn untracked() -> Self {
        Self(None)
    }
}
impl Drop for Boundary {
    fn drop(&mut self) {
        if let Some(gate) = &self.0 {
            gate.readers.fetch_sub(1, Ordering::AcqRel);
        }
    }
}
pub struct EngineBoundary {
    gate: Option<Arc<Gate>>,
}
impl EngineBoundary {
    pub(crate) fn untracked() -> Self {
        Self { gate: None }
    }
    /// Called only while the final boundary lease still excludes admission.
    pub(crate) fn retire(mut self) {
        if let Some(gate) = self.gate.take() {
            gate.engines.fetch_sub(1, Ordering::AcqRel);
        }
    }
}
impl Drop for EngineBoundary {
    fn drop(&mut self) {
        if let Some(gate) = &self.gate {
            // Panic/unknown exit cannot leave an apparently idle live engine.
            gate.failed.store(true, Ordering::Release);
            gate.engines.fetch_sub(1, Ordering::AcqRel);
        }
    }
}
pub(crate) struct Admission {
    gate: Arc<Gate>,
    published: bool,
}
impl Admission {
    pub(crate) fn published(mut self) {
        // Only Gate::admit can construct this one-shot guard, and its Publishing
        // phase is never reset. A known durable commit must not report metadata
        // contention as uncertainty. The failed bit is deliberately untouched.
        self.gate.published.store(true, Ordering::Release);
        self.published = true;
    }
}
impl Drop for Admission {
    fn drop(&mut self) {
        if !self.published {
            self.gate.failed.store(true, Ordering::Release);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    fn active() -> (Arc<Gate>, EngineBoundary) {
        let gate = Gate::new();
        let initial = gate.enter().unwrap();
        let engine = gate.engine().unwrap();
        drop(initial);
        (gate, engine)
    }
    fn admit(gate: &Arc<Gate>, deadline: Instant) -> io::Result<Admission> {
        gate.admit(deadline, &AtomicBool::new(false))
    }
    #[test]
    fn validation_or_effect_first_rejects_before_intent_and_does_not_poison_retry() {
        let (gate, engine) = active();
        let phase = gate.enter().unwrap();
        let nested = gate.enter().unwrap();
        let preserve = AtomicBool::new(false);
        let rejected = gate
            .admit(Instant::now() + Duration::from_secs(1), &preserve)
            .err()
            .unwrap();
        assert!(
            rejected
                .get_ref()
                .unwrap()
                .is::<super::super::BoundaryBusy>()
        );
        assert!(!preserve.load(Ordering::Acquire));
        assert!(admit(&gate, Instant::now() + Duration::from_secs(1)).is_err());
        assert!(matches!(*gate.phase.lock().unwrap(), Phase::Open));
        assert!(!gate.failed());
        drop(nested);
        drop(phase);
        let intent = admit(&gate, Instant::now() + Duration::from_secs(1)).unwrap();
        assert!(gate.probe().unwrap().is_none());
        intent.published();
        assert!(gate.probe().unwrap().is_some());
        engine.retire();
    }
    #[test]
    fn intent_first_cannot_enter_validation_before_publication_and_never_replays() {
        let (gate, engine) = active();
        let intent = admit(&gate, Instant::now() + Duration::from_secs(1)).unwrap();
        assert!(gate.probe().unwrap().is_none());
        assert!(admit(&gate, Instant::now() + Duration::from_secs(1)).is_err());
        intent.published();
        assert!(gate.probe().unwrap().is_some());
        assert!(admit(&gate, Instant::now() + Duration::from_secs(1)).is_err());
        engine.retire();
    }
    #[test]
    fn uncertain_publication_or_engine_unwind_cannot_publish_or_reenter() {
        let (gate, engine) = active();
        drop(admit(&gate, Instant::now() + Duration::from_secs(1)).unwrap());
        assert!(gate.probe().is_err());
        engine.retire();
        let (gate, engine) = active();
        drop(engine);
        assert!(admit(&gate, Instant::now() + Duration::from_secs(1)).is_err());
        assert!(gate.probe().is_err());
    }
    #[test]
    fn deadline_zero_and_retired_engine_cannot_create_a_cleanup_opportunity() {
        let (gate, engine) = active();
        let preserve = AtomicBool::new(false);
        let intent = gate.admit(Instant::now(), &preserve).unwrap();
        assert!(preserve.load(Ordering::Acquire));
        assert!(gate.probe().is_err());
        drop(intent);
        engine.retire();
        let (gate, engine) = active();
        let final_phase = gate.enter().unwrap();
        engine.retire();
        drop(final_phase);
        assert!(admit(&gate, Instant::now() + Duration::from_secs(1)).is_err());
    }
    #[test]
    fn durable_publication_after_expired_engine_is_not_a_cleanup_receipt() {
        let (gate, engine) = active();
        let intent = admit(&gate, Instant::now()).unwrap();
        drop(engine);
        assert!(gate.failed());
        intent.published();
        assert!(gate.failed());
        assert!(gate.probe().is_err());
        assert!(admit(&gate, Instant::now() + Duration::from_secs(1)).is_err());
    }
    #[test]
    fn known_commit_publication_needs_no_worker_metadata_lock() {
        let (gate, engine) = active();
        let intent = admit(&gate, Instant::now() + Duration::from_secs(1)).unwrap();
        let worker_metadata = gate.phase.lock().unwrap();
        // The former try_lock implementation deterministically failed here.
        intent.published();
        assert!(gate.published.load(Ordering::Acquire));
        assert!(!gate.failed());
        drop(worker_metadata);
        assert!(gate.probe().unwrap().is_some());
        engine.retire();
    }
}
