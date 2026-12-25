//! Live, one-shot controlled-stop arbitration. Never serialized or a receipt.
//! Metadata locks are released before validation, effects or persistence. The
//! reader count is an admission lease, not permission to finish or replay work.
use std::{
    io,
    marker::PhantomData,
    rc::Rc,
    sync::{
        Arc, Mutex, OnceLock,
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
    preparing: AtomicBool,
    readers: AtomicUsize,
    engines: AtomicUsize,
    failed: AtomicBool,
    published: AtomicBool,
    admission_deadline: OnceLock<Instant>,
}
fn unavailable() -> io::Error {
    io::Error::other("Controlled-stop boundary unavailable; no acknowledgement")
}
impl Gate {
    pub(super) fn new() -> Arc<Self> {
        Arc::new(Self {
            phase: Mutex::new(Phase::Open),
            preparing: AtomicBool::new(false),
            readers: AtomicUsize::new(0),
            engines: AtomicUsize::new(0),
            failed: AtomicBool::new(false),
            published: AtomicBool::new(false),
            admission_deadline: OnceLock::new(),
        })
    }
    pub(super) fn failed(&self) -> bool {
        self.failed.load(Ordering::Acquire) || self.phase.is_poisoned()
    }
    pub(super) fn invalidate(&self) {
        self.failed.store(true, Ordering::Release);
    }
    pub(super) fn quiescent(&self) -> bool {
        self.published.load(Ordering::Acquire)
            && self.readers.load(Ordering::Acquire) == 0
            && self.engines.load(Ordering::Acquire) == 0
            && !self.failed()
    }
    // Give one controller a turn during in-memory snapshot preparation. It
    // cannot block an existing lease, create a request or authorize an effect.
    pub(super) fn prepare(&self) -> io::Result<Preparation<'_>> {
        if self.failed()
            || self.admission_deadline.get().is_some()
            || self
                .preparing
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .is_err()
        {
            return Err(unavailable());
        }
        Ok(Preparation(&self.preparing))
    }
    fn pending_expired(&self) -> bool {
        !self.published.load(Ordering::Acquire)
            && self
                .admission_deadline
                .get()
                .is_some_and(|deadline| Instant::now() >= *deadline)
    }
    fn probe(self: &Arc<Self>) -> io::Result<Option<Boundary>> {
        if self.failed() {
            return Err(unavailable());
        }
        // The original deadline remains observable even if a metadata reader
        // is descheduled while holding phase. Never fall back to a longer host
        // deadline merely because that lock is busy.
        if self.pending_expired() {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "Controlled publication grace expired",
            ));
        }
        // A tight sequence of CL checks can otherwise reacquire every
        // gap while the controller serializes the next snapshot. Only a
        // live, bounded worker *between* leases yields its turn. In
        // particular a nested pre/post check must still finish. This is
        // advisory: if entry races this load, admit still sees the reader.
        if self.preparing.load(Ordering::Acquire)
            && self.readers.load(Ordering::Acquire) == 0
            && self.engines.load(Ordering::Acquire) != 0
            && self.admission_deadline.get().is_none()
            && super::super::bound_deadline().is_some()
        {
            return Ok(None);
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
                Ok(Some(Boundary {
                    gate: Some(self.clone()),
                    _thread: PhantomData,
                }))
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
            if let Some(_cause) = super::super::ambient_reason() {
                #[cfg(test)]
                if crate::execution_witness::current_checkpoint().is_some() {
                    crate::execution_witness::current(
                        crate::execution_witness::Kind::EngineAmbientRefusal,
                        crate::execution_witness::ambient_detail(
                            _cause,
                            super::super::job_requested(),
                        ),
                    );
                }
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
            _thread: PhantomData,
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
        // Preserve must precede even this lock-free deadline exposure: DELAY0
        // can make a worker leave before phase's metadata lock is released.
        if self.admission_deadline.set(deadline).is_err() {
            self.failed.store(true, Ordering::Release);
            return Err(unavailable());
        }
        *phase = Phase::Publishing(deadline);
        Ok(Admission {
            gate: self.clone(),
            published: false,
        })
    }
}

