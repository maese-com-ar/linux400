//! Owned-stop provenance, not an execution capability or an Ended receipt.
//! No parsing of diagnostic strings; no callbacks or cleanup from Drop.
use crate::service::activation::Owner;
use std::{
    cell::RefCell,
    fmt,
    marker::PhantomData,
    rc::Rc,
    sync::{
        Arc, OnceLock, Weak,
        atomic::{AtomicBool, Ordering},
    },
};

mod boundary;
pub use boundary::{Boundary, EngineBoundary};

/// Only rejected admission before preservation/intent may carry this type.
#[derive(Debug)]
pub(crate) struct BoundaryBusy;
impl fmt::Display for BoundaryBusy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Controlled-stop boundary busy; no intent persisted")
    }
}
impl std::error::Error for BoundaryBusy {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Immediate,
    Controlled,
}
struct Intent {
    control: Arc<()>,
    mode: Mode,
}
/// One instance per actual owned Control. No serialized/client constructor.
pub(crate) struct Signal {
    identity: Arc<()>,
    immediate: OnceLock<Arc<Intent>>,
    controlled: OnceLock<Arc<Intent>>,
    boundary: Arc<boundary::Gate>,
}
impl Signal {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self {
            identity: Arc::new(()),
            immediate: OnceLock::new(),
            controlled: OnceLock::new(),
            boundary: boundary::Gate::new(),
        })
    }
    /// Actual Control calls only after successful durable mark_ending, while
    /// retaining its identity/ownership lock. A restart creates a new identity.
    pub(crate) fn issue_after_durable_intent(&self, mode: Mode) {
        let slot = match mode {
            Mode::Immediate => &self.immediate,
            Mode::Controlled => &self.controlled,
        };
        slot.get_or_init(|| {
            Arc::new(Intent {
                control: self.identity.clone(),
                mode,
            })
        });
    }
    fn matches(&self, intent: &Arc<Intent>) -> bool {
        let current = match intent.mode {
            Mode::Immediate => self.immediate.get(),
            Mode::Controlled => self.controlled.get(),
        };
        !self.boundary.failed()
            && !(intent.mode == Mode::Controlled && self.immediate.get().is_some())
            && Arc::ptr_eq(&intent.control, &self.identity)
            && current.is_some_and(|current| Arc::ptr_eq(current, intent))
    }
    pub(crate) fn preparing_controlled(&self) -> std::io::Result<boundary::Preparation<'_>> {
        self.boundary.prepare()
    }
    pub(crate) fn try_admit_controlled(
        &self,
        deadline: std::time::Instant,
        preserve: &AtomicBool,
    ) -> std::io::Result<boundary::Admission> {
        self.boundary.admit(deadline, preserve)
    }
    pub(crate) fn bind(self: &Arc<Self>, owner: Owner) -> RpcScope {
        let state = Arc::new(Invocation {
            owner,
            signal: self.clone(),
            invalid: AtomicBool::new(false),
            taken: AtomicBool::new(false),
            exit: OnceLock::new(),
        });
        let previous = CURRENT.with(|v| v.replace(Some(state.clone())));
        RpcScope {
            state,
            previous,
            _thread: PhantomData,
        }
    }
    pub(crate) fn accept(&self, exit: EngineExit) -> Option<RecognizedStop> {
        if self.matches(&exit.intent) {
            Some(RecognizedStop {
                _intent: exit.intent,
                _owner: exit.owner,
            })
        } else {
            None
        }
    }
    pub(crate) fn recognizes_controlled(&self, stop: &RecognizedStop) -> bool {
        stop.controlled() && self.matches(&stop._intent) && self.boundary.quiescent()
    }
    pub(crate) fn invalidate(&self) {
        self.boundary.invalidate();
    }
}

struct Invocation {
    owner: Owner,
    signal: Arc<Signal>,
    invalid: AtomicBool,
    taken: AtomicBool,
    exit: OnceLock<EngineExit>,
}
thread_local! { static CURRENT: RefCell<Option<Arc<Invocation>>> = const { RefCell::new(None) }; }

fn current_boundary(owner: &Owner) -> std::io::Result<Option<Arc<boundary::Gate>>> {
    CURRENT.with(|value| {
        let current = value.borrow();
        let Some(current) = current.as_ref() else {
            return Ok(None);
        };
        if current.owner != *owner || current.invalid.load(Ordering::Acquire) {
            return Err(std::io::Error::other(
                "Owned CL boundary association changed",
            ));
        }
        Ok(Some(current.signal.boundary.clone()))
    })
}
pub(crate) fn enter_boundary(owner: &Owner) -> std::io::Result<Boundary> {
    current_boundary(owner)?.map_or_else(|| Ok(Boundary::untracked()), |gate| gate.enter())
}
pub(crate) fn enter_engine(owner: &Owner) -> std::io::Result<EngineBoundary> {
    current_boundary(owner)?.map_or_else(|| Ok(EngineBoundary::untracked()), |gate| gate.engine())
}

/// Public only as an opaque CL error payload. It cannot be constructed or
/// deserialized by providers/clients and does not itself acknowledge engine exit.
pub struct Stop {
    intent: Arc<Intent>,
    invocation: Weak<Invocation>,
}
impl fmt::Debug for Stop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("OwnedStop(opaque)")
    }
}
#[derive(Clone)]
pub(crate) struct EngineExit {
    intent: Arc<Intent>,
    owner: Owner,
}
/// Recognition only. Resource/SQL/Session/QTEMP cleanup is a separate boundary.
impl RecognizedStop {
    pub(crate) fn controlled(&self) -> bool {
        self._intent.mode == Mode::Controlled
    }
}
pub(crate) struct RecognizedStop {
    _intent: Arc<Intent>,
    _owner: Owner,
}

