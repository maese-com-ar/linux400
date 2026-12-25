//! Explicit owned libcob scope. Same-thread managed modules, no C calls in Drop.
use super::*;
use std::{
    collections::BTreeSet,
    rc::Rc,
    sync::{Mutex, MutexGuard, TryLockError},
    thread::{self, ThreadId},
};
#[derive(Clone, Copy)]
pub struct RuntimeOps {
    pub initialized: unsafe extern "C" fn() -> i32,
    pub init: unsafe extern "C" fn(i32, *mut *mut std::ffi::c_char),
    pub tidy: unsafe extern "C" fn() -> i32,
}
struct Slot {
    next: u64,
    owner: Option<u64>,
}
static PROCESS: Mutex<Slot> = Mutex::new(Slot {
    next: 1,
    owner: None,
});
fn take<T>(m: &Mutex<T>) -> Result<MutexGuard<'_, T>, Error> {
    m.try_lock().map_err(|e| match e {
        TryLockError::WouldBlock => Error::Busy,
        TryLockError::Poisoned(_) => Error::Unavailable,
    })
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Ready,
    Closing,
    Closed,
    Failed,
}
struct Life {
    phase: Phase,
    instances: usize,
    modules: BTreeSet<String>,
}
pub(in crate::service::activation::binder) struct Core {
    id: u64,
    thread: ThreadId,
    ops: RuntimeOps,
    life: Mutex<Life>,
}
impl Core {
    /// Read-only lifecycle gate; retaining an Arc never transfers thread ownership.
    pub(in crate::service::activation::binder) fn image_ready(&self) -> Result<(), Error> {
        self.current()?;
        if take(&self.life)?.phase != Phase::Ready {
            return Err(Error::Closing);
        }
        Ok(())
    }
    pub(in crate::service::activation::binder) fn image_identity(&self) -> (u64, [usize; 3]) {
        (
            self.id,
            [
                self.ops.initialized as usize,
                self.ops.init as usize,
                self.ops.tidy as usize,
            ],
        )
    }
    fn thread(&self) -> Result<(), Error> {
        if self.thread == thread::current().id() {
            Ok(())
        } else {
            Err(Error::OwnerChanged)
        }
    }
    fn current(&self) -> Result<(), Error> {
        self.thread()?;
        if take(&PROCESS)?.owner != Some(self.id) {
            return Err(Error::Closed);
        }
        Ok(())
    }
    pub(in crate::service::activation::binder) fn instance(
        self: &Arc<Self>,
    ) -> Result<Lease, Error> {
        self.current()?;
        let mut l = take(&self.life)?;
        match l.phase {
            Phase::Ready => {}
            Phase::Closing => return Err(Error::Closing),
            Phase::Closed => return Err(Error::Closed),
            Phase::Failed => return Err(Error::Unavailable),
        }
        // SAFETY: same thread and exclusive managed process runtime ownership.
        if unsafe { (self.ops.initialized)() } == 0 {
            l.phase = Phase::Failed;
            return Err(Error::Unavailable);
        }
        if l.instances >= 1024 {
            return Err(Error::Capacity);
        }
        l.instances += 1;
        Ok(Lease {
            core: self.clone(),
            _thread: std::marker::PhantomData,
        })
    }
    pub(in crate::service::activation::binder) fn enter(
        self: &Arc<Self>,
        module: &str,
    ) -> Result<CallGuard, Error> {
        module_name(module)?;
        self.current()?;
        let mut l = take(&self.life)?;
        match l.phase {
            Phase::Ready => {}
            Phase::Closing => return Err(Error::Closing),
            Phase::Closed => return Err(Error::Closed),
            Phase::Failed => return Err(Error::Unavailable),
        }
        // SAFETY: never query/enter this runtime from another thread.
        if unsafe { (self.ops.initialized)() } == 0 {
            l.phase = Phase::Failed;
            return Err(Error::Unavailable);
        }
        if l.modules.len() >= 32 || l.modules.contains(module) {
            return Err(Error::Busy);
        }
        l.modules.insert(module.into());
        Ok(CallGuard {
            core: self.clone(),
            module: module.into(),
            _thread: std::marker::PhantomData,
        })
    }
}
pub(in crate::service::activation::binder) struct Lease {
    pub(super) core: Arc<Core>,
    _thread: std::marker::PhantomData<Rc<()>>,
}
impl Lease {
    /// Same owner/thread/module guard as Runtime::run, with residence retained.
    pub(in crate::service::activation::binder) fn enter(
        &self,
        module: &str,
    ) -> Result<CallGuard, Error> {
        self.core.enter(module)
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        if let Ok(mut l) = self.core.life.lock() {
            if let Some(n) = l.instances.checked_sub(1) {
                l.instances = n;
            } else {
                l.phase = Phase::Failed;
            }
        }
    }
}
pub(in crate::service::activation::binder) struct CallGuard {
    core: Arc<Core>,
    module: String,
    _thread: std::marker::PhantomData<Rc<()>>,
}
impl Drop for CallGuard {
    fn drop(&mut self) {
        if let Ok(mut l) = self.core.life.lock() {
            l.modules.remove(&self.module);
        }
    }
}
/// Explicit host owner, deliberately !Send/!Sync. Drop only invalidates use;
/// failed/abandoned ownership is quarantined, never auto tidy/reinitialized.
pub struct Runtime {
    pub(super) core: Arc<Core>,
    _thread: std::marker::PhantomData<Rc<()>>,
}
impl Runtime {
    pub(in crate::service::activation::binder) fn image_core(&self) -> Result<Arc<Core>, Error> {
        self.core.image_ready()?;
        Ok(self.core.clone())
    }
    /// # Safety
    /// Ops must be the same linked compatible libcob. The host coordinates ALL
    /// libcob users through this scope; untracked init/tidy/calls are forbidden.
    /// Native modules remain linked for the whole process; no unload is allowed.
    pub unsafe fn initialize(ops: RuntimeOps) -> Result<Self, Error> {
        let mut slot = take(&PROCESS)?;
        if slot.owner.is_some() {
            return Err(Error::Busy);
        }
        // SAFETY: explicit initialization, no external runtime may be adopted.
        if unsafe { (ops.initialized)() } != 0 {
            return Err(Error::Invalid(
                "Externally initialized libcob; no adoption/tidy",
            ));
        }
        let id = slot.next;
        slot.next = slot.next.checked_add(1).ok_or(Error::Capacity)?;
        slot.owner = Some(id);
        // SAFETY: caller promises linked ops and no other libcob owner/users.
        unsafe { (ops.init)(0, std::ptr::null_mut()) };
        if unsafe { (ops.initialized)() } == 0 {
            return Err(Error::Provider("libcob initialization did not become active; managed scope quarantined, no automatic tidy/retry".into()));
        } // quarantine owner; no implicit compensation
        Ok(Self {
            core: Arc::new(Core {
                id,
                thread: thread::current().id(),
                ops,
                life: Mutex::new(Life {
                    phase: Phase::Ready,
                    instances: 0,
                    modules: BTreeSet::new(),
                }),
            }),
            _thread: std::marker::PhantomData,
        })
    }
    /// Execute an already linked consumer under its declared module key. Nested
    /// distinct modules are permitted; the same module cannot reenter recursively.
    pub fn run<R>(&self, module: &str, call: impl FnOnce() -> R) -> Result<R, Error> {
        let _guard = self.core.enter(module)?;
        Ok(call())
    }
    /// Begins drain; Busy retains ownership until every instance and call ends.
    /// Failed tidy is not retried or treated as a completed runtime shutdown.
    pub fn close(&mut self) -> Result<(), Error> {
        self.core.thread()?;
        let mut l = take(&self.core.life)?;
        if l.phase == Phase::Closed {
            return Err(Error::Closed);
        }
        if l.phase == Phase::Failed {
            return Err(Error::Unavailable);
        }
        l.phase = Phase::Closing;
        if l.instances != 0 || !l.modules.is_empty() {
            return Err(Error::Busy);
        }
        let mut slot = take(&PROCESS)?;
        if slot.owner != Some(self.core.id) {
            return Err(Error::Closed);
        }
        // SAFETY: only our owned runtime, no native call/instance remains live.
        let rc = unsafe { (self.core.ops.tidy)() };
        let active = unsafe { (self.core.ops.initialized)() };
        if rc != 0 || active != 0 {
            l.phase = Phase::Failed;
            return Err(Error::Provider(format!(
                "libcob tidy failed rc={rc}, initialized={active}; managed scope quarantined"
            )));
        }
        l.phase = Phase::Closed;
        slot.owner = None;
        Ok(())
    }
}
impl Drop for Runtime {
    fn drop(&mut self) {
        if let Ok(mut l) = self.core.life.lock()
            && l.phase == Phase::Ready
        {
            l.phase = Phase::Closing;
        }
    }
}
pub(super) fn module_name(name: &str) -> Result<(), Error> {
    if name.is_empty()
        || name.len() > 40
        || !name.as_bytes()[0].is_ascii_uppercase()
        || !name
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
    {
        Err(Error::Invalid(
            "Explicit uppercase native COBOL module symbol required",
        ))
    } else {
        Ok(())
    }
}
