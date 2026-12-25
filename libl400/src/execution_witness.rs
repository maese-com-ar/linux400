//! Test-only passive evidence, never a cancellation token or authority source.
//! Writers use bounded atomics and a nonblocking eventfd; no callback or wait.
#![cfg(test)]
use crate::compiler::cl_dynamic::Step;
use std::{
    cell::{Cell, RefCell},
    io,
    marker::PhantomData,
    os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
};

const CAPACITY: usize = 2048;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u64)]
pub(crate) enum Kind {
    EngineStatement = 1,
    EndIntentImmediate,
    EndIntentControlled,
    CancelFlagSet,
    EngineObservedExplicit,
    EngineObservedDeadline,
    EngineObservedPeer,
    EngineReturnedOk,
    EngineReturnedErr,
    RpcEntered,
    RpcReleased,
    RpcUncertain,
    ChildReaped,
    TerminalCommitted,
    ReplyWrittenSuccess,
    ReplyWrittenError,
    HoldRejected,
    ProcessHeldAcknowledged,
    ProcessReleaseAcknowledged,
    EngineExitClass,
    BrokerStopState,
    EngineAmbientRefusal,
}
impl Kind {
    fn decode(raw: u64) -> Option<Self> {
        Some(match raw {
            1 => Self::EngineStatement,
            2 => Self::EndIntentImmediate,
            3 => Self::EndIntentControlled,
            4 => Self::CancelFlagSet,
            5 => Self::EngineObservedExplicit,
            6 => Self::EngineObservedDeadline,
            7 => Self::EngineObservedPeer,
            8 => Self::EngineReturnedOk,
            9 => Self::EngineReturnedErr,
            10 => Self::RpcEntered,
            11 => Self::RpcReleased,
            12 => Self::RpcUncertain,
            13 => Self::ChildReaped,
            14 => Self::TerminalCommitted,
            15 => Self::ReplyWrittenSuccess,
            16 => Self::ReplyWrittenError,
            17 => Self::HoldRejected,
            18 => Self::ProcessHeldAcknowledged,
            19 => Self::ProcessReleaseAcknowledged,
            20 => Self::EngineExitClass,
            21 => Self::BrokerStopState,
            22 => Self::EngineAmbientRefusal,
            _ => return None,
        })
    }
}
struct Slot {
    ready: AtomicU64,
    job: AtomicU64,
    kind: AtomicU64,
    detail: AtomicU64,
}
impl Slot {
    fn new() -> Self {
        Self {
            ready: AtomicU64::new(0),
            job: AtomicU64::new(0),
            kind: AtomicU64::new(0),
            detail: AtomicU64::new(0),
        }
    }
}
#[derive(Clone, Debug)]
pub(crate) struct Event {
    pub(crate) sequence: u64,
    pub(crate) job: u64,
    pub(crate) kind: Kind,
    pub(crate) detail: u64,
}
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Incomplete {
    Lost,
    PublicationPending,
    Invalid,
}
pub(crate) struct Trace {
    next: AtomicUsize,
    lost: AtomicBool,
    notified: AtomicBool,
    slots: Box<[Slot]>,
    wake: OwnedFd,
    root: PathBuf,
    namespace: (u64, u64),
}
impl Trace {
    /// Called by a trusted fixture before dispatch, never in an engine callback.
    pub(crate) fn new(root: &Path) -> io::Result<Arc<Self>> {
        let metadata = root.symlink_metadata()?;
        if !metadata.is_dir() || metadata.file_type().is_symlink() {
            return Err(io::Error::other(
                "Witness requires actual private catalog root",
            ));
        }
        let fd = unsafe { libc::eventfd(0, libc::EFD_NONBLOCK | libc::EFD_CLOEXEC) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let wake = unsafe { OwnedFd::from_raw_fd(fd) };
        Ok(Arc::new(Self {
            next: AtomicUsize::new(0),
            lost: AtomicBool::new(false),
            notified: AtomicBool::new(false),
            slots: (0..CAPACITY).map(|_| Slot::new()).collect(),
            wake,
            root: root.into(),
            namespace: (metadata.dev(), metadata.ino()),
        }))
    }
    pub(crate) fn matches_root(&self, root: &Path) -> bool {
        root == self.root.as_path()
            && root.symlink_metadata().is_ok_and(|m| {
                m.is_dir() && !m.file_type().is_symlink() && (m.dev(), m.ino()) == self.namespace
            })
    }
    pub(crate) fn wake_fd(&self) -> RawFd {
        self.wake.as_raw_fd()
    }
    pub(crate) fn invalidate(&self) {
        self.lost.store(true, Ordering::Release);
    }
    pub(crate) fn record(&self, job: u64, kind: Kind, detail: u64) {
        let index = self.next.fetch_add(1, Ordering::Relaxed);
        let Some(slot) = self.slots.get(index) else {
            self.invalidate();
            return;
        };
        let sequence = index as u64 + 1;
        slot.job.store(job, Ordering::Relaxed);
        slot.kind.store(kind as u64, Ordering::Relaxed);
        slot.detail.store(detail, Ordering::Relaxed);
        slot.ready.store(sequence, Ordering::Release);
        if kind == Kind::EngineStatement && !self.notified.swap(true, Ordering::AcqRel) {
            let value: u64 = 1;
            if unsafe { libc::write(self.wake.as_raw_fd(), (&value as *const u64).cast(), 8) } != 8
            {
                self.invalidate();
            }
        }
    }
    /// Readers run outside engine/catalog/Control locks. A hole is not skipped.
    pub(crate) fn snapshot(&self) -> Result<Vec<Event>, Incomplete> {
        if self.lost.load(Ordering::Acquire) {
            return Err(Incomplete::Lost);
        }
        let count = self.next.load(Ordering::Acquire);
        if count > CAPACITY {
            return Err(Incomplete::Lost);
        }
        let mut result = Vec::with_capacity(count);
        for (index, slot) in self.slots[..count].iter().enumerate() {
            let sequence = index as u64 + 1;
            if slot.ready.load(Ordering::Acquire) != sequence {
                return Err(Incomplete::PublicationPending);
            }
            result.push(Event {
                sequence,
                job: slot.job.load(Ordering::Relaxed),
                kind: Kind::decode(slot.kind.load(Ordering::Relaxed)).ok_or(Incomplete::Invalid)?,
                detail: slot.detail.load(Ordering::Relaxed),
            });
        }
        if self.lost.load(Ordering::Acquire) {
            return Err(Incomplete::Lost);
        }
        Ok(result)
    }
}

struct Binding {
    trace: Arc<Trace>,
    job: u64,
}
thread_local! {
    static CURRENT: RefCell<Option<Binding>> = const { RefCell::new(None) };
    static CURRENT_CHECKPOINT: Cell<Option<Step>> = const { Cell::new(None) };
}
pub(crate) struct Scope {
    previous: Option<Binding>,
    _thread: PhantomData<Rc<()>>,
}
impl Drop for Scope {
    fn drop(&mut self) {
        CURRENT.with(|v| *v.borrow_mut() = self.previous.take());
    }
}
/// Only the actual manager dispatch binds the already claimed durable number.
pub(crate) fn bind(trace: Arc<Trace>, job: u64) -> Scope {
    Scope {
        previous: CURRENT.with(|v| v.replace(Some(Binding { trace, job }))),
        _thread: PhantomData,
    }
}
pub(crate) fn current(kind: Kind, detail: u64) {
    CURRENT.with(|v| {
        if let Some(b) = &*v.borrow() {
            b.trace.record(b.job, kind, detail);
        }
    });
}
pub(crate) struct Checkpoint {
    previous: Option<Step>,
    _thread: PhantomData<Rc<()>>,
}
impl Drop for Checkpoint {
    fn drop(&mut self) {
        CURRENT_CHECKPOINT.with(|v| v.set(self.previous));
    }
}
pub(crate) fn checkpoint(step: Step) -> Checkpoint {
    Checkpoint {
        previous: CURRENT_CHECKPOINT.with(|v| v.replace(Some(step))),
        _thread: PhantomData,
    }
}
pub(crate) fn current_checkpoint() -> Option<Step> {
    CURRENT_CHECKPOINT.with(Cell::get)
}
/// Low bit records the concurrent job flag, never an owned acknowledgement.
/// The other bits identify the first actual ambient veto, without resampling.
pub(crate) fn ambient_detail(cause: crate::cancellation::Reason, job_flag: bool) -> u64 {
    use crate::cancellation::Reason;
    let reason = match cause {
        Reason::ExplicitCancellation => 2,
        Reason::ElapsedDeadline => 4,
        Reason::PeerDisconnected => 8,
    };
    reason | u64::from(job_flag)
}

/// This records an actual reason observation during the engine's real checkpoint;
/// it does not reinterpret a generic Host error or acknowledge cancellation.
pub(crate) fn cancellation_observed(reason: crate::cancellation::Reason) {
    if current_checkpoint().is_some() {
        current(
            match reason {
                crate::cancellation::Reason::ExplicitCancellation => Kind::EngineObservedExplicit,
                crate::cancellation::Reason::ElapsedDeadline => Kind::EngineObservedDeadline,
                crate::cancellation::Reason::PeerDisconnected => Kind::EngineObservedPeer,
            },
            0,
        );
    }
}
pub(crate) fn terminal_detail(state: crate::scheduler::JobState) -> Option<u64> {
    use crate::scheduler::JobState;
    Some(match state {
        JobState::Ended => 1,
        JobState::Interrupted => 2,
        JobState::Completed => 3,
        JobState::Failed => 4,
        JobState::Cancelled => 5,
        _ => return None,
    })
}

/// Evidence of safe interruption only; never an ENDJOB completion acknowledgement.
pub(crate) fn verify_interruption_after_join(
    events: &[Event],
    job: u64,
    actual_primary: u32,
) -> Result<(), &'static str> {
    let rows: Vec<_> = events.iter().filter(|e| e.job == job).collect();
    let first = |kind, after| {
        rows.iter()
            .copied()
            .find(|e| e.kind == kind && e.sequence > after)
            .ok_or(match kind {
                Kind::RpcEntered => "no RPC entry",
                Kind::EngineStatement => "no live engine statement",
                Kind::EndIntentImmediate => "no durable immediate intent after statement",
                Kind::CancelFlagSet => "no job flag publication after intent",
                Kind::EngineObservedExplicit => "no explicit cancellation at an engine checkpoint",
                Kind::EngineReturnedErr => "no engine error after cancellation",
                Kind::TerminalCommitted => "no terminal state after reap",
                _ => "missing ordered event",
            })
    };
    let entered = first(Kind::RpcEntered, 0)?;
    let body = first(Kind::EngineStatement, entered.sequence)?;
    let intent = first(Kind::EndIntentImmediate, body.sequence)?;
    // The flag store precedes this event, but the engine can observe the store
    // before the controller publishes CancelFlagSet. Do not infer an order
    // between these two post-store observations on different CPUs.
    first(Kind::CancelFlagSet, intent.sequence)?;
    let observed = first(Kind::EngineObservedExplicit, intent.sequence)?;
    let returned = first(Kind::EngineReturnedErr, observed.sequence)?;
    let released = rows
        .iter()
        .copied()
        .find(|e| e.kind == Kind::RpcReleased && e.detail == 0 && e.sequence > returned.sequence)
        .ok_or("loan not released")?;
    let reaped = rows
        .iter()
        .copied()
        .find(|e| {
            e.kind == Kind::ChildReaped
                && e.detail == u64::from(actual_primary)
                && e.sequence > released.sequence
        })
        .ok_or("actual primary not reaped after release")?;
    let terminal = first(Kind::TerminalCommitted, reaped.sequence)?;
    if terminal.detail != 2 {
        return Err("Ended requires a separate cancellation acknowledgement contract");
    }
    if rows.iter().any(|e| {
        e.sequence > intent.sequence
            && matches!(e.kind, Kind::ReplyWrittenSuccess | Kind::EngineReturnedOk)
    }) {
        return Err("success observed after ending intent");
    }
    Ok(())
}