/// Opaque public type solely for the public JobPort trait's default no-op.
/// Clients cannot create a lease on the actual Control's private Gate.
///
/// ```compile_fail
/// fn require_send<T: Send>() {}
/// require_send::<l400::compiler::cl_dynamic::resource::Boundary>();
/// ```
/// ```compile_fail
/// fn require_sync<T: Sync>() {}
/// require_sync::<l400::compiler::cl_dynamic::resource::Boundary>();
/// ```
pub struct Boundary {
    gate: Option<Arc<Gate>>,
    _thread: PhantomData<Rc<()>>,
}
impl Boundary {
    pub(crate) fn untracked() -> Self {
        Self {
            gate: None,
            _thread: PhantomData,
        }
    }
}
impl Drop for Boundary {
    fn drop(&mut self) {
        if let Some(gate) = &self.gate {
            gate.readers.fetch_sub(1, Ordering::AcqRel);
        }
    }
}
/// Scoped to the actual engine/RPC thread, like its TLS provenance binding.
///
/// ```compile_fail
/// fn require_send<T: Send>() {}
/// require_send::<l400::compiler::cl_dynamic::resource::EngineBoundary>();
/// ```
/// ```compile_fail
/// fn require_sync<T: Sync>() {}
/// require_sync::<l400::compiler::cl_dynamic::resource::EngineBoundary>();
/// ```
pub struct EngineBoundary {
    gate: Option<Arc<Gate>>,
    _thread: PhantomData<Rc<()>>,
}
impl EngineBoundary {
    pub(crate) fn untracked() -> Self {
        Self {
            gate: None,
            _thread: PhantomData,
        }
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
/// Clears even on failed validation or unwind, before persistence starts.
#[must_use]
pub(crate) struct Preparation<'a>(&'a AtomicBool);
impl Drop for Preparation<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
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
    fn peer_and_outer_vetoes_are_distinct_from_the_job_flag() {
        use crate::execution_witness::{Kind, Trace, bind, checkpoint};
        use std::os::unix::net::UnixStream;
        let root = tempfile::tempdir().unwrap();
        let trace = Trace::new(root.path()).unwrap();
        let _identity = bind(trace.clone(), 1);
        let gate = Gate::new();
        let _checkpoint = checkpoint(crate::compiler::cl_dynamic::Step::Expression);
        for job in [false, true] {
            crate::cancellation::job_scope(Arc::new(AtomicBool::new(job)), || {
                let (monitor, peer) = UnixStream::pair().unwrap();
                crate::cancellation::peer(monitor, || {
                    peer.shutdown(std::net::Shutdown::Write).unwrap();
                    assert!(gate.enter().is_ok());
                    drop(peer);
                    assert!(gate.enter().is_err());
                    crate::cancellation::scope(Arc::new(AtomicBool::new(true)), || {
                        assert!(gate.enter().is_err());
                    });
                });
            });
        }
        let events = trace.snapshot().unwrap();
        assert!(events.iter().all(|e| e.kind == Kind::EngineAmbientRefusal));
        assert_eq!(
            events.iter().map(|e| e.detail).collect::<Vec<_>>(),
            [8, 2, 9, 3]
        );
    }