pub(crate) struct RpcScope {
    state: Arc<Invocation>,
    previous: Option<Arc<Invocation>>,
    _thread: PhantomData<Rc<()>>,
}
impl RpcScope {
    pub(crate) fn take_engine_exit(&self) -> Option<EngineExit> {
        #[cfg(test)]
        crate::execution_witness::current(
            crate::execution_witness::Kind::BrokerStopState,
            u64::from(self.state.invalid.load(Ordering::Acquire))
                | (u64::from(self.state.exit.get().is_some()) << 1),
        );
        if self.state.invalid.load(Ordering::Acquire) {
            return None;
        }
        if super::ambient_requested() {
            // The binding itself must stay rejected after a nested scope ends.
            self.state.invalid.store(true, Ordering::Release);
            return None;
        }
        let exit = self.state.exit.get()?.clone();
        if !self.state.signal.matches(&exit.intent) || self.state.taken.swap(true, Ordering::AcqRel)
        {
            return None;
        }
        Some(exit)
    }
}
impl Drop for RpcScope {
    fn drop(&mut self) {
        CURRENT.with(|v| *v.borrow_mut() = self.previous.take());
    }
}

/// Called by the actual Resource Context with its actual owner, at a CL check.
/// Controlled intent deliberately does not manufacture an immediate-stop ack.
pub(crate) fn requested(owner: &Owner) -> Option<Stop> {
    if !super::job_requested() || super::ambient_requested() {
        return None;
    }
    CURRENT.with(|v| {
        let state = v.borrow();
        let state = state.as_ref()?;
        if state.owner != *owner || state.invalid.load(Ordering::Acquire) {
            return None;
        }
        let intent = state
            .signal
            .immediate
            .get()
            .or_else(|| state.signal.controlled.get())?
            .clone();
        Some(Stop {
            intent,
            invocation: Arc::downgrade(state),
        })
    })
}

/// Only actual Context adapters call this after execute_checked(self, ...) has
/// returned and the actual local frame has left. Generic/fake JobPorts cannot
/// publish exit receipts; the generic CL helper only returns the opaque error.
pub(crate) fn actual_engine_left(owner: &Owner, stop: &Stop) {
    if super::ambient_requested() {
        return;
    }
    CURRENT.with(|v| {
        let binding = v.borrow();
        let Some(current) = binding.as_ref() else {
            return;
        };
        let Some(origin) = stop.invocation.upgrade() else {
            current.invalid.store(true, Ordering::Release);
            return;
        };
        if !Arc::ptr_eq(current, &origin)
            || current.owner != *owner
            || !current.signal.matches(&stop.intent)
            || current.invalid.load(Ordering::Acquire)
            || !super::job_requested()
        {
            current.invalid.store(true, Ordering::Release);
            return;
        }
        let exit = EngineExit {
            intent: stop.intent.clone(),
            owner: owner.clone(),
        };
        if current.exit.set(exit).is_err() {
            current.invalid.store(true, Ordering::Release);
        }
    });
}

/// Observed deadline, foreign stop or transport failure is sticky in this RPC.
pub(crate) fn note_unowned_failure() {
    CURRENT.with(|v| {
        if let Some(state) = &*v.borrow() {
            state.invalid.store(true, Ordering::Release);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    // Protocol-state units only: these do not prove durable scheduler intent,
    // real cancellation, a Context frame exit or any Ended acceptance.
    #[test]
    fn controlled_intent_is_not_an_immediate_acknowledgement() {
        let signal = Signal::new();
        signal.issue_after_durable_intent(Mode::Controlled);
        assert!(signal.immediate.get().is_none());
        assert!(signal.controlled.get().is_some());
    }
    #[test]
    fn restart_or_other_control_has_a_distinct_provenance_identity() {
        let first = Signal::new();
        let second = Signal::new();
        first.issue_after_durable_intent(Mode::Immediate);
        assert!(first.matches(first.immediate.get().unwrap()));
        assert!(!second.matches(first.immediate.get().unwrap()));
    }
    #[test]
    fn repeating_one_live_intent_does_not_mint_a_new_identity() {
        let signal = Signal::new();
        signal.issue_after_durable_intent(Mode::Immediate);
        let first = signal.immediate.get().unwrap().clone();
        signal.issue_after_durable_intent(Mode::Immediate);
        assert!(Arc::ptr_eq(&first, signal.immediate.get().unwrap()));
    }
    #[test]
    fn immediate_escalation_invalidates_an_earlier_controlled_provenance() {
        let signal = Signal::new();
        signal.issue_after_durable_intent(Mode::Controlled);
        let controlled = signal.controlled.get().unwrap().clone();
        assert!(signal.matches(&controlled));
        signal.issue_after_durable_intent(Mode::Immediate);
        assert!(!signal.matches(&controlled));
        assert!(signal.matches(signal.immediate.get().unwrap()));
    }
    #[test]
    fn invalidated_provenance_cannot_be_healed_by_reissuing_the_intent() {
        let signal = Signal::new();
        signal.issue_after_durable_intent(Mode::Controlled);
        let intent = signal.controlled.get().unwrap().clone();
        assert!(signal.matches(&intent));
        signal.invalidate();
        signal.issue_after_durable_intent(Mode::Controlled);
        assert!(!signal.matches(&intent));
    }
}