/// Proves rejection of unsupported service suspension, not cooperative pause.
pub(crate) fn verify_busy_hold_after_join(events: &[Event], job: u64) -> Result<(), &'static str> {
    let rows: Vec<_> = events.iter().filter(|e| e.job == job).collect();
    let body = rows
        .iter()
        .find(|e| e.kind == Kind::EngineStatement)
        .ok_or("no engine body")?;
    let refused = rows
        .iter()
        .find(|e| e.kind == Kind::HoldRejected && e.detail > 0 && e.sequence > body.sequence)
        .ok_or("no live service hold rejection")?;
    if rows
        .iter()
        .any(|e| e.kind == Kind::ProcessHeldAcknowledged && e.sequence >= refused.sequence)
    {
        return Err("process-only hold must not be represented as a service pause");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn holes_or_overflow_cannot_be_reported_as_complete_evidence() {
        let root = tempfile::tempdir().unwrap();
        let trace = Trace::new(root.path()).unwrap();
        trace.next.store(1, Ordering::Relaxed);
        assert!(matches!(
            trace.snapshot(),
            Err(Incomplete::PublicationPending)
        ));
        trace.next.store(CAPACITY + 1, Ordering::Relaxed);
        assert!(matches!(trace.snapshot(), Err(Incomplete::Lost)));
    }
    #[test]
    fn reason_outside_an_engine_checkpoint_is_not_engine_cancellation() {
        let root = tempfile::tempdir().unwrap();
        let trace = Trace::new(root.path()).unwrap();
        let _scope = bind(trace.clone(), 1);
        cancellation_observed(crate::cancellation::Reason::ExplicitCancellation);
        assert!(trace.snapshot().unwrap().is_empty());
        {
            let _checkpoint = checkpoint(Step::Statement);
            {
                let _nested = checkpoint(Step::Expression);
                assert_eq!(current_checkpoint(), Some(Step::Expression));
            }
            assert_eq!(current_checkpoint(), Some(Step::Statement));
            cancellation_observed(crate::cancellation::Reason::ExplicitCancellation);
        }
        assert_eq!(current_checkpoint(), None);
        let events = trace.snapshot().unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, Kind::EngineObservedExplicit);
        assert_eq!(events[0].job, 1);
        assert_eq!(events[0].sequence, 1);
    }
    #[test]
    fn nonblocking_notification_does_not_stop_statement_recording() {
        let root = tempfile::tempdir().unwrap();
        let trace = Trace::new(root.path()).unwrap();
        assert!(trace.wake_fd() >= 0);
        trace.record(1, Kind::EngineStatement, 0);
        trace.record(1, Kind::EngineStatement, 0);
        assert_eq!(trace.snapshot().unwrap().len(), 2);
    }

    #[test]
    fn neither_a_job_flag_nor_a_generic_error_proves_the_engine_observed_cancellation() {
        let root = tempfile::tempdir().unwrap();
        let trace = Trace::new(root.path()).unwrap();
        for (kind, detail) in [
            (Kind::RpcEntered, 1),
            (Kind::EngineStatement, 0),
            (Kind::EndIntentImmediate, 0),
            (Kind::CancelFlagSet, 0),
            (Kind::EngineAmbientRefusal, 1),
            (Kind::EngineReturnedErr, 0),
            (Kind::RpcReleased, 0),
            (Kind::ChildReaped, 321),
            (Kind::TerminalCommitted, 2),
        ] {
            trace.record(1, kind, detail);
        }
        assert_eq!(
            verify_interruption_after_join(&trace.snapshot().unwrap(), 1, 321),
            Err("no explicit cancellation at an engine checkpoint")
        );
    }

    #[test]
    fn a_constructor_or_another_job_cannot_substitute_for_an_engine_body() {
        let root = tempfile::tempdir().unwrap();
        let trace = Trace::new(root.path()).unwrap();
        trace.record(1, Kind::RpcEntered, 1);
        trace.record(2, Kind::EngineStatement, 0);
        trace.record(1, Kind::EndIntentImmediate, 0);
        assert!(verify_interruption_after_join(&trace.snapshot().unwrap(), 1, 0).is_err());
        assert!(verify_busy_hold_after_join(&trace.snapshot().unwrap(), 1).is_err());
    }
}