    #[test]
    fn ambient_failure_inside_the_engine_does_not_prove_owned_cancellation() {
        use crate::execution_witness::{Kind, Trace, bind, checkpoint};
        let root = tempfile::tempdir().unwrap();
        let trace = Trace::new(root.path()).unwrap();
        let _identity = bind(trace.clone(), 1);
        let gate = Gate::new();
        let requested = Arc::new(AtomicBool::new(false));
        crate::cancellation::job_scope(requested.clone(), || {
            crate::cancellation::deadline(Duration::ZERO, || {
                assert!(gate.enter().is_err());
                assert!(trace.snapshot().unwrap().is_empty());
                let _checkpoint = checkpoint(crate::compiler::cl_dynamic::Step::Statement);
                assert!(gate.enter().is_err());
                requested.store(true, Ordering::Release);
                assert!(gate.enter().is_err());
            });
        });
        let events = trace.snapshot().unwrap();
        assert_eq!(events.len(), 2);
        for (index, event) in events.iter().enumerate() {
            assert_eq!(event.job, 1);
            assert_eq!(event.kind, Kind::EngineAmbientRefusal);
            assert_eq!(event.detail, 4 | index as u64);
        }
        assert!(gate.enter().is_ok());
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
    fn controller_turn_defers_only_between_leases_and_never_admits_a_reader() {
        let (gate, engine) = active();
        let preserve = AtomicBool::new(false);
        let outer = gate.enter().unwrap();
        let turn = gate.prepare().unwrap();
        assert!(gate.prepare().is_err());
        crate::cancellation::deadline(Duration::from_secs(1), || {
            let inner = gate.probe().unwrap().expect("nested lease");
            let busy = gate.admit(Instant::now(), &preserve).err().unwrap();
            assert!(busy.get_ref().unwrap().is::<super::super::BoundaryBusy>());
            drop(inner);
            assert!(gate.probe().unwrap().is_some());
            drop(outer);
            assert!(gate.probe().unwrap().is_none());
            assert!(!preserve.load(Ordering::Acquire));
            assert!(gate.admission_deadline.get().is_none());
        });
        // An unbounded caller never waits on a speculative request.
        assert!(gate.probe().unwrap().is_some());
        drop(turn);
        crate::cancellation::deadline(Duration::from_secs(1), || {
            assert!(gate.probe().unwrap().is_some());
        });
        engine.retire();
    }
    #[test]
    fn preparation_unwind_cannot_delay_a_worker_or_replace_publication() {
        let (gate, engine) = active();
        let aborted = std::panic::catch_unwind(|| {
            let _turn = gate.prepare().unwrap();
            panic!("snapshot rejected");
        });
        assert!(aborted.is_err());
        crate::cancellation::deadline(Duration::from_secs(1), || {
            assert!(gate.probe().unwrap().is_some());
            let turn = gate.prepare().unwrap();
            assert!(gate.probe().unwrap().is_none());
            let intent = admit(&gate, Instant::now() + Duration::from_secs(1)).unwrap();
            drop(turn);
            assert!(gate.prepare().is_err());
            assert!(gate.probe().unwrap().is_none());
            intent.published();
            assert!(gate.probe().unwrap().is_some());
        });
        engine.retire();
    }
    #[test]
    fn preparation_does_not_hide_a_worker_deadline_or_engine_retirement() {
        let (gate, engine) = active();
        let final_lease = gate.enter().unwrap();
        let _turn = gate.prepare().unwrap();
        crate::cancellation::deadline(Duration::ZERO, || {
            assert!(gate.enter().is_err());
        });
        engine.retire();
        drop(final_lease);
        let preserve = AtomicBool::new(false);
        assert!(gate.admit(Instant::now(), &preserve).is_err());
        assert!(!preserve.load(Ordering::Acquire));
        assert!(gate.admission_deadline.get().is_none());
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
    #[test]
    fn expired_original_grace_is_observed_while_phase_metadata_is_locked() {
        let (gate, engine) = active();
        let intent = admit(&gate, Instant::now()).unwrap();
        let _reader = gate.phase.lock().unwrap();
        let error = crate::cancellation::deadline(Duration::from_secs(5), || gate.enter())
            .err()
            .unwrap();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert!(gate.pending_expired());
        drop(intent);
        engine.retire();
    }
    #[test]
    fn published_intent_is_not_quiescence_and_late_failure_is_sticky() {
        let (gate, engine) = active();
        let intent = admit(&gate, Instant::now() + Duration::from_secs(1)).unwrap();
        intent.published();
        assert!(!gate.quiescent());
        engine.retire();
        assert!(gate.quiescent());
        gate.failed.store(true, Ordering::Release);
        assert!(!gate.quiescent());
        assert!(gate.published.load(Ordering::Acquire));
        assert!(gate.probe().is_err());
    }
    #[test]
    fn metadata_poison_after_publication_cannot_keep_a_receipt_eligible() {
        let (gate, engine) = active();
        admit(&gate, Instant::now() + Duration::from_secs(1))
            .unwrap()
            .published();
        engine.retire();
        assert!(gate.quiescent());
        let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _metadata = gate.phase.lock().unwrap();
            panic!("owned metadata fault model");
        }));
        assert!(unwound.is_err());
        assert!(gate.failed());
        assert!(!gate.quiescent());
        assert!(gate.published.load(Ordering::Acquire));
        assert!(gate.probe().is_err());
    }
    #[test]
    fn reader_or_engine_overflow_never_wraps_into_an_idle_boundary() {
        let gate = Gate::new();
        gate.readers.store(usize::MAX, Ordering::Release);
        assert!(gate.probe().is_err());
        assert_eq!(gate.readers.load(Ordering::Acquire), usize::MAX);
        let gate = Gate::new();
        let _boundary = gate.enter().unwrap();
        gate.engines.store(usize::MAX, Ordering::Release);
        assert!(gate.engine().is_err());
        assert_eq!(gate.engines.load(Ordering::Acquire), usize::MAX);
    }
}
