//! Authenticated admission and executor ownership for the durable scheduler.
mod calendar;
mod cursors;
pub(super) mod definitions;
mod legacy;
mod log;
pub(crate) use log::committed::inspect as inspect_committed_batch_log;
pub(crate) use log::committed::inspect_complete as inspect_complete_batch_log;
mod lifecycle_diagnostic;
pub(super) mod objects;
mod output;
mod pools;
mod registry;
mod resources;
mod series;
mod service_activity;
#[cfg(test)]
pub(super) mod sql_dispatch_probe;
use super::{
    KernelGuard, PROTOCOL_VERSION, PeerCredentials, Request, Response, ResultTable, Session,
    compile, execute_request,
};
use crate::scheduler::{
    JobContext, JobQueue, JobResult, JobState, ProcessIdentity, Scheduler, Subsystem,
};
use std::os::unix::{fs::MetadataExt, process::ExitStatusExt};
use std::{
    collections::BTreeMap,
    fs, io,
    path::Path,
    process::ExitStatus,
    sync::{
        Arc, Mutex, RwLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread::JoinHandle,
};

fn invalid(message: impl ToString) -> io::Error {
    io::Error::other(message.to_string())
}
fn command_parameters(command: &str) -> &'static [&'static str] {
    match command {
        "WRKPOOL" => pools::PARAMETERS,
        "L400DSPCUR" => &["CURSOR"],
        "L400CTLCUR" => &["CURSOR", "ACTION", "REVIEW", "CONFIRM"],
        "L400DSPSER" => &["SERIES"],
        "L400CTLSER" => &["SERIES", "ACTION", "REVIEW", "CONFIRM"],
        "L400CHGBUD" => &[
            "SCOPE",
            "OBJ",
            "OBJID",
            "ASMB",
            "CONFIRM",
            "UID",
            "MAXACTIVE",
        ],
        "L400DSPBUD" => &["SCOPE", "OBJ", "OBJID", "UID"],
        "L400DSPLEG" => &["JOB"],
        "L400RCVLEG" => &["JOB", "LIBID", "REVIEW", "CONFIRM"],
        "L400WRKSBS" | "WRKSBS" => &[],
        "L400DSPSBS" | "DSPSBS" => &["SBS", "OBJID"],
        "SBMJOB" => &[
            "CMD", "JOB", "JOBQ", "JOBPTY", "JOBD", "RTGDTA", "AT", "TIMEZONE", "FOLD", "MISSED",
            "GRACE", "REPEAT", "COUNT", "WINDOW",
        ],
        "WRKJOBQ" => &["JOBQ"],
        "HLDJOBQ" | "RLSJOBQ" => &["JOBQ", "OBJID"],
        "CHGJOBQ" => &["JOBQ", "MAXACT", "OBJID"],
        "STRSBS" | "ENDSBS" => &["SBS"],
        "CHGSBSD" => &["SBS", "MAXACT"],
        "WRKACTJOB" => &["SBS", "USER", "JOB", "SEQ", "OBJID", "TYPE"],
        "WRKJOB" => &["JOB", "TYPE", "SESSION"],
        "WRKUSRJOB" => &["USER"],
        "ENDJOB" => &["JOB", "OPTION"],
        "CHGJOB" => &["JOB", "JOBPTY"],
        "RCVJOB" => &["JOB", "CONFIRM"],
        "DSPJOBLOG" => &["JOB", "FROM", "MAXENT", "TYPE", "SESSION"],
        _ => &["JOB"],
    }
}

fn locked<T>(mutex: &Mutex<T>) -> io::Result<std::sync::MutexGuard<'_, T>> {
    mutex
        .lock()
        .map_err(|_| invalid("Batch owner lock poisoned"))
}

pub(super) struct Control {
    pub(super) state: Mutex<Processes>,
    store: Arc<Mutex<Scheduler>>,
    number: u64,
    launched: AtomicBool,
    interpreter_entered: AtomicBool,
    log_failed: AtomicBool,
    cancellation: Arc<AtomicBool>,
    stop_signal: Arc<crate::cancellation::end_ack::Signal>,
    controlled_grace: Mutex<Option<crate::scheduler::ending::Grace>>,
    controlled_requested: AtomicBool,
    #[cfg(test)]
    witness: Option<Arc<crate::execution_witness::Trace>>,
}
#[derive(Default)]
pub(super) struct Processes {
    pub(super) groups: BTreeMap<u32, ProcessIdentity>,
    primary: Option<u32>,
    primary_identity: Option<ProcessIdentity>,
    outcome: Option<JobResult>,
    held: bool,
    service_activity: service_activity::Activity,
    _recognized_stop: Option<crate::cancellation::end_ack::RecognizedStop>,
    _resource_cleanup: Option<super::own_services::ResourceCleanup>,
    sql_close: Option<super::SqlCloseObservation>,
    reaped_child: Option<super::call::ReapedChild>,
    controlled_handoff: bool,
}
/// Metadata-only lease: no Control/catalog lock is retained across service work.
/// No callback, signal or scheduler settlement runs from Drop.
pub(super) struct ServiceWork {
    control: Arc<Control>,
    returned_normally: bool,
    requested_stop: Option<crate::cancellation::end_ack::RecognizedStop>,
}
pub(super) struct Delivery {
    control: Arc<Control>,
}
impl Drop for Delivery {
    fn drop(&mut self) {
        if let Ok(mut state) = self.control.state.lock()
            && state.service_activity.end_delivery().is_err()
        {
            state.service_activity.mark_uncertain();
        }
    }
}
impl ServiceWork {
    pub(super) fn begin_delivery(&self, session: &Session) -> io::Result<Delivery> {
        let mut processes = locked(&self.control.state)?;
        if self.control.cancellation.load(Ordering::Acquire) {
            return Err(invalid("Delivery cancelled"));
        }
        self.control.current_binding(session)?;
        processes.service_activity.begin_delivery()?;
        Ok(Delivery {
            control: self.control.clone(),
        })
    }
    pub(super) fn controlled_stop(&self) -> bool {
        self.requested_stop
            .as_ref()
            .is_some_and(|stop| stop.controlled())
    }
    pub(super) fn has_requested_stop(&self) -> bool {
        self.requested_stop.is_some()
    }
    pub(super) fn bind_stop(
        &self,
        session: &Session,
    ) -> io::Result<crate::cancellation::end_ack::RpcScope> {
        let owner = session.resource_owner().map_err(invalid)?;
        Ok(self.control.stop_signal.bind(owner))
    }
    pub(super) fn finish_requested_stop(
        &mut self,
        exit: crate::cancellation::end_ack::EngineExit,
    ) -> io::Result<()> {
        self.requested_stop = Some(
            self.control
                .stop_signal
                .accept(exit)
                .ok_or_else(|| invalid("Owned stop acknowledgement changed"))?,
        );
        Ok(())
    }
    /// Local handler and whole frame write returned normally. This is not a
    /// claim that the peer consumed the frame or acknowledged application work.
    pub(super) fn finish_local(&mut self) {
        self.returned_normally = true;
    }
}
impl Drop for ServiceWork {
    fn drop(&mut self) {
        let unwinding = std::thread::panicking();
        if unwinding {
            // RpcScope may already have restored an outer TLS binding. Poison
            // this exact Control directly, never a guessed/current invocation.
            self.control.stop_signal.invalidate();
        }
        let balanced = self
            .control
            .state
            .lock()
            .map(|mut state| {
                let balanced = state.service_activity.leave().is_ok();
                #[cfg(test)]
                if balanced {
                    crate::execution_witness::current(
                        crate::execution_witness::Kind::RpcReleased,
                        u64::from(state.service_activity.remaining()),
                    );
                }
                let recognized = if !unwinding && let Some(stop) = self.requested_stop.take() {
                    if state.service_activity.mark_requested_stop().is_ok() {
                        state._recognized_stop = Some(stop);
                        true
                    } else {
                        false
                    }
                } else {
                    false
                };
                if unwinding || (!self.returned_normally && !recognized) {
                    #[cfg(test)]
                    crate::execution_witness::current(
                        crate::execution_witness::Kind::RpcUncertain,
                        0,
                    );
                    state.service_activity.mark_uncertain();
                }
                balanced && self.returned_normally && !unwinding
            })
            .unwrap_or(false);
        if !balanced {
            self.control.cancellation.store(true, Ordering::Release);
        }
    }
}
impl Control {
    #[cfg(test)]
    fn witness(&self, kind: crate::execution_witness::Kind, detail: u64) {
        if let Some(trace) = &self.witness {
            trace.record(self.number, kind, detail);
        }
    }
    pub(super) fn new(store: Arc<Mutex<Scheduler>>, number: u64) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(Processes::default()),
            store,
            number,
            launched: AtomicBool::new(false),
            interpreter_entered: AtomicBool::new(false),
            log_failed: AtomicBool::new(false),
            cancellation: Arc::new(AtomicBool::new(false)),
            stop_signal: crate::cancellation::end_ack::Signal::new(),
            controlled_grace: Mutex::new(None),
            controlled_requested: AtomicBool::new(false),
            #[cfg(test)]
            witness: None,
        })
    }
    /// Actual closed-interpreter entry, not a Child/exit/SQL/cleanup receipt.
    pub(super) fn entered_interpreter(&self) {
        self.interpreter_entered.store(true, Ordering::Release);
    }
    /// Only the actual registered native worker's authenticated Session may
    /// borrow service execution. Controlled ending retains its existing bounded
    /// signal/cleanup behavior; immediate ending cannot admit another RPC.
    pub(super) fn enter_service_work(
        self: &Arc<Self>,
        session: &Session,
    ) -> io::Result<ServiceWork> {
        let mut processes = locked(&self.state)?;
        if self.cancellation.load(Ordering::Acquire) || processes.groups.is_empty() {
            return Err(invalid(
                "Native service owner cancelled or no longer registered",
            ));
        }
        let store = locked(&self.store)?;
        let snapshot = store.snapshot()?;
        let job = snapshot
            .jobs
            .get(&self.number)
            .ok_or_else(|| invalid("Native service job missing"))?;
        let binding = store
            .session_binding(self.number)?
            .ok_or_else(|| invalid("Native service session is not durably bound"))?;
        if !matches!(
            job.state,
            JobState::Running | JobState::RunningHeld | JobState::Ending
        ) || binding.session.as_str() != session.job_id
            || binding.context.uid != session.peer.uid
            || binding.context.profile != session.context.identity.profile
        {
            return Err(invalid("Native service owner/session changed"));
        }
        let held = processes.held;
        processes.service_activity.enter(held)?;
        #[cfg(test)]
        crate::execution_witness::current(
            crate::execution_witness::Kind::RpcEntered,
            u64::from(processes.service_activity.remaining()),
        );
        Ok(ServiceWork {
            control: self.clone(),
            returned_normally: false,
            requested_stop: None,
        })
    }
    pub(super) fn begin_controlled_cleanup(
        &self,
        delay: crate::scheduler::ending::Delay,
    ) -> io::Result<()> {
        let processes = locked(&self.state)?;
        processes.service_activity.require_no_delivery()?;
        if processes.held
            || processes.groups.is_empty()
            || self.cancellation.load(Ordering::Acquire)
        {
            return Err(invalid(
                "New controlled request requires a live non-held owned worker",
            ));
        }
        for process in processes.groups.values() {
            if !process.is_current()? {
                return Err(invalid("Controlled worker identity changed"));
            }
        }
        let mut store = locked(&self.store)?;
        let binding = store
            .session_binding(self.number)?
            .ok_or_else(|| invalid("Worker binding absent"))?
            .clone();
        if binding.context != store.snapshot()?.jobs[&self.number].context {
            return Err(invalid(
                "Actual controlled worker/Session association differs",
            ));
        }
        let mut grace_slot = locked(&self.controlled_grace)?;
        // All locks are held. Give this controller a turn only during bounded
        // in-memory preparation and admission, never over file I/O. Failure
        // releases the turn without publishing a request or preservation.
        let turn = self.stop_signal.preparing_controlled()?;
        let prepared = store.prepare_controlled_end(self.number, &binding.session, delay)?;
        // The actual engine must be between its validation/effect leases. Busy
        // admission rejects before intent/preservation/cancellation. Once reserved,
        // a checkpoint waits only under the original finite deadlines, never under
        // a Control/catalog lock and never by pausing the passive witness.
        let admission = self
            .stop_signal
            .try_admit_controlled(prepared.deadline(), &self.controlled_requested)?;
        drop(turn);
        // All fallible latch locks are acquired before committing the intent.
        // Admission already armed metadata-only Drop protection atomically with
        // publishing-phase visibility, including DELAY0 and uncertain writes.
        let grace = match store.commit_controlled_end(prepared) {
            Ok(grace) => grace,
            Err(error) => {
                // Persistence may be uncertain: stop further work without fabricating
                // a matching durable acknowledgement or automatically repeating it.
                self.cancellation.store(true, Ordering::Release);
                return Err(error);
            }
        };
        *grace_slot = Some(grace);
        self.stop_signal
            .issue_after_durable_intent(crate::cancellation::end_ack::Mode::Controlled);
        #[cfg(test)]
        self.witness(crate::execution_witness::Kind::EndIntentControlled, 0);
        self.cancellation.store(true, Ordering::Release);
        admission.published();
        #[cfg(test)]
        self.witness(crate::execution_witness::Kind::CancelFlagSet, 0);
        Ok(())
    }
    pub(super) fn preserve_session_on_drop(&self) -> bool {
        self.controlled_requested.load(Ordering::Acquire)
    }
    pub(super) fn begin_controlled_wait(&self) -> io::Result<()> {
        let mut processes = locked(&self.state)?;
        if !processes
            ._recognized_stop
            .as_ref()
            .is_some_and(|stop| self.stop_signal.recognizes_controlled(stop))
            || !processes.service_activity.quiescent_for_cleanup()
            || processes.controlled_handoff
        {
            return Err(invalid("Controlled handoff absent, failed or repeated"));
        }
        processes.controlled_handoff = true;
        Ok(())
    }
    pub(super) fn controlled_wait(&self) -> io::Result<bool> {
        let processes = locked(&self.state)?;
        if !processes
            ._recognized_stop
            .as_ref()
            .is_some_and(|stop| self.stop_signal.recognizes_controlled(stop))
            || !processes.service_activity.quiescent_for_cleanup()
        {
            return Err(invalid(
                "Controlled wait lacks an actual engine stop acknowledgement",
            ));
        }
        Ok(locked(&self.controlled_grace)?
            .as_ref()
            .is_some_and(|grace| {
                grace.decision() == crate::scheduler::ending::Deadline::CleanupOpportunity
            }))
    }
    pub(super) fn require_cleanup_opportunity(&self) -> io::Result<()> {
        if crate::cancellation::ambient_requested() {
            return Err(invalid(
                "Outer cancellation/deadline prevents controlled cleanup",
            ));
        }
        locked(&self.controlled_grace)?
            .as_ref()
            .ok_or_else(|| invalid("Original controlled cleanup grace absent"))?
            .require_cleanup_opportunity()
    }
    pub(super) fn has_controlled_ending(&self) -> io::Result<bool> {
        Ok(locked(&self.store)?
            .snapshot()?
            .endings
            .contains_key(&self.number))
    }
    pub(super) fn abandon_controlled_ending(&self) -> io::Result<()> {
        let mut store = locked(&self.store)?;
        if store.snapshot()?.jobs[&self.number].state == JobState::Ending {
            store.interrupt(self.number)?;
        }
        Ok(())
    }
    pub(super) fn cleanup_after_return(
        &self,
        session: &mut Session,
        resources: &mut super::own_services::Job,
        catalog: &RwLock<()>,
    ) -> io::Result<()> {
        // Freeze before persistence, callbacks or any possible unwind.
        session.end_cleanup_claimed = true;
        self.require_cleanup_opportunity()?;
        if let Some(messages) = &session.messages
            && messages.has_session_writers(&session.job_id)?
        {
            return Err(invalid(
                "Writer work remains; controlled Resource cleanup is not admitted or joined",
            ));
        }
        let binding = locked(&self.store)?
            .session_binding(self.number)?
            .ok_or_else(|| invalid("Ending Session binding absent"))?
            .clone();
        if binding.session.as_str() != session.job_id {
            return Err(invalid("Ending Session differs"));
        }
        let expected_primary = locked(&self.store)?.snapshot()?.jobs[&self.number]
            .process
            .clone();
        {
            let processes = locked(&self.state)?;
            if processes.primary_identity.as_ref() != expected_primary.as_ref()
                || expected_primary.is_none()
                || !processes.controlled_handoff
                || !processes
                    ._recognized_stop
                    .as_ref()
                    .is_some_and(|stop| self.stop_signal.recognizes_controlled(stop))
                || !processes.service_activity.quiescent_for_cleanup()
                || !processes.groups.is_empty()
                || !matches!(processes.outcome, Some(JobResult::Exit(_)))
            {
                return Err(invalid(
                    "Actual typed controlled stop, released loan and natural owned-child exit required",
                ));
            }
        }
        locked(&self.store)?.record_end_progress(
            self.number,
            &binding.session,
            crate::scheduler::ending::Stage::EngineStopped,
        )?;
        self.require_cleanup_opportunity()?;
        let claim = locked(&self.store)?.claim_end_cleanup(self.number, &binding.session)?;
        let closed = session.close_resources_for_requested_end(resources, &claim)?;
        self.require_cleanup_opportunity()?;
        locked(&self.store)?.record_end_progress(
            self.number,
            &binding.session,
            crate::scheduler::ending::Stage::ResourcesClosed,
        )?;
        // permit_session_cleanup independently checks actual ownership/reap too.
        self.require_cleanup_opportunity()?;
        locked(&self.store)?.record_end_progress(
            self.number,
            &binding.session,
            crate::scheduler::ending::Stage::ChildReaped,
        )?;
        let _retained_session = session.retain_requested_no_sql(closed, &claim, catalog)?;
        self.require_cleanup_opportunity()?;
        locked(&self.store)?.record_end_progress(
            self.number,
            &binding.session,
            crate::scheduler::ending::Stage::SessionRetained,
        )?;
        Ok(())
    }
    pub(super) fn permit_resource_cleanup(
        &self,
        session: &Session,
        claim: &crate::scheduler::ending::Claim,
    ) -> io::Result<()> {
        self.require_cleanup_opportunity()?;
        let processes = locked(&self.state)?;
        let store = locked(&self.store)?;
        let record = store
            .snapshot()?
            .endings
            .get(&self.number)
            .ok_or_else(|| invalid("Durable cleanup intent absent"))?;
        if claim.number() != self.number
            || claim.session().as_str() != session.job_id
            || record.session() != claim.session()
            || record.stage() != crate::scheduler::ending::Stage::CleanupClaimed
            || processes.primary != Some(claim.process().pid)
            || processes.primary_identity.as_ref() != Some(claim.process())
            || store.snapshot()?.jobs[&self.number].process.as_ref() != Some(claim.process())
            || !processes
                ._recognized_stop
                .as_ref()
                .is_some_and(|stop| self.stop_signal.recognizes_controlled(stop))
            || !processes.service_activity.quiescent_for_cleanup()
            || !self.cancellation.load(Ordering::Acquire)
        {
            return Err(invalid(
                "Actual owned engine stop and persisted one-shot claim required",
            ));
        }
        Ok(())
    }
    pub(super) fn permit_session_cleanup(
        &self,
        session: &Session,
        claim: &crate::scheduler::ending::Claim,
    ) -> io::Result<()> {
        self.require_cleanup_opportunity()?;
        let processes = locked(&self.state)?;
        if claim.number() != self.number
            || claim.session().as_str() != session.job_id
            || processes.primary != Some(claim.process().pid)
            || processes.primary_identity.as_ref() != Some(claim.process())
            || !processes.groups.is_empty()
            || processes.outcome.is_none()
            || !processes
                ._recognized_stop
                .as_ref()
                .is_some_and(|stop| self.stop_signal.recognizes_controlled(stop))
            || !processes.service_activity.quiescent_for_cleanup()
            || !self.cancellation.load(Ordering::Acquire)
        {
            return Err(invalid(
                "Actual owned stop, loan release and child reap required before Session cleanup",
            ));
        }
        // A reaped leader alone is insufficient: an extant process group may
        // still hold Session files. Signal zero only probes; failure/EPERM and
        // PID/group reuse are uncertainty, never grounds for deletion/adoption.
        let pid = i32::try_from(claim.process().pid)
            .map_err(|_| invalid("Invalid owned group identity"))?;
        if unsafe { libc::kill(-pid, 0) } == 0
            || io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH)
        {
            return Err(invalid(
                "Owned process group still exists or cannot be observed; Session preserved",
            ));
        }
        let store = locked(&self.store)?;
        let job = &store.snapshot()?.jobs[&self.number];
        let record = store
            .snapshot()?
            .endings
            .get(&self.number)
            .ok_or_else(|| invalid("Durable ending intent absent"))?;
        if job.state != JobState::Ending
            || job.process.as_ref() != Some(claim.process())
            || record.session() != claim.session()
            || record.stage() != crate::scheduler::ending::Stage::ChildReaped
            || !record.cleanup_claimed()
        {
            return Err(invalid(
                "Durable cleanup stage or exact process/session changed",
            ));
        }
        Ok(())
    }
    pub(super) fn note_sql_close(
        &self,
        session: &Session,
        observation: super::SqlCloseObservation,
    ) {
        let matches_binding = {
            let Ok(store) = self.store.lock() else {
                return;
            };
            let Ok(Some(binding)) = store.session_binding(self.number) else {
                return;
            };
            binding.session.as_str() == session.job_id
                && binding.context.uid == session.peer.uid
                && binding.context.profile == session.context.identity.profile
        };
        if matches_binding
            && let Ok(mut state) = self.state.lock()
            && state.sql_close.is_none()
        {
            state.sql_close = Some(observation);
        }
    }
    pub(super) fn note_resource_cleanup(&self, report: super::own_services::ResourceCleanup) {
        if let Ok(mut state) = self.state.lock() {
            state._resource_cleanup = Some(report);
        }
    }
    pub(super) fn current_binding(
        &self,
        session: &Session,
    ) -> io::Result<crate::scheduler::SessionBinding> {
        let store = locked(&self.store)?;
        let job = &store.snapshot()?.jobs[&self.number];
        let binding = store
            .session_binding(self.number)?
            .ok_or_else(|| invalid("Worker session is not durably bound"))?;
        if binding.session.as_str() != session.job_id
            || binding.context.uid != session.peer.uid
            || binding.context.profile != session.context.identity.profile
            || !matches!(job.state, JobState::Running | JobState::RunningHeld)
        {
            return Err(invalid("Worker wait association changed"));
        }
        Ok(binding.clone())
    }
    pub(super) fn spawned(&self, pid: u32) -> io::Result<()> {
        self.launched.store(true, Ordering::Release);
        let identity = ProcessIdentity::read(pid)?;
        let mut processes = locked(&self.state)?;
        if locked(&self.store)?.snapshot()?.jobs[&self.number].state == JobState::Ending {
            return Err(invalid("Batch is ending"));
        }
        if processes.primary.is_none() {
            locked(&self.store)?.mark_started(self.number, identity.clone())?;
            processes.primary = Some(pid);
            processes.primary_identity = Some(identity.clone());
        }
        processes.groups.insert(pid, identity);
        if processes.held {
            signal(pid, libc::SIGSTOP)?;
        }
        Ok(())
    }
    pub(super) fn exited(
        processes: &mut Processes,
        pid: u32,
        status: ExitStatus,
        reaped: Option<super::call::ReapedChild>,
    ) {
        let exited_identity = processes.groups.remove(&pid);
        if processes.primary == Some(pid)
            && exited_identity.is_some()
            && exited_identity.as_ref() == processes.primary_identity.as_ref()
        {
            processes.reaped_child = reaped;
            processes.outcome = Some(match status.code() {
                Some(code) => JobResult::Exit(code),
                None => JobResult::Signal(status.signal().unwrap_or(libc::SIGKILL)),
            });
        }
    }
    fn set_hold(&self, held: bool) -> io::Result<()> {
        let mut processes = locked(&self.state)?;
        if held {
            // Reject before any signal or durable Held acknowledgement. A
            // stopped child does not stop its in-flight RPC on this service.
            let readiness = processes.service_activity.require_idle_for_hold();
            #[cfg(test)]
            if readiness.is_err() {
                self.witness(
                    crate::execution_witness::Kind::HoldRejected,
                    u64::from(processes.service_activity.remaining()),
                );
            }
            readiness?;
        }
        if processes.groups.is_empty() {
            return Err(invalid("Worker is completing; refresh job"));
        }
        if !matches!(
            locked(&self.store)?.snapshot()?.jobs[&self.number].state,
            JobState::Running | JobState::RunningHeld
        ) {
            return Err(invalid("Job is not running"));
        }
        for identity in processes.groups.values() {
            if !identity.is_current()? {
                return Err(invalid("Worker identity changed"));
            }
        }
        let previous = processes.held;
        let change = (|| -> io::Result<()> {
            for identity in processes.groups.values() {
                signal(
                    identity.pid,
                    if held { libc::SIGSTOP } else { libc::SIGCONT },
                )?;
            }
            if held {
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(1);
                loop {
                    let stopped = processes.groups.keys().all(|pid| {
                        fs::read_to_string(format!("/proc/{pid}/status")).is_ok_and(|text| {
                            text.lines().any(|line| {
                                line.starts_with("State:")
                                    && (line.contains("T (") || line.contains("t ("))
                            })
                        })
                    });
                    if stopped {
                        break;
                    }
                    if std::time::Instant::now() >= deadline {
                        return Err(invalid("Process suspension was not acknowledged"));
                    }
                    std::thread::sleep(std::time::Duration::from_millis(2));
                }
            }
            locked(&self.store)?.acknowledge_hold(self.number, held)?;
            #[cfg(test)]
            self.witness(
                if held {
                    crate::execution_witness::Kind::ProcessHeldAcknowledged
                } else {
                    crate::execution_witness::Kind::ProcessReleaseAcknowledged
                },
                0,
            );
            Ok(())
        })();
        if let Err(error) = change {
            // Child owners cannot reap while this lock is held. Restore the prior
            // process state; if that is uncertain, block dispatch for reconciliation.
            let restored = processes
                .groups
                .keys()
                .map(|pid| {
                    signal(
                        *pid,
                        if previous {
                            libc::SIGSTOP
                        } else {
                            libc::SIGCONT
                        },
                    )
                    .is_ok()
                })
                .fold(true, |restored, current| restored & current);
            if !restored {
                locked(&self.store)?.interrupt(self.number)?;
            }
            return Err(error);
        }
        processes.held = held;
        Ok(())
    }
    fn end(&self, immediate: bool) -> io::Result<()> {
        let mut processes = locked(&self.state)?;
        if processes.groups.is_empty() {
            return Err(invalid("Worker is completing; refresh job"));
        }
        for identity in processes.groups.values() {
            if !identity.is_current()? {
                return Err(invalid("Worker identity changed"));
            }
        }
        // Persist intent first. A failed signal leaves ENDING, never a false Ended.
        {
            let mut store = locked(&self.store)?;
            if store.snapshot()?.endings.contains_key(&self.number) {
                // Explicit immediate escalation cannot certify a controlled end.
                if !immediate {
                    return Err(invalid("Controlled request already exists"));
                }
                store.interrupt(self.number)?;
            } else {
                store.mark_ending(self.number)?;
            }
        }
        self.stop_signal.issue_after_durable_intent(if immediate {
            crate::cancellation::end_ack::Mode::Immediate
        } else {
            crate::cancellation::end_ack::Mode::Controlled
        });
        #[cfg(test)]
        self.witness(
            if immediate {
                crate::execution_witness::Kind::EndIntentImmediate
            } else {
                crate::execution_witness::Kind::EndIntentControlled
            },
            0,
        );
        // Immediate intent is durable before cancelling nested runtime/SQL.
        // Controlled termination retains its existing bounded signal behavior.
        if immediate {
            self.cancellation.store(true, Ordering::Release);
            #[cfg(test)]
            self.witness(crate::execution_witness::Kind::CancelFlagSet, 0);
        }
        for identity in processes.groups.values() {
            signal(identity.pid, libc::SIGCONT)?;
            signal(
                identity.pid,
                if immediate {
                    libc::SIGKILL
                } else {
                    libc::SIGTERM
                },
            )?;
        }
        processes.held = false;
        Ok(())
    }
}
fn signal(pid: u32, signal: i32) -> io::Result<()> {
    if pid == 0 || pid > i32::MAX as u32 {
        return Err(invalid("Invalid worker process group"));
    }
    // Caller holds Control.state. The owning Child cannot reap/release this PID
    // until that lock is released, preventing PID/group reuse during control.
    if unsafe { libc::kill(-(pid as i32), signal) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub(super) fn verify_binding(
    session: &Session,
    binding: &crate::scheduler::QueueBinding,
) -> io::Result<()> {
    if crate::identity::account_identity(session.peer.uid, session.peer.gid)?
        != session.context.identity
    {
        return Err(invalid("Batch catalog peer identity changed"));
    }
    for (name, kind, id) in [
        (&binding.queue, "*JOBQ", &binding.queue_id),
        (&binding.subsystem, "*SBSD", &binding.subsystem_id),
    ] {
        Manager::authority(session, name, kind, crate::auth::L400Authority::Use)?;
        if catalog_identity(&session.context.root, name, kind)? != *id {
            return Err(invalid(
                "Batch catalog identity changed; no replacement adoption",
            ));
        }
    }
    Ok(())
}
fn catalog_identity(root: &Path, name: &str, kind: &str) -> io::Result<String> {
    let qualified = crate::scheduler::registry::canonical_name(name)?;
    let (library, object) = qualified.as_str().split_once('/').unwrap();
    if !fs::symlink_metadata(root.join(library))?.is_dir() {
        return Err(invalid("Batch catalog library cannot be an alias"));
    }
    let path = root.join(library).join(object);
    let metadata = fs::symlink_metadata(&path)?;
    if !metadata.is_file()
        || metadata.nlink() != 1
        || crate::object::describe_object(&path)
            .map_err(invalid)?
            .objtype
            != kind
    {
        return Err(invalid("Invalid batch catalog object type/alias"));
    }
    // Require the persistent catalog xattr, never adopt an inode-only fallback.
    let id = xattr::get(&path, crate::object::L400_ID_ATTR)?
        .ok_or_else(|| invalid("Persistent batch catalog ID required"))?;
    let id = String::from_utf8(id).map_err(invalid)?;
    crate::scheduler::registry::Reference::new(qualified.as_str(), &id)?;
    Ok(id)
}

pub(super) type WorkerServices = (
    Option<Arc<dyn crate::data::Engine>>,
    Option<Arc<compile::Toolchain>>,
    Option<Arc<super::messages::Manager>>,
    super::lifetime::Lease,
);

pub(super) struct Manager {
    #[cfg(test)]
    pub(super) execution_witness: Option<Arc<crate::execution_witness::Trace>>,
    pub(super) own_embedding: Option<Arc<super::own_services::ReviewedEmbedding>>,
    pub(super) own_services:
        Option<Arc<super::activation::binder::imports::resources::host::admission::Provisioner>>,
    #[cfg(test)]
    sql_dispatch_probe: Mutex<Option<Arc<sql_dispatch_probe::Probe>>>,
    store: Arc<Mutex<Scheduler>>,
    pools: Mutex<Option<crate::scheduler::pools::FileBackend>>,
    controls: Mutex<BTreeMap<u64, Arc<Control>>>,
    workers: Mutex<Vec<JoinHandle<()>>>,
    worker_failed: AtomicBool,
    cursor_turn: AtomicU64,
    pub(super) host_execution_seconds: u64,
    pub(super) controlled_cleanup_candidate: Option<crate::scheduler::ending::Delay>,
    logs: Mutex<()>,
    root: std::path::PathBuf,
}
impl Manager {
    pub(super) fn uses_library(&self, library: &str) -> io::Result<bool> {
        let store = self
            .store
            .try_lock()
            .map_err(|_| invalid("Scheduler busy. Retry DLTLIB."))?;
        let state = store.snapshot()?;
        let selected = |context: &crate::scheduler::JobContext| {
            context.current_library.eq_ignore_ascii_case(library)
                || context
                    .library_list
                    .iter()
                    .any(|name| name.eq_ignore_ascii_case(library))
        };
        Ok(state.jobs.values().any(|job| {
            matches!(
                job.state,
                JobState::Queued
                    | JobState::Held
                    | JobState::Starting
                    | JobState::Running
                    | JobState::RunningHeld
                    | JobState::Ending
            ) && selected(&job.context)
        }) || state.cursors.values().any(|cursor| {
            cursor.status != crate::scheduler::cursors::Status::Cancelled
                && selected(&cursor.template.admission.context)
        }))
    }

    /// Read-only actual scheduler record for an explicitly configured fixture.
    #[cfg(test)]
    pub(super) fn witness_ending(
        &self,
        number: u64,
    ) -> io::Result<crate::scheduler::ending::Record> {
        locked(&self.store)?
            .snapshot()?
            .endings
            .get(&number)
            .cloned()
            .ok_or_else(|| invalid("Ending witness absent"))
    }
    #[cfg(test)]
    pub(super) fn witness_job(&self, number: u64) -> io::Result<crate::scheduler::ScheduledJob> {
        locked(&self.store)?
            .snapshot()?
            .jobs
            .get(&number)
            .cloned()
            .ok_or_else(|| invalid("Witness job missing"))
    }
    #[cfg(test)]
    pub(super) fn witness_control_boundary(&self, number: u64) -> io::Result<(bool, bool, bool)> {
        let control = locked(&self.controls)?
            .get(&number)
            .cloned()
            .ok_or_else(|| invalid("Witness control absent"))?;
        Ok((
            control.controlled_requested.load(Ordering::Acquire),
            control.cancellation.load(Ordering::Acquire),
            locked(&self.store)?
                .snapshot()?
                .endings
                .contains_key(&number),
        ))
    }
    pub(super) fn open(root: &Path) -> io::Result<Arc<Self>> {
        let mut store = Scheduler::open(&root.join(".scheduler"))?;
        let bootstrap_subsystem =
            crate::scheduler::registry::exact_key(store.snapshot()?, "QSYS/QBATCHSBS")?;
        let bootstrap_queue =
            crate::scheduler::registry::exact_key(store.snapshot()?, "QSYS/QBATCH")?;
        if !store
            .snapshot()?
            .subsystems
            .contains_key(&bootstrap_subsystem)
        {
            store.configure_subsystem(
                &bootstrap_subsystem,
                Subsystem {
                    active: true,
                    max_active: 1,
                },
            )?;
        }
        if !store.snapshot()?.queues.contains_key(&bootstrap_queue) {
            let queue_path = root.join("QSYS/QBATCH");
            let held = if queue_path.exists() {
                crate::read_string_attr(&queue_path, crate::storage::L400_JOBQ_STATUS_ATTR)
                    .map_err(invalid)?
                    .as_deref()
                    == Some("*HLD")
            } else {
                false
            };
            let max_active = if queue_path.exists() {
                crate::read_string_attr(&queue_path, crate::storage::L400_JOBQ_MAX_ACTIVE_ATTR)
                    .map_err(invalid)?
                    .map(|text| text.parse::<u32>().map_err(invalid))
                    .transpose()?
                    .unwrap_or(1)
            } else {
                1
            };
            store.configure_queue(
                &bootstrap_queue,
                JobQueue {
                    subsystem: bootstrap_subsystem.clone(),
                    held,
                    max_active,
                },
            )?;
        }
        // Register bootstrap objects only once. Old jobs retain absent bindings;
        // re-opening never refreshes a recorded ID from the current namespace.
        if root.join("QSYS").try_exists()? {
            if !store
                .snapshot()?
                .catalog_subsystems
                .contains_key(&bootstrap_subsystem)
                && root.join("QSYS/QBATCHSBS").try_exists()?
            {
                store.bind_catalog_subsystem(
                    &bootstrap_subsystem,
                    &catalog_identity(root, &bootstrap_subsystem, "*SBSD")?,
                )?;
            }
            if !store
                .snapshot()?
                .catalog_queues
                .contains_key(&bootstrap_queue)
                && store
                    .snapshot()?
                    .catalog_subsystems
                    .contains_key(&bootstrap_subsystem)
                && root.join("QSYS/QBATCH").try_exists()?
            {
                store.bind_catalog_queue(
                    &bootstrap_queue,
                    crate::scheduler::QueueBinding {
                        queue: bootstrap_queue.clone(),
                        queue_id: catalog_identity(root, &bootstrap_queue, "*JOBQ")?,
                        subsystem: bootstrap_subsystem.clone(),
                        subsystem_id: store.snapshot()?.catalog_subsystems[&bootstrap_subsystem]
                            .clone(),
                    },
                )?;
            }
        }
        super::private_directory(&root.join(".scheduler/logs"))?;
        Ok(Arc::new(Self {
            #[cfg(test)]
            sql_dispatch_probe: Mutex::new(None),
            store: Arc::new(Mutex::new(store)),
            pools: Mutex::new(pools::open(root)?),
            controls: Mutex::new(BTreeMap::new()),
            workers: Mutex::new(Vec::new()),
            worker_failed: AtomicBool::new(false),
            controlled_cleanup_candidate: None,
            #[cfg(test)]
            execution_witness: None,
            own_services: None,
            own_embedding: None,
            cursor_turn: AtomicU64::new(0),
            host_execution_seconds: crate::scheduler::execution::DEFAULT_SECONDS,
            logs: Mutex::new(()),
            root: root.into(),
        }))
    }
    fn authority(
        session: &Session,
        name: &str,
        kind: &str,
        authority: crate::auth::L400Authority,
    ) -> io::Result<()> {
        let qualified = crate::scheduler::registry::canonical_name(name)?;
        let (library, object) = qualified.as_str().split_once('/').unwrap();
        // Validate persistent identity/type/aliases before consulting authority.
        catalog_identity(&session.context.root, name, kind)?;
        crate::context::with_context(&session.context, || {
            super::catalog::library_authority(library, crate::auth::L400Authority::Use)
        })
        .map_err(invalid)?;
        let path = session.context.root.join(library).join(object);
        if crate::object::describe_object(&path)
            .map_err(invalid)?
            .objtype
            != kind
            || !crate::auth::check_authority_for_identity(
                &path,
                &session.context.identity,
                authority,
            )
            .map_err(invalid)?
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Batch authority insufficient",
            ));
        }
        Ok(())
    }
    fn queue_binding<'a>(
        snapshot: &'a crate::scheduler::Snapshot,
        queue: &str,
    ) -> io::Result<&'a crate::scheduler::QueueBinding> {
        snapshot
            .catalog_queues
            .get(queue)
            .ok_or_else(|| invalid("Queue catalog association not pinned"))
    }
    fn job_binding(
        job: &crate::scheduler::ScheduledJob,
    ) -> io::Result<&crate::scheduler::QueueBinding> {
        job.binding.as_ref().ok_or_else(|| {
            invalid("Legacy job has no admitted catalog identity; no adoption/replay")
        })
    }
    pub(super) fn handles(command: &str) -> bool {
        matches!(
            command,
            "WRKPOOL"
                | "L400DSPCUR"
                | "L400CTLCUR"
                | "L400DSPSER"
                | "L400CTLSER"
                | "L400CHGBUD"
                | "L400DSPBUD"
                | "SBMJOB"
                | "WRKACTJOB"
                | "WRKUSRJOB"
                | "WRKJOB"
                | "WRKJOBQ"
                | "WRKSBS"
                | "DSPSBS"
                | "L400WRKSBS"
                | "L400DSPSBS"
                | "L400DSPLEG"
                | "L400RCVLEG"
                | "HLDJOBQ"
                | "RLSJOBQ"
                | "CHGJOBQ"
                | "STRSBS"
                | "ENDSBS"
                | "CHGSBSD"
                | "HLDJOB"
                | "CHGJOB"
                | "RLSJOB"
                | "ENDJOB"
                | "RCVJOB"
                | "DSPJOBLOG"
        )
    }
    /// Read authorized pinned durable states only. Never sample a process,
    /// reap/join workers, claim work, repair bindings or release reservations.
    pub(super) fn stored_status(
        &self,
        session: &Session,
    ) -> io::Result<(BTreeMap<String, u64>, bool)> {
        let store = locked(&self.store)?;
        let snapshot = store.snapshot()?;
        let mut counts: BTreeMap<String, u64> = [
            JobState::Queued,
            JobState::Held,
            JobState::Starting,
            JobState::Running,
            JobState::RunningHeld,
            JobState::Ending,
            JobState::Ended,
            JobState::Completed,
            JobState::Failed,
            JobState::Cancelled,
            JobState::Interrupted,
        ]
        .into_iter()
        .map(|state| (format!("{state:?}"), 0))
        .collect();
        for job in snapshot.jobs.values() {
            if crate::cancellation::requested() {
                return Err(invalid("System status cancelled before publication"));
            }
            let Ok(binding) = Self::job_binding(job) else {
                continue;
            };
            if verify_binding(session, binding).is_err() {
                continue;
            }
            let own = job.context.uid == session.peer.uid
                && job.context.profile == session.context.identity.profile;
            if !own
                && Self::authority(
                    session,
                    &job.queue,
                    "*JOBQ",
                    crate::auth::L400Authority::All,
                )
                .is_err()
            {
                continue;
            }
            let value = counts.entry(format!("{:?}", job.state)).or_default();
            *value = value
                .checked_add(1)
                .ok_or_else(|| invalid("Stored job count overflow"))?;
        }
        Ok((counts, self.worker_failed.load(Ordering::Acquire)))
    }
    pub(super) fn command(&self, session: &Session, request: &Request) -> io::Result<Response> {
        let identity = crate::identity::account_identity(session.peer.uid, session.peer.gid)?;
        if identity.uid != session.context.identity.uid
            || identity.profile != session.context.identity.profile
            || identity.group_ids != session.context.identity.group_ids
            || identity.groups != session.context.identity.groups
        {
            return Err(invalid(
                "Authenticated batch identity changed; open a fresh session",
            ));
        }
        crate::cl::validate_arguments(&request.arguments).map_err(invalid)?;
        let command = request.command.trim().to_ascii_uppercase();
        if matches!(
            command.as_str(),
            "DSPJOBLOG"
                | "CHGJOB"
                | "WRKPOOL"
                | "WRKACTJOB"
                | "WRKUSRJOB"
                | "WRKJOB"
                | "WRKSBS"
                | "DSPSBS"
                | "L400WRKSBS"
                | "L400DSPSBS"
        ) {
            super::command_catalog::authorize_compiled(session, &command)?;
        }
        if let Some(query) = super::InteractiveQuery::parse(&command, &request.arguments)? {
            return session
                .interactive_log
                .as_ref()
                .ok_or_else(|| {
                    invalid("Interactive job observation requires a live service connection")
                })?
                .jobs(session, &query);
        }
        let fields = crate::cl::parse_fields(&request.arguments.join(" ")).map_err(invalid)?;
        if matches!(
            command.as_str(),
            "WRKSBS" | "DSPSBS" | "L400WRKSBS" | "L400DSPSBS"
        ) {
            for arg in &request.arguments {
                if crate::cl::named_argument(arg).map_err(invalid)?.is_none() {
                    return Err(invalid(
                        "Use SBS and OBJID keywords for a subsystem detail request",
                    ));
                }
            }
        }
        let allowed = command_parameters(&command);
        if fields.keys().any(|key| !allowed.contains(&key.as_str())) {
            return Err(invalid("Unsupported scheduler parameter"));
        }
        let option = fields.get("OPTION").map_or("*CNTRLD", String::as_str);
        if command == "ENDJOB" && !["*CNTRLD", "*IMMED"].contains(&option) {
            return Err(invalid("Invalid ENDJOB OPTION"));
        }
        let active = if command == "WRKACTJOB" {
            Some(super::ActiveJobQuery::parse(&fields)?)
        } else {
            None
        };
        let user_uid = if matches!(command.as_str(), "WRKUSRJOB" | "WRKACTJOB") {
            let default = if command == "WRKACTJOB" {
                "*ALL"
            } else {
                "*CURRENT"
            };
            match fields
                .get("USER")
                .map_or(default, String::as_str)
                .parse::<super::JobUserFilter>()?
            {
                super::JobUserFilter::Current => Some(session.peer.uid),
                super::JobUserFilter::All => None,
                super::JobUserFilter::Profile(profile) => Some(
                    crate::identity::named_account(&profile)?
                        .ok_or_else(|| invalid("USER account unavailable in current NSS"))?
                        .0,
                ),
            }
        } else {
            None
        };
        let mut store = locked(&self.store)?;
        if command == "WRKPOOL" {
            return pools::command(self, session, &mut store, &fields);
        }
        if matches!(command.as_str(), "L400DSPCUR" | "L400CTLCUR") {
            return cursors::command(session, &mut store, &command, &fields);
        }
        if matches!(command.as_str(), "L400DSPSER" | "L400CTLSER") {
            return series::command(session, &mut store, &command, &fields);
        }
        if matches!(command.as_str(), "L400CHGBUD" | "L400DSPBUD") {
            return resources::command(session, &mut store, &command, &fields);
        }
        if matches!(command.as_str(), "L400DSPLEG" | "L400RCVLEG") {
            return legacy::command(session, &mut store, &command, &fields);
        }
        if matches!(
            command.as_str(),
            "L400WRKSBS" | "L400DSPSBS" | "WRKSBS" | "DSPSBS"
        ) {
            return registry::command(session, store.snapshot()?, &command, &fields);
        }
        if command == "SBMJOB" {
            resources::verify_profile_pins(&self.root, store.snapshot()?)?;
            let (effective, mut definition) =
                definitions::admission(session, fields.get("JOBD").map(String::as_str))?;
            let queue_name = definitions::queue_key(
                store.snapshot()?,
                fields.get("JOBQ").map(String::as_str),
                definition.as_ref().map(|(d, _)| d),
            )?;
            let queue = queue_name.as_str();
            Self::authority(session, queue, "*JOBQ", crate::auth::L400Authority::Use)?;
            let subsystem = &store
                .snapshot()?
                .queues
                .get(queue)
                .ok_or_else(|| invalid("Queue not associated with scheduler"))?
                .subsystem;
            Self::authority(session, subsystem, "*SBSD", crate::auth::L400Authority::Use)?;
            let binding = Self::queue_binding(store.snapshot()?, queue)?;
            verify_binding(session, binding)?;
            if let Some(data) = fields.get("RTGDTA") {
                let (_, policy) = definition
                    .as_mut()
                    .ok_or_else(|| invalid("RTGDTA requires an immutable JOBD"))?;
                *policy =
                    definitions::routing::admit(session, policy, binding, data, store.snapshot()?)?;
            }
            let text = fields
                .get("CMD")
                .ok_or_else(|| invalid("CMD is required"))?;
            let tokens = crate::cl::tokenize(text).map_err(invalid)?;
            if tokens
                .first()
                .is_none_or(|word| !word.eq_ignore_ascii_case("CALL"))
            {
                return Err(invalid(
                    "This scheduler executor currently requires CMD(CALL PGM(...)); other command executors remain pending",
                ));
            }
            let (program, library, values) = super::call::parameters(&tokens[1..])?;
            let path = crate::context::with_context(&effective, || {
                crate::object::resolve_typed_object_path(
                    &self.root,
                    &program,
                    library.as_deref(),
                    "*PGM",
                )
            })
            .map_err(invalid)?;
            if path.starts_with(&session.context.qtemp) {
                return Err(invalid("Pending batch cannot reference submitting QTEMP"));
            }
            // Resolve now, and check again at dispatch. No untrusted executable path.
            let closed_cl =
                super::own_services::cl_job::admit_closed_batch_plan(session, &path, &values)?;
            if closed_cl {
                let call_fields =
                    crate::cl::parse_fields(&tokens[1..].join(" ")).map_err(invalid)?;
                if call_fields
                    .get("DSPMODE")
                    .is_some_and(|v| !v.eq_ignore_ascii_case("*NONE"))
                {
                    return Err(invalid("CLJOB1 batch has no display channel"));
                }
            } else {
                crate::context::with_context(&effective, || {
                    super::call::admit(&self.root, &program, library.as_deref())
                })?;
            }
            let plan = calendar::plan(&fields)?;
            if closed_cl && matches!(&plan, calendar::Plan::Cursor(_)) {
                return Err(invalid(
                    "CLJOB1 unbounded cursor materialization is not qualified; not admitted",
                ));
            }
            let identity = &session.context.identity;
            let context = JobContext {
                uid: identity.uid,
                gid: session.peer.gid,
                supplementary_gids: identity.group_ids.clone(),
                profile: identity.profile.clone(),
                current_library: effective.current_library.clone(),
                library_list: effective.library_list.clone(),
            };
            // Existing USE/NSS/pin checks above remain authoritative. Pool
            // route preflight precedes sequence allocation for every plan type.
            let pool_binding = binding.clone();
            pools::admission(self, &mut store, &pool_binding, &context)?;
            let binding = Self::queue_binding(store.snapshot()?, queue)?;
            let priority = fields.get("JOBPTY").map_or(
                Ok(definition.as_ref().map_or(50, |(d, _)| d.priority)),
                |text| text.parse::<u8>().map_err(invalid),
            )?;
            let admission = crate::scheduler::calendar::Admission {
                name: fields.get("JOB").map_or("QBATCH", String::as_str).into(),
                queue: queue.into(),
                command: text.into(),
                context,
                priority,
                policy: definition.map(|(_, p)| p),
                host_execution_seconds: self.host_execution_seconds,
            };
            let number = match plan {
                calendar::Plan::Cursor(c) => {
                    let template = crate::scheduler::cursors::Template {
                        admission,
                        start_local: c.start_local,
                        zone: c.zone,
                        cadence: c.cadence,
                        fold: c.fold,
                        grace: c.grace,
                        missed: c.missed,
                        window: c.window,
                    };
                    cursors::authorize(session, binding)?;
                    store.submit_cursor(template)?
                }
                calendar::Plan::Single(o) => store.submit_occurrence(admission, o)?,
                calendar::Plan::Recurring(cadence, v) => {
                    store.submit_recurring_series(admission, v, cadence)?
                }
            };
            return Ok(Response::status(
                "CPF0000",
                format!("Job {number} submitted durably"),
            ));
        }
        if matches!(
            command.as_str(),
            "WRKJOBQ" | "HLDJOBQ" | "RLSJOBQ" | "CHGJOBQ"
        ) {
            let queue_name = crate::scheduler::registry::control_key(
                store.snapshot()?,
                fields.get("JOBQ").map_or("QBATCH", String::as_str),
            )?;
            let queue = queue_name.as_str();
            let supervised = matches!(command.as_str(), "HLDJOBQ" | "RLSJOBQ")
                && super::operations::special::permits(
                    session,
                    super::operations::special::Role::JobCtl,
                );
            if supervised {
                super::command_catalog::authorize_compiled(session, &command)?;
            }
            Self::authority(
                session,
                queue,
                "*JOBQ",
                if command == "WRKJOBQ" {
                    crate::auth::L400Authority::Use
                } else if supervised {
                    crate::auth::L400Authority::Change
                } else {
                    crate::auth::L400Authority::All
                },
            )?;
            verify_binding(session, Self::queue_binding(store.snapshot()?, queue)?)?;
            let mut settings = store
                .snapshot()?
                .queues
                .get(queue)
                .cloned()
                .ok_or_else(|| invalid("Queue not associated with scheduler"))?;
            if command != "WRKJOBQ" {
                if command == "CHGJOBQ" {
                    settings.max_active = fields
                        .get("MAXACT")
                        .ok_or_else(|| invalid("MAXACT is required"))?
                        .parse()
                        .map_err(invalid)?;
                } else {
                    settings.held = command == "HLDJOBQ";
                }
                if let Some(reviewed) = fields.get("OBJID") {
                    let change = if command == "CHGJOBQ" {
                        crate::scheduler::queue_control::QueueChange::MaxActive(settings.max_active)
                    } else {
                        crate::scheduler::queue_control::QueueChange::Hold(settings.held)
                    };
                    settings = store.change_reviewed_queue(queue, reviewed, change)?;
                } else {
                    // Existing non-reviewed CL/CLI requests keep their contract.
                    store.configure_queue(queue, settings.clone())?;
                }
            }
            let tables = if command == "WRKJOBQ" {
                vec![super::JobQueueView::from_snapshot(store.snapshot()?, queue)?.table()?]
            } else {
                vec![]
            };
            return Ok(Response {
                tables,
                ..Response::status(
                    "CPF0000",
                    format!(
                        "{queue} subsystem={} held={} max_active={}",
                        settings.subsystem, settings.held, settings.max_active
                    ),
                )
            });
        }
        if matches!(command.as_str(), "STRSBS" | "ENDSBS" | "CHGSBSD") {
            let subsystem_name = crate::scheduler::registry::control_key(
                store.snapshot()?,
                fields
                    .get("SBS")
                    .ok_or_else(|| invalid("SBS is required"))?,
            )?;
            let subsystem = subsystem_name.as_str();
            Self::authority(session, subsystem, "*SBSD", crate::auth::L400Authority::All)?;
            let expected = store
                .snapshot()?
                .catalog_subsystems
                .get(subsystem)
                .ok_or_else(|| invalid("Subsystem catalog identity not pinned"))?;
            if catalog_identity(&self.root, subsystem, "*SBSD")? != *expected {
                return Err(invalid("Subsystem catalog identity changed"));
            }
            let mut settings = store
                .snapshot()?
                .subsystems
                .get(subsystem)
                .cloned()
                .ok_or_else(|| invalid("Subsystem not configured"))?;
            if command == "CHGSBSD" {
                settings.max_active = fields
                    .get("MAXACT")
                    .ok_or_else(|| invalid("MAXACT is required"))?
                    .parse()
                    .map_err(invalid)?;
            } else {
                settings.active = command == "STRSBS";
            }
            store.configure_subsystem(subsystem, settings)?;
            return Ok(Response::status(
                "CPF0000",
                "Subsystem dispatch updated; existing jobs retain their lifecycle",
            ));
        }
        let admin = |job: &crate::scheduler::ScheduledJob| {
            session.context.identity.uid == job.context.uid
                || (Self::job_binding(job)
                    .and_then(|b| verify_binding(session, b))
                    .is_ok()
                    && Self::authority(
                        session,
                        &job.queue,
                        "*JOBQ",
                        crate::auth::L400Authority::All,
                    )
                    .is_ok())
        };
        if matches!(command.as_str(), "WRKACTJOB" | "WRKUSRJOB" | "WRKJOB") {
            let selection = if command == "WRKJOB" {
                Some(
                    fields
                        .get("JOB")
                        .ok_or_else(|| invalid("JOB is required"))?
                        .parse::<super::JobSelector>()?,
                )
            } else {
                None
            };
            let number = selection.as_ref().map(super::JobSelector::number);
            let snapshot = store.snapshot()?;
            let subsystem = if let Some((name, reviewed)) =
                active.as_ref().and_then(super::ActiveJobQuery::subsystem)
            {
                let key = crate::scheduler::registry::query_key(snapshot, name)?;
                let id = registry::subsystem(session, snapshot, &key)?;
                if reviewed.is_some_and(|value| value != id) {
                    return Err(invalid("Reviewed subsystem identity changed"));
                }
                Some((key, id))
            } else {
                None
            };
            let jobs: Vec<_> = snapshot
                .jobs
                .values()
                .filter(|job| {
                    selection
                        .as_ref()
                        .is_none_or(|s| s.matches(job.number, &job.context.profile, &job.name))
                        && admin(job)
                        && user_uid.is_none_or(|uid| job.context.uid == uid)
                        && active.as_ref().is_none_or(|filter| {
                            filter.accepts_job(job.number, &job.context.profile, &job.name)
                        })
                        && subsystem.as_ref().is_none_or(|(key, id)| {
                            Self::job_binding(job).is_ok_and(|pin| {
                                pin.subsystem == *key
                                    && pin.subsystem_id == *id
                                    && verify_binding(session, pin).is_ok()
                            })
                        })
                        && (command != "WRKACTJOB"
                            || matches!(
                                job.state,
                                JobState::Starting
                                    | JobState::Running
                                    | JobState::RunningHeld
                                    | JobState::Ending
                            ))
                })
                .collect();
            if number.is_some() && jobs.is_empty() {
                return Err(invalid("Job unavailable or unauthorized"));
            }
            // Job visibility grants no message read/reply authority. Historical
            // correlation requires current admission rights as well; revocation
            // hides it without altering/rebinding the durable association.
            let bindings = jobs
                .iter()
                .map(|job| {
                    if Self::job_binding(job)
                        .and_then(|b| verify_binding(session, b))
                        .is_err()
                        || Self::authority(
                            session,
                            &job.queue,
                            "*JOBQ",
                            crate::auth::L400Authority::Use,
                        )
                        .is_err()
                        || Self::authority(
                            session,
                            &snapshot.queues[&job.queue].subsystem,
                            "*SBSD",
                            crate::auth::L400Authority::Use,
                        )
                        .is_err()
                    {
                        return Ok(None);
                    }
                    Ok(store
                        .session_binding(job.number)?
                        .map(|b| (b.session.as_str().to_string(), b.database_context)))
                })
                .collect::<io::Result<Vec<_>>>()?;
            let selected = if command == "WRKJOB" && number.is_some() {
                Some((
                    (*jobs[0]).clone(),
                    store.session_binding(jobs[0].number)?.cloned(),
                ))
            } else {
                None
            };
            let mut response = Response {
                tables: vec![ResultTable {
                    columns: [
                        "NUMBER",
                        "NAME",
                        "USER",
                        "UID",
                        "STATUS",
                        "JOBQ",
                        "PID",
                        "RESULT",
                        "SUBSYSTEM",
                        "COMMAND",
                        "STATE",
                        "SESSION_ID",
                        "DUE_UTC",
                        "LOCAL_AT",
                        "TIMEZONE",
                        "TZ_DIGEST",
                        "OFFSET_SECONDS",
                        "MISSED",
                        "GRACE",
                        "SERIES_ID",
                        "ORDINAL",
                        "COUNT",
                        "CADENCE",
                        "CURSOR_ID",
                        "CURSOR_ORDINAL",
                        "PROCESS_OBSERVATION",
                        "PROCESS_STATE",
                        "CPU_MS",
                        "RSS_KIB",
                        "VIRTUAL_KIB",
                        "HOST_EXECUTION_SECONDS",
                        "EFFECTIVE_EXECUTION_SECONDS",
                        "DATABASE_CONTEXT",
                        "JOBPTY",
                        "EFFECTIVE_JOBPTY",
                        "AGESTEP",
                        "AGECREDIT",
                        "RUNPTY",
                        "NICE_TARGET",
                    ]
                    .into_iter()
                    .map(str::to_string)
                    .collect(),
                    rows: jobs
                        .iter()
                        .zip(bindings)
                        .map(|(job, binding)| {
                            let (observed, sample) = if matches!(
                                job.state,
                                JobState::Running | JobState::RunningHeld | JobState::Ending
                            ) {
                                match job
                                    .process
                                    .as_ref()
                                    .map(crate::scheduler::ProcessSample::read)
                                {
                                    Some(Ok(Some(s))) => ("CURRENT", Some(s)),
                                    Some(Ok(None)) => ("NOT_CURRENT", None),
                                    _ => ("UNAVAILABLE", None),
                                }
                            } else {
                                ("NOT_APPLICABLE", None)
                            };
                            vec![
                                Some(job.number.to_string()),
                                Some(job.name.clone()),
                                Some(job.context.profile.clone()),
                                Some(job.context.uid.to_string()),
                                Some(job.state.to_string()),
                                Some(job.queue.clone()),
                                job.process.as_ref().map(|p| p.pid.to_string()),
                                job.result.as_ref().map(|r| format!("{r:?}")),
                                Some(snapshot.queues[&job.queue].subsystem.clone()),
                                Some(job.command.clone()),
                                Some(format!("{:?}", job.state)),
                                binding.as_ref().map(|b| b.0.clone()),
                                job.occurrence.as_ref().map(|o| o.due_utc.to_string()),
                                job.occurrence.as_ref().map(|o| o.local.clone()),
                                job.occurrence.as_ref().map(|o| o.timezone.clone()),
                                job.occurrence.as_ref().map(|o| o.timezone_digest.clone()),
                                job.occurrence
                                    .as_ref()
                                    .map(|o| o.offset_seconds.to_string()),
                                job.occurrence.as_ref().map(|o| format!("{:?}", o.missed)),
                                job.occurrence.as_ref().map(|o| o.grace_seconds.to_string()),
                                job.series.as_ref().map(|s| s.first_number.to_string()),
                                job.series.as_ref().map(|s| s.ordinal.to_string()),
                                job.series.as_ref().map(|s| s.count.to_string()),
                                job.series
                                    .as_ref()
                                    .and_then(|s| s.cadence)
                                    .map(|c| c.keyword().into()),
                                job.cursor.as_ref().map(|c| c.cursor.to_string()),
                                job.cursor.as_ref().map(|c| c.ordinal.to_string()),
                                Some(observed.into()),
                                sample.as_ref().map(|s| s.state.clone()),
                                sample.as_ref().map(|s| s.cpu_ms.to_string()),
                                sample.as_ref().map(|s| s.rss_kib.to_string()),
                                sample.as_ref().map(|s| s.virtual_kib.to_string()),
                                Some(job.host_execution_seconds.to_string()),
                                Some(
                                    job.host_execution_seconds
                                        .min(
                                            job.policy
                                                .as_ref()
                                                .map_or(job.host_execution_seconds, |p| {
                                                    p.elapsed_seconds
                                                }),
                                        )
                                        .to_string(),
                                ),
                                Some(
                                    match binding.and_then(|b| b.1) {
                                        Some(true) => "POSTGRESQL",
                                        Some(false) => "NONE",
                                        None => "UNKNOWN",
                                    }
                                    .into(),
                                ),
                                Some(job.priority.to_string()),
                                Some(crate::scheduler::aging::effective(job).to_string()),
                                job.policy
                                    .as_ref()
                                    .and_then(|p| p.aging_step)
                                    .map(|v| v.to_string()),
                                job.dispatch_age.map(|v| v.to_string()),
                                job.policy
                                    .as_ref()
                                    .and_then(|p| p.run_priority)
                                    .map(|v| v.to_string()),
                                job.policy.as_ref().and_then(|p| p.run_priority).map(|p| {
                                    crate::scheduler::priority::linux_nice(p)
                                        .expect("validated priority")
                                        .to_string()
                                }),
                            ]
                        })
                        .collect(),
                }],
                ..Response::status(
                    "CPF0000",
                    format!(
                        "{} durable jobs\n{}",
                        jobs.len(),
                        jobs.iter()
                            .map(|job| format!(
                                "{} {} {} {:?} {} {:?}",
                                job.number,
                                job.name,
                                job.context.profile,
                                job.state,
                                job.queue,
                                job.result
                            ))
                            .collect::<Vec<_>>()
                            .join("\n")
                    ),
                )
            };
            drop(store);
            if let Some(query) = &active {
                query.order(&mut response.tables[0])?;
                // CLI and structured screens share the same measured rows.
                let mut text = vec![format!("{} durable jobs", response.tables[0].rows.len())];
                for job in super::JobView::decode(&response)? {
                    let (cpu, memory) = job
                        .sample
                        .as_ref()
                        .map(|sample| (sample.cpu_ms.to_string(), sample.rss_kib.to_string()))
                        .unwrap_or_else(|| ("-".into(), "-".into()));
                    text.push(format!(
                        "{} {} {} {} CPU_MS={cpu} RSS_KIB={memory}",
                        job.qualified_name(),
                        job.state,
                        job.subsystem,
                        job.queue
                    ));
                }
                response.message = text.join("\n");
            }
            if let Some((selected, binding)) = selected {
                let diagnostic = self.lifecycle_diagnostic(session, &selected, binding.as_ref())?;
                response.message.push_str("\nLive lifecycle observations\n");
                for row in &diagnostic.rows {
                    response.message.push_str(&format!(
                        "{}: {}\n",
                        row[0].as_deref().unwrap_or_default(),
                        row[1].as_deref().unwrap_or_default()
                    ));
                }
                response.tables.push(diagnostic);
            }
            return Ok(response);
        }
        let selection = fields
            .get("JOB")
            .ok_or_else(|| invalid("Persistent JOB number is required; PID is not a job identity"))?
            .parse::<super::JobSelector>()?;
        let number = selection.number();
        let job = store
            .snapshot()?
            .jobs
            .get(&number)
            .filter(|job| selection.matches(job.number, &job.context.profile, &job.name))
            .cloned()
            .ok_or_else(|| invalid("Unknown job"))?;
        if !admin(&job) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Job authority insufficient",
            ));
        }
        if command == "DSPJOBLOG" {
            use std::io::Read;
            use std::os::unix::fs::OpenOptionsExt;
            let from = fields
                .get("FROM")
                .map_or(Ok(1), |s| s.parse::<u64>().map_err(invalid))?;
            let maximum = fields
                .get("MAXENT")
                .map_or(Ok(1024), |s| s.parse::<usize>().map_err(invalid))?;
            if from == 0 || !(1..=1024).contains(&maximum) {
                return Err(invalid("DSPJOBLOG requires FROM >= 1 and MAXENT 1..1024"));
            }
            let events = if let Some(binding) = store.session_binding(number)? {
                let _logs = locked(&self.logs)?;
                log::events(&self.root, number, &binding.session)?
            } else {
                vec![]
            };
            let file = fs::OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
                .open(self.root.join(format!(".scheduler/logs/{number}.log")));
            let mut bytes = Vec::new();
            let cancelled_before_execution = job.state == JobState::Cancelled
                && matches!(&job.result, Some(JobResult::Cancelled))
                && job.process.is_none()
                && store.session_binding(number)?.is_none();
            match file {
                Ok(file) => {
                    if !file.metadata()?.is_file() {
                        return Err(invalid("Invalid job log"));
                    }
                    file.take(output::MAX_MESSAGE as u64 + 1)
                        .read_to_end(&mut bytes)?;
                    if bytes.len() > output::MAX_MESSAGE {
                        return Err(invalid("Job log exceeds response limit"));
                    }
                    if let Some(
                        result @ (JobResult::Interrupted
                        | JobResult::InterruptedAcknowledged
                        | JobResult::Signal(_)),
                    ) = job.result.as_ref()
                        && let Some(binding) = store.session_binding(number)?
                        && let Some(native) = output::read(&self.root, number, &binding.session)?
                    {
                        output::include_stopped(&mut bytes, result, &native);
                    }
                }
                Err(error)
                    if error.kind() == io::ErrorKind::NotFound && cancelled_before_execution =>
                {
                    bytes.extend_from_slice(
                        b"Cancelled before execution; no program output was produced",
                    )
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    let native = store
                        .session_binding(number)?
                        .map(|binding| output::read(&self.root, number, &binding.session))
                        .transpose()?
                        .flatten();
                    if let Some(native) = native {
                        let result = job.result.as_ref().map_or_else(
                            || "not yet recorded".into(),
                            |value| format!("{value:?}"),
                        );
                        bytes.extend_from_slice(
                            format!(
                                "Native program output (job {}; result {}):\n{}",
                                job.state, result, native
                            )
                            .as_bytes(),
                        );
                    } else if !events.is_empty()
                        || matches!(
                            job.state,
                            JobState::Starting
                                | JobState::Running
                                | JobState::RunningHeld
                                | JobState::Ending
                        )
                    {
                        bytes.extend_from_slice(b"Final result not yet recorded");
                    } else {
                        return Err(error);
                    }
                }
                Err(error) => return Err(error),
            }
            let selected = events
                .iter()
                .filter(|e| e.sequence >= from)
                .take(maximum + 1)
                .collect::<Vec<_>>();
            let more = selected.len() > maximum;
            let selected = &selected[..selected.len().min(maximum)];
            let next = if more {
                format!(
                    "\nMore command history; next FROM({})",
                    selected.last().unwrap().sequence + 1
                )
            } else {
                String::new()
            };
            let history = selected
                .iter()
                .map(|e| {
                    format!(
                        "{} req={} depth={} {} {}{}",
                        e.sequence,
                        e.request,
                        e.depth,
                        e.command,
                        e.code.as_deref().unwrap_or("INTENT"),
                        e.reference.map(|n| format!(" ref={n}")).unwrap_or_default()
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            return Ok(Response {
                tables: vec![ResultTable {
                    columns: [
                        "SEQUENCE",
                        "REQUEST",
                        "COMMAND",
                        "DEPTH",
                        "CODE",
                        "REFERENCE",
                    ]
                    .into_iter()
                    .map(String::from)
                    .collect(),
                    rows: selected
                        .iter()
                        .map(|e| {
                            vec![
                                Some(e.sequence.to_string()),
                                Some(e.request.to_string()),
                                Some(e.command.clone()),
                                Some(e.depth.to_string()),
                                e.code.clone(),
                                e.reference.map(|n| n.to_string()),
                            ]
                        })
                        .collect(),
                }],
                ..Response::status(
                    "CPF0000",
                    format!(
                        "{}{}{}{}",
                        String::from_utf8_lossy(&bytes),
                        if history.is_empty() {
                            ""
                        } else {
                            "\nCommand history:\n"
                        },
                        history,
                        next
                    ),
                )
            });
        }
        verify_binding(session, Self::job_binding(&job)?)?;
        if command == "CHGJOB" {
            let priority = crate::scheduler::dispatch_priority::parse(
                fields
                    .get("JOBPTY")
                    .ok_or_else(|| invalid("JOBPTY required"))?,
            )?;
            let changed = store.change_pending_priority(number, priority)?;
            return Ok(Response::status(
                "CPF0000",
                format!(
                    "Job {number} JOBPTY {} -> {}; effective {}; RUNPTY and captured policy unchanged",
                    changed.previous, changed.current, changed.effective
                ),
            ));
        }
        if command == "RCVJOB" {
            Self::authority(
                session,
                &job.queue,
                "*JOBQ",
                crate::auth::L400Authority::All,
            )?;
            if fields.get("CONFIRM").map(String::as_str) != Some("*YES") {
                return Err(invalid(
                    "Reconciliation requires CONFIRM(*YES); inspect effects before acknowledging",
                ));
            }
            store.acknowledge_interrupted(number)?;
        } else if matches!(job.state, JobState::Queued | JobState::Held) {
            match command.as_str() {
                "HLDJOB" => store.hold_pending(number, true)?,
                "RLSJOB" => store.hold_pending(number, false)?,
                "ENDJOB" => store.cancel_pending(number)?,
                _ => return Err(invalid("Unsupported pending control")),
            }
        } else {
            drop(store);
            let control = locked(&self.controls)?
                .get(&number)
                .cloned()
                .ok_or_else(|| invalid("No owned executor; inspect recovery state"))?;
            match command.as_str() {
                "HLDJOB" => control.set_hold(true)?,
                "RLSJOB" => control.set_hold(false)?,
                "ENDJOB" => {
                    if option == "*CNTRLD"
                        && let Some(delay) = self.controlled_cleanup_candidate
                    {
                        if let Some(messages) = &session.messages {
                            let binding = locked(&self.store)?
                                .session_binding(number)?
                                .ok_or_else(|| invalid("Target worker binding absent"))?
                                .clone();
                            if messages.has_session_writers(binding.session.as_str())? {
                                return Err(invalid(
                                    "Active or joining writers are outside controlled cleanup candidate; no intent accepted",
                                ));
                            }
                        }
                        control.begin_controlled_cleanup(delay)?;
                    } else {
                        control.end(option == "*IMMED")?;
                    }
                }
                _ => return Err(invalid("Unsupported executor control")),
            }
        }
        Ok(Response::status(
            "CPF0000",
            "Job control acknowledged; query WRKJOB for observed final result",
        ))
    }

    pub(super) fn wait_target(
        &self,
        session: &Session,
        number: u64,
    ) -> io::Result<(
        crate::scheduler::ScheduledJob,
        Option<crate::scheduler::SessionBinding>,
    )> {
        let identity = crate::identity::account_identity(session.peer.uid, session.peer.gid)?;
        if identity.uid != session.context.identity.uid
            || identity.profile != session.context.identity.profile
            || identity.group_ids != session.context.identity.group_ids
            || identity.groups != session.context.identity.groups
        {
            return Err(invalid("Authenticated job identity changed"));
        }
        let store = locked(&self.store)?;
        let job = store
            .snapshot()?
            .jobs
            .get(&number)
            .ok_or_else(|| invalid("Job unavailable"))?;
        if identity.uid != job.context.uid || identity.profile != job.context.profile {
            Self::authority(
                session,
                &job.queue,
                "*JOBQ",
                crate::auth::L400Authority::All,
            )?;
        }
        Self::authority(
            session,
            &job.queue,
            "*JOBQ",
            crate::auth::L400Authority::Use,
        )?;
        Self::authority(
            session,
            &store.snapshot()?.queues[&job.queue].subsystem,
            "*SBSD",
            crate::auth::L400Authority::Use,
        )?;
        verify_binding(session, Self::job_binding(job)?)?;
        Ok((job.clone(), store.session_binding(number)?.cloned()))
    }
    fn bind_worker(
        &self,
        session: &Session,
        job: &crate::scheduler::ScheduledJob,
        catalog: &RwLock<()>,
        guard: Option<&KernelGuard>,
    ) -> io::Result<()> {
        let deadline = std::time::Instant::now()
            + std::time::Duration::from_secs(super::call::elapsed_seconds(session)?);
        let _read =
            super::catalog_read_before_effect(catalog, Some(deadline)).map_err(|error| {
                invalid(format!(
                    "Worker association catalog acquisition {error:?}; association not committed"
                ))
            })?;
        if let Some(guard) = guard {
            guard.check()?;
        }
        if crate::cancellation::requested() || super::filesystem::pending(&self.root)? {
            return Err(invalid(
                "Worker association cancelled or catalog recovery required",
            ));
        }
        let identity = crate::identity::account_identity(session.peer.uid, session.peer.gid)?;
        if session.context.root != self.root
            || session.peer.uid != job.context.uid
            || session.peer.gid != job.context.gid
            || identity.profile != job.context.profile
            || identity.group_ids != job.context.supplementary_gids
            || identity.profile != session.context.identity.profile
            || identity.groups != session.context.identity.groups
            || session.context.current_library != job.context.current_library
            || session.context.library_list != job.context.library_list
        {
            return Err(invalid(
                "Worker association requires current authenticated submitted context",
            ));
        }
        Self::authority(
            session,
            &job.queue,
            "*JOBQ",
            crate::auth::L400Authority::Use,
        )?;
        let subsystem = locked(&self.store)?.snapshot()?.queues[&job.queue]
            .subsystem
            .clone();
        Self::authority(
            session,
            &subsystem,
            "*SBSD",
            crate::auth::L400Authority::Use,
        )?;
        verify_binding(session, Self::job_binding(job)?)?;
        if let Some(policy) = &job.policy {
            let initial = definitions::admitted_context(session, &policy.jobd.spec)?;
            if initial.current_library != job.context.current_library
                || initial.library_list != job.context.library_list
            {
                return Err(invalid("Admitted JOBD initial context inconsistent"));
            }
        }
        definitions::verify(session)?;
        // Persist before any CALL effect, under the same authority/catalog read.
        resources::verify_profile_pins(&self.root, locked(&self.store)?.snapshot()?)?;
        // Recovery never regenerates/rebinds this association from PID/name.
        if crate::cancellation::requested() {
            return Err(invalid("Worker association cancelled before commit"));
        }
        let mut store = locked(&self.store)?;
        pools::attach(self, &mut store, session, job.number)?;
        store.bind_session_database(
            job.number,
            crate::scheduler::SessionId::try_from(session.job_id.clone())?,
            &job.context,
            session.database.is_some(),
        )
    }

    pub(super) fn tick(
        self: &Arc<Self>,
        services: WorkerServices,
        catalog: Arc<RwLock<()>>,
        guard: Option<KernelGuard>,
        stop: Arc<AtomicBool>,
    ) -> io::Result<()> {
        self.tick_with_spawn(services, catalog, guard, stop, |work| {
            std::thread::Builder::new()
                .name("l400-batch".into())
                .spawn(work)
        })
    }
    fn tick_with_spawn(
        self: &Arc<Self>,
        services: WorkerServices,
        catalog: Arc<RwLock<()>>,
        guard: Option<KernelGuard>,
        stop: Arc<AtomicBool>,
        spawn: impl FnOnce(Box<dyn FnOnce() + Send>) -> io::Result<JoinHandle<()>>,
    ) -> io::Result<()> {
        let (database, toolchain, messages, lifetime) = services;
        lifetime.check_root(&self.root)?;
        self.require_worker_health()?;
        let mut workers = locked(&self.workers)?;
        let mut index = 0;
        while index < workers.len() {
            if workers[index].is_finished() {
                if workers.swap_remove(index).join().is_err() {
                    // Stop the owner; reopening classifies in-flight work as
                    // Interrupted instead of silently losing a worker panic.
                    self.worker_failed.store(true, Ordering::Release);
                    return Err(invalid("Batch worker panicked; restart and reconcile jobs"));
                }
            } else {
                index += 1;
            }
        }
        // Keep publication serialized with other ticks and join: a durable
        // Starting reservation must not become detached from its handle.
        self.materialize_cursors(&catalog, guard.as_ref(), &stop, &lifetime)?;
        // Like cursor materialization, idle/full/future/uncertain polling needs
        // no catalog lock. This is advisory only; drop store before catalog,
        // then claim below with fresh time and current identities/limits.
        let work_pending = {
            let store = locked(&self.store)?;
            store.claim_work_pending_at(crate::scheduler::calendar::utc_now()?)?
        };
        if !work_pending {
            return Ok(());
        }
        // Same lock order as commands: catalog before scheduler. A busy catalog
        // postpones dispatch; no reservation/effect has been accepted yet.
        let catalog_read = match catalog.try_read() {
            Ok(guard) => guard,
            Err(std::sync::TryLockError::WouldBlock) => return Ok(()),
            Err(_) => return Err(invalid("Resource dispatch catalog lock poisoned")),
        };
        let mut store = locked(&self.store)?;
        self.require_worker_health()?;
        resources::verify_profile_pins(&self.root, store.snapshot()?)?;
        pools::require_physical_backend(self)?;
        let job = match store.claim_next() {
            Ok(job) => job,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => None,
            Err(error) => return Err(error),
        };
        drop(store);
        drop(catalog_read);
        let Some(job) = job else {
            return Ok(());
        };
        let control = Control::new(self.store.clone(), job.number);
        #[cfg(test)]
        let control = {
            let mut control = control;
            if let Some(trace) = &self.execution_witness {
                if !trace.matches_root(&self.root) {
                    trace.invalidate();
                }
                Arc::get_mut(&mut control)
                    .expect("New Control has one owner")
                    .witness = Some(trace.clone());
            }
            control
        };
        locked(&self.controls)?.insert(job.number, control.clone());
        let number = job.number;
        let owner = self.clone();
        let work = Box::new(move || {
            let sql_boundary_failed = std::cell::Cell::new(false);
            #[cfg(test)]
            let _witness = control
                .witness
                .as_ref()
                .map(|trace| crate::execution_witness::bind(trace.clone(), job.number));
            let result = crate::cancellation::scope(stop.clone(), || {
                crate::cancellation::job_scope(
                    control.cancellation.clone(),
                    || -> io::Result<Response> {
                        crate::scheduler::execution::validate(job.host_execution_seconds)?;
                        if job.host_execution_seconds > owner.host_execution_seconds {
                            return Err(invalid(
                                "Captured batch execution limit exceeds current host ceiling",
                            ));
                        }
                        let elapsed = crate::scheduler::execution::effective(
                            job.host_execution_seconds,
                            job.policy.as_ref(),
                        )?;
                        // Association and CALL share one captured finite budget.
                        // Nested CALL deadlines cannot extend this parent.
                        crate::cancellation::deadline(
                            std::time::Duration::from_secs(elapsed),
                            || {
                                let peer = PeerCredentials {
                                    pid: std::process::id() as i32,
                                    uid: job.context.uid,
                                    gid: job.context.gid,
                                };
                                let mut session = Session::create_with_lifetime(
                                    &owner.root,
                                    peer,
                                    database,
                                    lifetime.clone(),
                                )?;
                                if session.context.identity.profile != job.context.profile
                                    || session.context.identity.group_ids
                                        != job.context.supplementary_gids
                                {
                                    return Err(invalid(
                                        "Submitted account identity changed before dispatch",
                                    ));
                                }
                                session.context.current_library =
                                    job.context.current_library.clone();
                                session.context.library_list = job.context.library_list.clone();
                                session.library_use.update(&session.context);
                                session.kernel_guard = guard.clone();
                                session.batch_policy = job.policy.clone();
                                session.batch_host_execution_seconds =
                                    Some(job.host_execution_seconds);
                                session.batch_binding = job.binding.clone();
                                session.toolchain = toolchain;
                                session.own_services = owner.own_services.clone();
                                session.own_embedding = owner.own_embedding.clone();
                                session.writer_catalog = Some(catalog.clone());
                                session.batch = Some(owner.clone());
                                session.messages = messages;
                                session.control = Some(control.clone());
                                session.initialize_group()?;
                                owner.bind_worker(&session, &job, &catalog, guard.as_ref())?;
                                let tokens = crate::cl::tokenize(&job.command).map_err(invalid)?;
                                let finished = Manager::execute_bound_request(
                                    &mut session,
                                    Request {
                                        version: PROTOCOL_VERSION,
                                        command: tokens[0].clone(),
                                        arguments: tokens[1..].to_vec(),
                                        structured: false,
                                    },
                                    &catalog,
                                    guard.as_ref(),
                                );
                                sql_boundary_failed.set(finished.is_err());
                                #[cfg(test)]
                                {
                                    let probe = { locked(&owner.sql_dispatch_probe)?.clone() };
                                    if let Some(probe) = probe {
                                        probe.observe(&session, &finished)?;
                                    }
                                }
                                finished
                            },
                        )
                    },
                )
            });
            let message = match &result {
                Ok(response) => format!("{} {}", response.code, response.message),
                Err(error) => error.to_string(),
            };
            let log = crate::persistence::atomic_write(
                &owner
                    .root
                    .join(format!(".scheduler/logs/{}.log", job.number)),
                message.as_bytes(),
                0o600,
            );
            if log.is_err() {
                owner.worker_failed.store(true, Ordering::Release);
            }
            let completion = locked(&control.state).map(|processes| {
                (
                    processes.outcome.clone(),
                    processes.groups.is_empty(),
                    processes.primary,
                    processes.service_activity.idle(),
                )
            });
            let settlement = locked(&owner.store).and_then(|mut store| {
                let result = (|| {
                    let current = store.snapshot()?.jobs[&job.number].state;
                    if current == JobState::Interrupted
                        && store.snapshot()?.endings.contains_key(&job.number)
                    {
                        // The explicit candidate already quarantined this attempt.
                        // Never replay cleanup or convert it into terminal success.
                        return Ok(());
                    }
                    if log.is_err()
                        || sql_boundary_failed.get()
                        || control.log_failed.load(Ordering::Acquire)
                        || stop.load(Ordering::Acquire)
                    {
                        return store.interrupt(job.number);
                    }
                    let (outcome, groups_empty, primary, service_idle) = completion?;
                    if !service_idle || !groups_empty {
                        return store.interrupt(job.number);
                    }
                    let settled = if let Some(outcome) = outcome {
                        store.finish(job.number, outcome)
                    } else if current == JobState::Starting
                        && !control.launched.load(Ordering::Acquire)
                        && !control.interpreter_entered.load(Ordering::Acquire)
                    {
                        store.finish(job.number, JobResult::LaunchError(message))
                    } else {
                        store.interrupt(job.number)
                    };
                    settled?;
                    pools::reap(&owner, &mut store, job.number, groups_empty, primary)
                })();
                #[cfg(test)]
                if result.is_ok()
                    && let Some(trace) = &control.witness
                {
                    match store.snapshot() {
                        Ok(snapshot) => match snapshot.jobs.get(&job.number) {
                            Some(job) => {
                                if let Some(detail) =
                                    crate::execution_witness::terminal_detail(job.state)
                                {
                                    trace.record(
                                        job.number,
                                        crate::execution_witness::Kind::TerminalCommitted,
                                        detail,
                                    );
                                }
                            }
                            None => trace.invalidate(),
                        },
                        Err(_) => trace.invalidate(),
                    }
                }
                if result.is_err() {
                    owner.worker_failed.store(true, Ordering::Release);
                }
                result
            });
            if settlement.is_err() {
                owner.worker_failed.store(true, Ordering::Release);
            }
            if let Ok(mut controls) = owner.controls.lock() {
                controls.remove(&job.number);
            }
        });
        let worker = match spawn(work) {
            Ok(worker) => worker,
            Err(error) => {
                locked(&self.controls)?.remove(&number);
                let message = format!("Worker thread creation failed before execution: {error}");
                let log = crate::persistence::atomic_write(
                    &self.root.join(format!(".scheduler/logs/{number}.log")),
                    message.as_bytes(),
                    0o600,
                );
                let mut store = locked(&self.store)?;
                let result = if log.is_ok() {
                    store.finish(number, JobResult::LaunchError(message))
                } else {
                    self.worker_failed.store(true, Ordering::Release);
                    store.interrupt(number)
                };
                if result.is_err() {
                    self.worker_failed.store(true, Ordering::Release);
                }
                result?;
                pools::reap(self, &mut store, number, true, None)?;
                return Err(error);
            }
        };
        workers.push(worker);
        Ok(())
    }
    pub(super) fn command_event(
        &self,
        session: &Session,
        command: &str,
        request: Option<u64>,
        response: Option<&Response>,
    ) -> io::Result<u64> {
        let control = session
            .control
            .as_ref()
            .ok_or_else(|| invalid("No owned executor for job history"))?;
        let result = (|| {
            self.require_worker_health()?;
            let binding = {
                let store = locked(&self.store)?;
                let binding = store
                    .session_binding(control.number)?
                    .ok_or_else(|| invalid("Missing durable executor association"))?;
                if binding.session.as_str() != session.job_id
                    || binding.context.uid != session.peer.uid
                    || binding.context.profile != session.context.identity.profile
                {
                    return Err(invalid("Job log session association changed"));
                }
                binding.session.clone()
            };
            let _logs = locked(&self.logs)?;
            let reference = response
                .filter(|r| r.succeeded())
                .filter(|_| matches!(command, "SNDPGMMSG" | "L400SPOOL"))
                .and_then(|r| r.tables.first())
                .and_then(|t| {
                    t.columns
                        .iter()
                        .position(|c| c == "NUMBER")
                        .and_then(|index| t.rows.first()?.get(index)?.as_deref()?.parse().ok())
                });
            log::append(
                &self.root,
                control.number,
                &binding,
                log::Event {
                    sequence: 0,
                    request: request.unwrap_or(0),
                    command: command.into(),
                    depth: session.call_depth,
                    code: response.map(|r| r.code.clone()),
                    reference,
                },
            )
        })();
        let refused_before_dispatch = request.is_none()
            && response.is_none()
            && result.as_ref().is_err_and(log::admission_refused);
        if result.is_err() && !refused_before_dispatch {
            control.log_failed.store(true, Ordering::Release);
            self.worker_failed.store(true, Ordering::Release);
        }
        result
    }
    fn require_worker_health(&self) -> io::Result<()> {
        if self.worker_failed.load(Ordering::Acquire) {
            return Err(invalid(
                "Batch supervisor failed; restart and reconcile before dispatch",
            ));
        }
        Ok(())
    }
    pub(super) fn join(&self) -> io::Result<()> {
        let mut workers = locked(&self.workers)?;
        for worker in workers.drain(..) {
            if worker.join().is_err() {
                self.worker_failed.store(true, Ordering::Release);
            }
        }
        drop(workers);
        let mut store = locked(&self.store)?;
        let unsettled: Vec<_> = store
            .snapshot()?
            .jobs
            .values()
            .filter(|job| {
                matches!(
                    job.state,
                    JobState::Starting
                        | JobState::Running
                        | JobState::RunningHeld
                        | JobState::Ending
                )
            })
            .map(|job| job.number)
            .collect();
        for number in unsettled {
            self.worker_failed.store(true, Ordering::Release);
            store.interrupt(number)?;
        }
        self.require_worker_health()
    }
}

#[cfg(test)]
mod execution_lifecycle_tests;

impl Manager {
    /// The actual batch root-request boundary. SQL close is observed after the
    /// existing Resource finish, never used as global cleanup/settlement proof.
    pub(super) fn execute_bound_request(
        session: &mut Session,
        request: Request,
        catalog: &RwLock<()>,
        guard: Option<&KernelGuard>,
    ) -> io::Result<Response> {
        let response = execute_request(session, request, catalog, guard);
        if session.end_cleanup_claimed {
            return Err(invalid("Ending resources retained; no SQL close replay"));
        }
        match session.close_database() {
            Ok(()) => Ok(response),
            Err(close) => {
                #[derive(Debug)]
                struct Failure {
                    code: String,
                    message: String,
                    close: io::Error,
                }
                impl std::fmt::Display for Failure {
                    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                        write!(
                            f,
                            "Batch response {}: {}; SQL close uncertain without replay: {}",
                            self.code, self.message, self.close
                        )
                    }
                }
                impl std::error::Error for Failure {
                    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
                        Some(&self.close)
                    }
                }
                Err(io::Error::other(Failure {
                    code: response.code,
                    message: response.message,
                    close,
                }))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn queue_control_keywords_match_current_shared_runtime_metadata() {
        for command in ["WRKJOBQ", "HLDJOBQ", "RLSJOBQ", "CHGJOBQ"] {
            let metadata = crate::cmd::runtime_command_metadata(command).unwrap();
            assert_eq!(
                super::command_parameters(command),
                metadata
                    .parameters
                    .iter()
                    .map(|p| p.name)
                    .collect::<Vec<_>>()
            );
        }
    }
    #[test]
    fn pending_priority_dispatch_has_only_explicit_job_and_priority_keywords() {
        assert!(super::Manager::handles("CHGJOB"));
        assert_eq!(super::command_parameters("CHGJOB"), ["JOB", "JOBPTY"]);
    }

    fn quota_fixture() -> (tempfile::TempDir, Arc<Manager>, Session, u64) {
        use sha2::{Digest, Sha256};
        let (root, manager, mut session) = fixture();
        let number = submit(&manager, &session, "TRUE");
        let job = locked(&manager.store)
            .unwrap()
            .claim_next()
            .unwrap()
            .unwrap();
        manager
            .bind_worker(&session, &job, &RwLock::new(()), None)
            .unwrap();
        session.batch = Some(manager.clone());
        session.control = Some(Control::new(manager.store.clone(), number));
        assert_eq!(
            manager.command_event(&session, "CALL", None, None).unwrap(),
            1
        );
        let mut events = vec![log::Event {
            sequence: 1,
            request: 1,
            command: "CALL".into(),
            depth: 0,
            code: None,
            reference: None,
        }];
        for i in 0..8191u64 {
            let request = 2 * i + 2;
            events.push(log::Event {
                sequence: request,
                request,
                command: "DSPLIBL".into(),
                depth: 1,
                code: None,
                reference: None,
            });
            events.push(log::Event {
                sequence: request + 1,
                request,
                command: "DSPLIBL".into(),
                depth: 1,
                code: Some("CPF0000".into()),
                reference: None,
            });
        }
        #[derive(serde::Serialize)]
        struct FixturePage<'a> {
            version: u32,
            job: u64,
            session: &'a str,
            number: usize,
            events: &'a [log::Event],
        }
        let mut pages = vec![];
        for index in 0..15 {
            let data = serde_json::to_vec(&FixturePage {
                version: 1,
                job: number,
                session: &session.job_id,
                number: index,
                events: &events[index * 1024..(index + 1) * 1024],
            })
            .unwrap();
            let digest = Sha256::digest(&data)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>();
            crate::persistence::atomic_write(
                &root.path().join(format!(
                    ".scheduler/logs/{number}.events.page-{index:04}.json"
                )),
                &data,
                0o600,
            )
            .unwrap();
            pages.push(serde_json::json!({"sha256":digest}));
        }
        let header = serde_json::to_vec(&serde_json::json!({"version":2,"number":number,"session":session.job_id,"events":events[15*1024..],"pages":pages})).unwrap();
        crate::persistence::atomic_write(
            &root
                .path()
                .join(format!(".scheduler/logs/{number}.events.json")),
            &header,
            0o600,
        )
        .unwrap();
        (root, manager, session, number)
    }
    #[test]
    fn batch_quota_isolation_refusal_has_no_effect_and_keeps_reserved_outer_result() {
        let (root, manager, mut session, number) = quota_fixture();
        let path = root
            .path()
            .join(format!(".scheduler/logs/{number}.events.json"));
        let before = fs::read(&path).unwrap();
        let response = execute_request(
            &mut session,
            Request {
                version: PROTOCOL_VERSION,
                command: "CRTLIB".into(),
                arguments: vec!["LIB(NOEFFECT)".into()],
                structured: true,
            },
            &RwLock::new(()),
            None,
        );
        assert_eq!(response.code, "CPF9898");
        assert!(response.message.contains("capacity reached"));
        assert!(!root.path().join("NOEFFECT").exists());
        assert_eq!(fs::read(&path).unwrap(), before);
        assert!(
            manager.require_worker_health().is_ok(),
            "A known pre-effect quota refusal must not poison other jobs"
        );
        assert!(
            !session
                .control
                .as_ref()
                .unwrap()
                .log_failed
                .load(Ordering::Acquire)
        );
        manager
            .command_event(
                &session,
                "CALL",
                Some(1),
                Some(&Response::status(
                    "CPF0001",
                    "program handled quota refusal",
                )),
            )
            .unwrap();
        let id = crate::scheduler::SessionId::try_from(session.job_id.clone()).unwrap();
        let all = log::events(root.path(), number, &id).unwrap();
        assert_eq!(all.len(), 16384);
        assert_eq!(all.last().unwrap().request, 1);
        assert_eq!(all.last().unwrap().code.as_deref(), Some("CPF0001"));
        assert!(all.iter().all(|e| e.command != "CRTLIB"));
    }
    #[test]
    fn batch_quota_isolation_corrupt_history_keeps_global_uncertainty_barrier() {
        let (root, manager, mut session, number) = quota_fixture();
        let page = root
            .path()
            .join(format!(".scheduler/logs/{number}.events.page-0000.json"));
        let bytes = fs::read(&page).unwrap();
        fs::write(&page, [bytes.as_slice(), b" "].concat()).unwrap();
        let response = execute_request(
            &mut session,
            Request {
                version: PROTOCOL_VERSION,
                command: "CRTLIB".into(),
                arguments: vec!["LIB(NOEFFECT)".into()],
                structured: true,
            },
            &RwLock::new(()),
            None,
        );
        assert_eq!(response.code, "CPF9898");
        assert!(response.message.contains("digest mismatch"));
        assert!(!root.path().join("NOEFFECT").exists());
        assert!(manager.require_worker_health().is_err());
        assert!(
            session
                .control
                .as_ref()
                .unwrap()
                .log_failed
                .load(Ordering::Acquire)
        );
        assert!(
            manager
                .command_event(
                    &session,
                    "CALL",
                    Some(1),
                    Some(&Response::status("CPF0001", "not observed"))
                )
                .is_err()
        );
        assert_eq!(fs::read(&page).unwrap(), [bytes.as_slice(), b" "].concat());
    }
    #[test]
    fn runtime_job_prompt_keys_match_the_actual_scheduler_parser() {
        for command in [
            "WRKACTJOB",
            "WRKUSRJOB",
            "WRKJOB",
            "HLDJOB",
            "RLSJOB",
            "ENDJOB",
            "WRKJOBQ",
            "HLDJOBQ",
            "RLSJOBQ",
            "CHGJOBQ",
            "STRSBS",
            "ENDSBS",
            "CHGSBSD",
            "RCVJOB",
            "DSPJOBLOG",
            "SBMJOB",
        ] {
            let metadata = crate::cmd::runtime_command_metadata(command).unwrap();
            let expected = command_parameters(command)
                .iter()
                .copied()
                .collect::<std::collections::BTreeSet<_>>();
            let actual = metadata
                .parameter_names()
                .into_iter()
                .collect::<std::collections::BTreeSet<_>>();
            assert_eq!(actual, expected, "{command}");
        }
    }
    #[test]
    fn batch_history_pages_query_rejects_stale_cmd_and_invalid_bounds_without_changes() {
        let (root, manager, session) = fixture();
        let number = submit(&manager, &session, "TRUE");
        manager
            .store
            .lock()
            .unwrap()
            .cancel_pending(number)
            .unwrap();
        let state = fs::read(root.path().join(".scheduler/state.json")).unwrap();
        for parameter in [
            "FROM(0)",
            "FROM(18446744073709551616)",
            "MAXENT(0)",
            "MAXENT(1025)",
            "MAXENT(-1)",
        ] {
            assert!(
                request(
                    &manager,
                    &session,
                    "DSPJOBLOG",
                    &format!("JOB({number}) {parameter}")
                )
                .is_err()
            );
        }
        let cmd = root.path().join("QSYS/DSPJOBLOG");
        let version = xattr::get(&cmd, "user.l400.cmd.schema").unwrap().unwrap();
        assert_eq!(
            version,
            crate::cmd::COMMAND_METADATA_SCHEMA_VERSION
                .to_string()
                .as_bytes()
        );
        xattr::set(&cmd, "user.l400.cmd.schema", b"86").unwrap();
        let stale =
            request(&manager, &session, "DSPJOBLOG", &format!("JOB({number})")).unwrap_err();
        assert!(
            stale
                .to_string()
                .contains("Command definition differs from current shared catalog")
        );
        assert_eq!(
            xattr::get(&cmd, "user.l400.cmd.schema").unwrap().as_deref(),
            Some(b"86".as_slice())
        );
        xattr::set(&cmd, "user.l400.cmd.schema", &version).unwrap();
        let response = request(
            &manager,
            &session,
            "DSPJOBLOG",
            &format!("JOB({number}) FROM(1) MAXENT(1)"),
        )
        .unwrap();
        assert_eq!(response.code, "CPF0000");
        assert!(response.tables[0].rows.is_empty());
        assert_eq!(
            fs::read(root.path().join(".scheduler/state.json")).unwrap(),
            state
        );
    }
    #[test]
    fn cancelled_job_log_reports_no_execution_without_creating_output_or_hiding_other_missing_logs()
    {
        let (root, manager, session) = fixture();
        let cancelled = submit(&manager, &session, "TRUE");
        manager
            .store
            .lock()
            .unwrap()
            .cancel_pending(cancelled)
            .unwrap();
        let before = fs::read(root.path().join(".scheduler/state.json")).unwrap();
        let result = request(
            &manager,
            &session,
            "DSPJOBLOG",
            &format!("JOB({cancelled})"),
        )
        .unwrap();
        assert!(
            result
                .message
                .contains("Cancelled before execution; no program output was produced")
        );
        assert_eq!(
            before,
            fs::read(root.path().join(".scheduler/state.json")).unwrap()
        );
        assert!(
            !root
                .path()
                .join(format!(".scheduler/logs/{cancelled}.log"))
                .exists()
        );
        let failed = submit(&manager, &session, "TRUE");
        {
            let mut store = manager.store.lock().unwrap();
            assert_eq!(store.claim_next().unwrap().unwrap().number, failed);
            store
                .finish(
                    failed,
                    JobResult::LaunchError("synthetic missing output".into()),
                )
                .unwrap();
        }
        assert!(request(&manager, &session, "DSPJOBLOG", &format!("JOB({failed})")).is_err());
    }

    use super::*;
    use std::time::{Duration, Instant};
    // Test-controlled native ELF, independent of host coreutils multicall dispatch.
    // Each isolated test process compiles once; all objects share the same image.
    fn portable_utility_image() -> &'static std::path::Path {
        static IMAGE: std::sync::OnceLock<tempfile::TempDir> = std::sync::OnceLock::new();
        IMAGE.get_or_init(|| {
            let dir = tempfile::tempdir().unwrap();
            let source = dir.path().join("utility.c");
            fs::write(&source, r#"
#define _POSIX_C_SOURCE 200809L
#include <errno.h>
#include <math.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
int main(int argc, char **argv) {
    const char *name = strrchr(argv[0], '/');
    name = name ? name + 1 : argv[0];
    if (!strcmp(name, "TRUE")) return 0;
    if (!strcmp(name, "FALSE")) return 1;
    if (strcmp(name, "SLEEP") || argc != 2) return 64;
    char *end = NULL;
    errno = 0;
    double seconds = strtod(argv[1], &end);
    if (errno || end == argv[1] || *end || !isfinite(seconds) || seconds < 0 || seconds > 10) return 65;
    struct timespec delay = {(time_t)seconds, (long)((seconds - (time_t)seconds) * 1000000000.0)};
    while (nanosleep(&delay, &delay) != 0) if (errno != EINTR) return 70;
    return 0;
}
"#).unwrap();
            let built = std::process::Command::new("cc")
                .args(["-std=c11", "-O2", "-Wall", "-Wextra", "-Werror"])
                .arg(&source).arg("-o").arg(dir.path().join("utility"))
                .output().expect("Native C compiler required for controlled process fixtures");
            assert!(built.status.success(), "fixture compiler failed: {}", String::from_utf8_lossy(&built.stderr));
            dir
        }).path()
    }
    pub(super) fn fixture() -> (tempfile::TempDir, Arc<Manager>, Session) {
        let root = tempfile::tempdir().unwrap();
        crate::bootstrap_l400_root(root.path()).unwrap();
        super::super::private_directory(&root.path().join(".jobs")).unwrap();
        let image = portable_utility_image().join("utility");
        for name in ["SLEEP", "TRUE", "FALSE"] {
            let path = root.path().join("QGPL").join(name);
            fs::copy(&image, &path).unwrap();
            crate::catalog_object(&path, "*PGM", Some("C"), None).unwrap();
            crate::storage::write_toolchain_manifest(
                &path,
                "c400c",
                env!("CARGO_PKG_VERSION"),
                None,
            )
            .unwrap();
        }
        super::super::filesystem::recover(root.path()).unwrap();
        let manager = Manager::open(root.path()).unwrap();
        let session = Session::create(
            root.path(),
            PeerCredentials {
                pid: std::process::id() as i32,
                uid: unsafe { libc::geteuid() },
                gid: unsafe { libc::getegid() },
            },
            None,
        )
        .unwrap();
        (root, manager, session)
    }
    pub(super) fn request(
        manager: &Manager,
        session: &Session,
        command: &str,
        arguments: &str,
    ) -> io::Result<Response> {
        manager.command(
            session,
            &Request {
                version: PROTOCOL_VERSION,
                command: command.into(),
                arguments: crate::cl::tokenize(arguments).unwrap(),
                structured: true,
            },
        )
    }
    fn submit(manager: &Manager, session: &Session, program: &str) -> u64 {
        let response = request(
            manager,
            session,
            "SBMJOB",
            &format!("CMD(CALL PGM(QGPL/{program})) JOB(TEST)"),
        )
        .unwrap();
        response
            .message
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap()
    }
    pub(super) fn state(manager: &Manager, number: u64) -> JobState {
        manager.store.lock().unwrap().snapshot().unwrap().jobs[&number].state
    }
    pub(super) fn wait(manager: &Manager, number: u64, expected: JobState) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while state(manager, number) != expected {
            assert!(
                Instant::now() < deadline,
                "expected {expected:?}, got {:?}; job={:?}; log={:?}",
                state(manager, number),
                manager.store.lock().unwrap().snapshot().unwrap().jobs[&number],
                fs::read_to_string(manager.root.join(format!(".scheduler/logs/{number}.log")))
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    pub(super) fn tick(manager: &Arc<Manager>, stop: Arc<AtomicBool>) {
        manager
            .tick(
                (
                    None,
                    None,
                    None,
                    crate::service::lifetime::fixture_lease(&manager.root).unwrap(),
                ),
                Arc::new(RwLock::new(())),
                None,
                stop,
            )
            .unwrap();
    }

    #[test]
    fn replaced_queue_or_subsystem_never_adopts_pending_job_after_restart() {
        if crate::isolated_process_test(
            "service::batch::tests::replaced_queue_or_subsystem_never_adopts_pending_job_after_restart",
        ) {
            return;
        }
        for target in ["QBATCH", "QBATCHSBS"] {
            let (root, manager, session) = fixture();
            let n = submit(&manager, &session, "TRUE");
            let saved = manager.store.lock().unwrap().snapshot().unwrap().clone();
            assert!(saved.jobs[&n].binding.is_some());
            xattr::set(
                root.path().join("QSYS").join(target),
                crate::object::L400_ID_ATTR,
                b"replacement-id",
            )
            .unwrap();
            assert!(request(&manager, &session, "SBMJOB", "CMD(CALL PGM(QGPL/TRUE))").is_err());
            assert!(request(&manager, &session, "HLDJOB", &format!("JOB({n})")).is_err());
            assert!(request(&manager, &session, "HLDJOBQ", "").is_err());
            if target == "QBATCHSBS" {
                assert!(request(&manager, &session, "STRSBS", "SBS(QBATCHSBS)").is_err());
            }
            assert_eq!(manager.store.lock().unwrap().snapshot().unwrap(), &saved);
            let history = request(&manager, &session, "WRKJOB", &format!("JOB({n})")).unwrap();
            assert_eq!(history.tables[0].rows[0][11], None);
            assert!(manager.wait_target(&session, n).is_err());
            drop(manager);
            let manager = Manager::open(root.path()).unwrap();
            assert_eq!(
                manager.store.lock().unwrap().snapshot().unwrap().jobs[&n].binding,
                saved.jobs[&n].binding
            );
            tick(&manager, Arc::new(AtomicBool::new(false)));
            wait(&manager, n, JobState::Failed);
            manager.join().unwrap();
            let store = manager.store.lock().unwrap();
            let job = &store.snapshot().unwrap().jobs[&n];
            assert!(
                matches!(&job.result, Some(JobResult::LaunchError(message)) if message.contains("identity changed"))
            );
            assert!(job.process.is_none());
            assert!(store.session_binding(n).unwrap().is_none());
        }
    }
    #[test]
    fn changed_catalog_id_cannot_grant_old_job_administration_or_call_admission() {
        let (root, manager, mut session) = fixture();
        let n = submit(&manager, &session, "TRUE");
        let b = manager.store.lock().unwrap().snapshot().unwrap().jobs[&n]
            .binding
            .clone()
            .unwrap();
        session.batch_binding = Some(b.clone());
        verify_binding(&session, &b).unwrap();
        let queue = root.path().join("QSYS/QBATCH");
        xattr::set(&queue, crate::object::L400_ID_ATTR, b"replacement-id").unwrap();
        assert!(
            super::super::call::execute(
                &mut session,
                &crate::cl::tokenize("PGM(QGPL/TRUE)").unwrap(),
                &RwLock::new(()),
                None
            )
            .is_err()
        );
        let other = Session::create(
            root.path(),
            PeerCredentials {
                pid: std::process::id() as i32,
                uid: 65534,
                gid: 65534,
            },
            None,
        )
        .unwrap();
        crate::auth::grant_object_authority(&queue, "NOBODY", crate::auth::L400Authority::All)
            .unwrap();
        assert!(request(&manager, &other, "WRKJOB", &format!("JOB({n})")).is_err());
        assert!(request(&manager, &other, "ENDJOB", &format!("JOB({n})")).is_err());
    }
    #[test]
    fn pinned_catalog_requires_current_authority_nss_and_unaliased_persistent_id() {
        let (root, manager, session) = fixture();
        let n = submit(&manager, &session, "TRUE");
        let b = manager.store.lock().unwrap().snapshot().unwrap().jobs[&n]
            .binding
            .clone()
            .unwrap();
        let mut other = Session::create(
            root.path(),
            PeerCredentials {
                pid: std::process::id() as i32,
                uid: 65534,
                gid: 65534,
            },
            None,
        )
        .unwrap();
        verify_binding(&other, &b).unwrap();
        let q = root.path().join("QSYS/QBATCH");
        crate::auth::grant_object_authority(&q, "NOBODY", crate::auth::L400Authority::Exclude)
            .unwrap();
        assert!(verify_binding(&other, &b).is_err());
        crate::auth::grant_object_authority(&q, "NOBODY", crate::auth::L400Authority::Use).unwrap();
        verify_binding(&other, &b).unwrap();
        other.context.identity.profile = "FORGED".into();
        assert!(verify_binding(&other, &b).is_err());
        fs::hard_link(&q, root.path().join("QSYS/ALIAS")).unwrap();
        assert!(verify_binding(&session, &b).is_err());
        fs::remove_file(root.path().join("QSYS/ALIAS")).unwrap();
        xattr::remove(&q, crate::object::L400_ID_ATTR).unwrap();
        assert!(verify_binding(&session, &b).is_err());
        assert_eq!(
            manager.store.lock().unwrap().snapshot().unwrap().jobs[&n]
                .binding
                .as_ref(),
            Some(&b)
        );
    }
    #[test]
    fn legacy_service_job_is_retained_but_not_adopted_from_bootstrap_names() {
        if crate::isolated_process_test(
            "service::batch::tests::legacy_service_job_is_retained_but_not_adopted_from_bootstrap_names",
        ) {
            return;
        }
        let (root, manager, session) = fixture();
        let n = submit(&manager, &session, "TRUE");
        let mut old = manager.store.lock().unwrap().snapshot().unwrap().clone();
        old.version = 3;
        old.catalog_subsystems.clear();
        old.catalog_queues.clear();
        old.jobs.get_mut(&n).unwrap().binding = None;
        drop(manager);
        crate::persistence::atomic_write(
            &root.path().join(".scheduler/state.json"),
            &serde_json::to_vec(&old).unwrap(),
            0o600,
        )
        .unwrap();
        let manager = Manager::open(root.path()).unwrap();
        assert!(
            manager.store.lock().unwrap().snapshot().unwrap().jobs[&n]
                .binding
                .is_none()
        );
        tick(&manager, Arc::new(AtomicBool::new(false)));
        wait(&manager, n, JobState::Failed);
        manager.join().unwrap();
        let store = manager.store.lock().unwrap();
        assert!(
            matches!(&store.snapshot().unwrap().jobs[&n].result, Some(JobResult::LaunchError(m)) if m.contains("Legacy job"))
        );
        assert!(store.snapshot().unwrap().jobs[&n].process.is_none());
        drop(store);
        let fresh = submit(&manager, &session, "TRUE");
        assert_eq!(fresh, n + 1);
        tick(&manager, Arc::new(AtomicBool::new(false)));
        wait(&manager, fresh, JobState::Completed);
        manager.join().unwrap();
    }

    #[test]
    fn job_description_survives_recovery_and_class_limits_are_effective() {
        if crate::isolated_process_test(
            "service::batch::tests::job_description_survives_recovery_and_class_limits_are_effective",
        ) {
            return;
        }
        let (root, m, s) = fixture();
        let definition = |c: &str, args: &str| {
            definitions::command(
                &s,
                &Request {
                    version: PROTOCOL_VERSION,
                    command: c.into(),
                    arguments: crate::cl::tokenize(args).unwrap(),
                    structured: true,
                },
            )
            .unwrap()
        };
        definition(
            "L400CRTCLS",
            "CLS(QGPL/BOUND) CPUSEC(1) MEMMB(64) TIMEOUT(1)",
        );
        definition(
            "L400CRTJOBD",
            "JOBD(QGPL/DESC) CLS(QGPL/BOUND) JOBPTY(7) CURLIB(QGPL) INLLIBL(QGPL QSYS)",
        );
        let r = request(&m, &s, "SBMJOB", "CMD(CALL PGM(QGPL/TRUE)) JOBD(QGPL/DESC)").unwrap();
        let number: u64 = r
            .message
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(
            m.store.lock().unwrap().snapshot().unwrap().jobs[&number].priority,
            7
        );
        drop(s);
        drop(m);
        let m = Manager::open(root.path()).unwrap();
        let s = Session::create(
            root.path(),
            PeerCredentials {
                pid: std::process::id() as i32,
                uid: unsafe { libc::geteuid() },
                gid: unsafe { libc::getegid() },
            },
            None,
        )
        .unwrap();
        assert_eq!(
            m.store.lock().unwrap().snapshot().unwrap().jobs[&number]
                .policy
                .as_ref()
                .unwrap()
                .cpu_seconds,
            1
        );
        tick(&m, Arc::new(AtomicBool::new(false)));
        wait(&m, number, JobState::Completed);
        m.join().unwrap();
        let p = root.path().join("QGPL/LIMITS");
        fs::copy("/usr/bin/prlimit", &p).unwrap();
        crate::catalog_object(&p, "*PGM", Some("C"), None).unwrap();
        crate::storage::write_toolchain_manifest(&p, "c400c", env!("CARGO_PKG_VERSION"), None)
            .unwrap();
        let r=request(&m,&s,"SBMJOB","CMD(CALL PGM(QGPL/LIMITS) PARM('--cpu' '--as' '--noheadings' '--output' 'RESOURCE,SOFT,HARD')) JOBD(QGPL/DESC)").unwrap();
        let n: u64 = r
            .message
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        tick(&m, Arc::new(AtomicBool::new(false)));
        wait(&m, n, JobState::Completed);
        m.join().unwrap();
        let log = fs::read_to_string(root.path().join(format!(".scheduler/logs/{n}.log"))).unwrap();
        assert!(log.contains("67108864"), "{log}");
        assert!(
            log.lines()
                .any(|l| l.split_whitespace().collect::<Vec<_>>() == ["CPU", "1", "1"]),
            "{log}"
        );
        let r = request(
            &m,
            &s,
            "SBMJOB",
            "CMD(CALL PGM(QGPL/SLEEP) PARM('2')) JOBD(QGPL/DESC)",
        )
        .unwrap();
        let n: u64 = r
            .message
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        tick(&m, Arc::new(AtomicBool::new(false)));
        wait(&m, n, JobState::Failed);
        m.join().unwrap();
    }
    #[test]
    fn authenticated_submission_rejects_identity_parameters_and_unsupported_executor() {
        let (_root, manager, session) = fixture();
        for input in [
            "CMD(WRKSYSSTS)",
            "CMD(CALL PGM(QGPL/TRUE)) HOST_EXECUTION_SECONDS(45)",
            "CMD(CALL PGM(QGPL/TRUE)) TIMEOUT(45)",
            "CMD(CALL PGM(QGPL/TRUE)) USER(ROOT)",
            "CMD(CALL PGM(QGPL/TRUE)) JOBPTY(0)",
            "CMD(CALL PGM(QGPL/TRUE)) JOBQ(MISSING)",
        ] {
            assert!(request(&manager, &session, "SBMJOB", input).is_err());
        }
        assert!(
            manager
                .store
                .lock()
                .unwrap()
                .snapshot()
                .unwrap()
                .jobs
                .is_empty()
        );
        let number = submit(&manager, &session, "TRUE");
        let store = manager.store.lock().unwrap();
        let job = &store.snapshot().unwrap().jobs[&number];
        assert_eq!(job.context.uid, session.peer.uid);
        assert_eq!(job.context.profile, session.context.identity.profile);
        assert_eq!(job.context.library_list, session.context.library_list);
    }
    #[test]
    fn denied_queue_and_submitting_qtemp_are_not_admitted() {
        let (root, manager, session) = fixture();
        let path = session.context.qtemp.join("TRUE");
        fs::copy("/bin/true", &path).unwrap();
        crate::catalog_object(&path, "*PGM", Some("C"), None).unwrap();
        crate::storage::write_toolchain_manifest(&path, "fixture", env!("CARGO_PKG_VERSION"), None)
            .unwrap();
        assert!(request(&manager, &session, "SBMJOB", "CMD(CALL PGM(QTEMP/TRUE))").is_err());
        let peer = Session::create(
            root.path(),
            PeerCredentials {
                pid: std::process::id() as i32,
                uid: 65534,
                gid: 65534,
            },
            None,
        )
        .unwrap();
        crate::auth::grant_object_authority(
            &root.path().join("QSYS/QBATCH"),
            "NOBODY",
            crate::auth::L400Authority::Exclude,
        )
        .unwrap();
        assert!(request(&manager, &peer, "SBMJOB", "CMD(CALL PGM(QGPL/TRUE))").is_err());
        assert!(
            manager
                .store
                .lock()
                .unwrap()
                .snapshot()
                .unwrap()
                .jobs
                .is_empty()
        );
    }
    #[test]
    fn qualified_job_controls_reject_stale_names_before_effect() {
        let (_root, manager, session) = fixture();
        let n = submit(&manager, &session, "TRUE");
        let job = manager.witness_job(n).unwrap();
        let qualified = format!("JOB({n:06}/{}/{})", job.context.profile, job.name);
        let wrong = format!("JOB({n:06}/{}/WRONG)", job.context.profile);
        for command in ["WRKJOB", "HLDJOB", "RLSJOB", "ENDJOB", "DSPJOBLOG"] {
            assert!(request(&manager, &session, command, &wrong).is_err());
        }
        assert_eq!(state(&manager, n), JobState::Queued);
        let view = request(&manager, &session, "WRKJOB", &qualified).unwrap();
        assert_eq!(view.tables[0].rows.len(), 1);
        request(&manager, &session, "HLDJOB", &qualified).unwrap();
        assert_eq!(state(&manager, n), JobState::Held);
        request(&manager, &session, "RLSJOB", &qualified).unwrap();
        assert_eq!(state(&manager, n), JobState::Queued);
    }
    #[test]
    fn authenticated_job_lists_distinguish_current_user_active_and_history() {
        let (_root, manager, session) = fixture();
        let own = submit(&manager, &session, "TRUE");
        let other = {
            let mut store = manager.store.lock().unwrap();
            let mut context = store.snapshot().unwrap().jobs[&own].context.clone();
            context.uid = if context.uid == 65534 { 65533 } else { 65534 };
            context.gid = context.uid;
            context.profile = "OTHER".into();
            store
                .submit("OTHER", "QBATCH", "CALL PGM(QGPL/TRUE)", context, 50)
                .unwrap()
        };
        let rows = |command, args| {
            request(&manager, &session, command, args)
                .unwrap()
                .tables
                .remove(0)
                .rows
        };
        assert_eq!(rows("WRKUSRJOB", "").len(), 1);
        assert_eq!(rows("WRKUSRJOB", "")[0][0], Some(own.to_string()));
        let named_user = format!(
            "USER({})",
            session.context.identity.profile.to_ascii_lowercase()
        );
        assert_eq!(rows("WRKUSRJOB", &named_user)[0][0], Some(own.to_string()));
        assert_eq!(rows("WRKUSRJOB", "USER(*ALL)").len(), 2);
        assert!(rows("WRKACTJOB", "").is_empty());
        {
            let mut store = manager.store.lock().unwrap();
            assert_eq!(store.claim_next().unwrap().unwrap().number, own);
        }
        assert_eq!(rows("WRKACTJOB", "")[0][0], Some(own.to_string()));
        let registered = rows("WRKSBS", "");
        let pin = registered
            .iter()
            .find(|r| r[0].as_deref() == Some("QSYS/QBATCHSBS"))
            .unwrap()[1]
            .clone()
            .unwrap();
        let user = &session.context.identity.profile;
        let args =
            format!("SBS(QSYS/QBATCHSBS) USER(*CURRENT) OBJID('{pin}') JOB({own:06}/{user}/TEST)");
        for order in [
            "*JOBNBR", "*USER", "*JOB", "*SBS", "*STATUS", "*CPU", "*STG",
        ] {
            let response = request(
                &manager,
                &session,
                "WRKACTJOB",
                &format!("{args} SEQ({order})"),
            )
            .unwrap();
            assert_eq!(response.tables[0].rows[0][0], Some(own.to_string()));
            assert!(response.message.contains(&format!("{own:06}/{user}/TEST")));
        }
        assert!(rows("WRKACTJOB", "JOB(UNRELATED)").is_empty());
        for args in [
            "SBS(QBATCHSBS) OBJID(replaced)",
            "SBS(UNKNOWN)",
            "JOB(1/U)",
            "SEQ(*PID)",
            "USER(*NONE)",
        ] {
            assert!(
                request(&manager, &session, "WRKACTJOB", args).is_err(),
                "{args}"
            );
        }
        manager
            .store
            .lock()
            .unwrap()
            .finish(own, JobResult::LaunchError("controlled".into()))
            .unwrap();
        assert!(rows("WRKACTJOB", "").is_empty());
        assert_eq!(rows("WRKUSRJOB", "")[0][0], Some(own.to_string()));
        assert_eq!(rows("WRKJOB", &format!("JOB({other})")).len(), 1);
        assert!(request(&manager, &session, "WRKUSRJOB", "USER(OTHER)").is_err());
    }

    #[test]
    fn named_user_selection_uses_current_nss_uid_without_granting_job_authority() {
        let (root, manager, session) = fixture();
        let own = submit(&manager, &session, "TRUE");
        let (profile, uid) = ["ROOT", "NOBODY"]
            .into_iter()
            .find_map(|name| {
                crate::identity::named_account(name)
                    .unwrap()
                    .filter(|(uid, _)| *uid != session.peer.uid)
                    .map(|(uid, _)| (name, uid))
            })
            .expect("Fixture requires another existing NSS account, never creates one");
        let foreign = {
            let mut store = manager.store.lock().unwrap();
            let mut context = store.snapshot().unwrap().jobs[&own].context.clone();
            context.uid = uid;
            context.profile = "HISTORICAL".into();
            store
                .submit("FOREIGN", "QBATCH", "CALL PGM(QGPL/TRUE)", context, 50)
                .unwrap()
        };
        let response =
            request(&manager, &session, "WRKUSRJOB", &format!("USER({profile})")).unwrap();
        assert_eq!(response.tables[0].rows.len(), 1);
        assert_eq!(response.tables[0].rows[0][0], Some(foreign.to_string()));
        let before = fs::read(root.path().join(".scheduler/state.json")).unwrap();
        for args in [
            "USER(*INVALID)",
            "USER(../ROOT)",
            "USER(ABSENTACCOUNTL400FIXTURE)",
            "USER(*ALL) USER(*CURRENT)",
            "USER(*ALL) PID(1)",
        ] {
            assert!(
                request(&manager, &session, "WRKUSRJOB", args).is_err(),
                "{args}"
            );
        }
        assert_eq!(
            before,
            fs::read(root.path().join(".scheduler/state.json")).unwrap()
        );
        // A stale queue identity removes foreign-job visibility even when a
        // current NSS selector resolves that UID. No foreign process is run.
        xattr::set(
            root.path().join("QSYS/QBATCH"),
            crate::object::L400_ID_ATTR,
            b"ffffffffffffffffffffffffffffffff",
        )
        .unwrap();
        assert!(
            request(&manager, &session, "WRKUSRJOB", &format!("USER({profile})"))
                .unwrap()
                .tables[0]
                .rows
                .is_empty()
        );
        assert_eq!(
            request(&manager, &session, "WRKUSRJOB", "USER(*CURRENT)")
                .unwrap()
                .tables[0]
                .rows
                .len(),
            1
        );
    }
    #[test]
    fn command_history_correlates_message_and_spool_without_private_payload_and_survives_reopen() {
        if crate::isolated_process_test(
            "service::batch::tests::command_history_correlates_message_and_spool_without_private_payload_and_survives_reopen",
        ) {
            return;
        }
        let (root, manager, mut session) = fixture();
        let number = submit(&manager, &session, "TRUE");
        let job = locked(&manager.store)
            .unwrap()
            .claim_next()
            .unwrap()
            .unwrap();
        manager
            .bind_worker(&session, &job, &RwLock::new(()), None)
            .unwrap();
        locked(&manager.store)
            .unwrap()
            .mark_started(number, ProcessIdentity::read(std::process::id()).unwrap())
            .unwrap();
        session.batch = Some(manager.clone());
        session.control = Some(Control::new(manager.store.clone(), number));
        session.messages = Some(super::super::messages::Manager::open(root.path()).unwrap());
        let queue = root.path().join("QSYS/LOGMSG");
        fs::write(&queue, []).unwrap();
        crate::context::with_context(&session.context, || {
            crate::catalog_object(&queue, "*MSGQ", Some("MSGQ"), None)
        })
        .unwrap();
        let catalog = RwLock::new(());
        let call = |session: &mut Session, command: &str, raw: &str| {
            execute_request(
                session,
                Request {
                    version: PROTOCOL_VERSION,
                    command: command.into(),
                    arguments: crate::cl::tokenize(raw).unwrap(),
                    structured: true,
                },
                &catalog,
                None,
            )
        };
        let sent = call(
            &mut session,
            "SNDPGMMSG",
            "TOMSGQ(QSYS/LOGMSG) MSGTYPE(*INFO) KEY(private-key) MSG('private message')",
        );
        assert!(sent.succeeded(), "{}", sent.message);
        let outq = root.path().join("QSYS/LOGOUT");
        fs::write(&outq, []).unwrap();
        crate::context::with_context(&session.context, || {
            crate::catalog_object(&outq, "*OUTQ", Some("OUTQ"), None)
        })
        .unwrap();
        let spool = call(
            &mut session,
            "L400SPOOL",
            "OUTQ(QSYS/LOGOUT) KEY(private-spool-key) TEXT('private spool')",
        );
        assert!(spool.succeeded(), "{}", spool.message);
        let denied = call(
            &mut session,
            "SNDPGMMSG",
            "TOMSGQ(QSYS/MISSING) MSGTYPE(*INFO) KEY(secret) MSG('secret')",
        );
        assert!(!denied.succeeded());
        let id = crate::scheduler::SessionId::try_from(session.job_id.clone()).unwrap();
        let rows = log::events(root.path(), number, &id).unwrap();
        assert_eq!(rows.len(), 6);
        assert_eq!(
            rows[1].reference,
            Some(sent.tables[0].rows[0][0].as_ref().unwrap().parse().unwrap())
        );
        assert_eq!(
            rows[3].reference,
            Some(
                spool.tables[0].rows[0][0]
                    .as_ref()
                    .unwrap()
                    .parse()
                    .unwrap()
            )
        );
        assert_eq!(rows[5].code.as_deref(), Some("CPF0001"));
        let bytes = fs::read(
            root.path()
                .join(format!(".scheduler/logs/{number}.events.json")),
        )
        .unwrap();
        assert!(
            !String::from_utf8(bytes.clone())
                .unwrap()
                .contains("private")
        );
        assert!(!String::from_utf8(bytes.clone()).unwrap().contains("secret"));
        locked(&manager.store).unwrap().interrupt(number).unwrap();
        fs::write(
            root.path().join(format!(".scheduler/logs/{number}.log")),
            "Interrupted synthetic executor",
        )
        .unwrap();
        let log = request(&manager, &session, "DSPJOBLOG", &format!("JOB({number})")).unwrap();
        assert_eq!(log.tables[0].rows.len(), 6);
        assert!(log.message.contains("SNDPGMMSG"));
        session.batch = None;
        session.control = None;
        drop(manager);
        let manager = Manager::open(root.path()).unwrap();
        assert_eq!(
            request(&manager, &session, "DSPJOBLOG", &format!("JOB({number})"))
                .unwrap()
                .tables[0]
                .rows
                .len(),
            6
        );
        assert_eq!(
            bytes,
            fs::read(
                root.path()
                    .join(format!(".scheduler/logs/{number}.events.json"))
            )
            .unwrap()
        );
    }
    #[test]
    fn history_failure_before_dispatch_prevents_effect_and_sets_recovery_barrier() {
        if crate::isolated_process_test(
            "service::batch::tests::history_failure_before_dispatch_prevents_effect_and_sets_recovery_barrier",
        ) {
            return;
        }
        let (root, manager, session) = fixture();
        let (number, effect) = effect_job(root.path(), &session, &manager);
        fs::create_dir(
            root.path()
                .join(format!(".scheduler/logs/{number}.events.json")),
        )
        .unwrap();
        tick(&manager, Arc::new(AtomicBool::new(false)));
        assert!(manager.join().is_err());
        assert_eq!(state(&manager, number), JobState::Interrupted);
        assert!(!effect.exists());
        assert!(manager.require_worker_health().is_err());
    }
    #[test]
    fn history_failure_after_native_effect_interrupts_without_replay() {
        if crate::isolated_process_test(
            "service::batch::tests::history_failure_after_native_effect_interrupts_without_replay",
        ) {
            return;
        }
        let (root, manager, session) = fixture();
        let (unused, _) = effect_job(root.path(), &session, &manager);
        locked(&manager.store)
            .unwrap()
            .cancel_pending(unused)
            .unwrap();
        let number = locked(&manager.store)
            .unwrap()
            .snapshot()
            .unwrap()
            .next_number;
        let effect = root.path().join("synthetic-history-effect.txt");
        let history = root
            .path()
            .join(format!(".scheduler/logs/{number}.events.json"));
        let script = format!(
            "echo effect >> '{}'; mv '{}' '{}.saved'; mkdir '{}'",
            effect.display(),
            history.display(),
            history.display(),
            history.display()
        );
        request(
            &manager,
            &session,
            "SBMJOB",
            &format!(
                "CMD(CALL PGM(QGPL/EFFECT) PARM('-c' {}))",
                crate::cl::quote_value(&script)
            ),
        )
        .unwrap();
        tick(&manager, Arc::new(AtomicBool::new(false)));
        assert!(manager.join().is_err());
        assert_eq!(state(&manager, number), JobState::Interrupted);
        assert_eq!(fs::read_to_string(&effect).unwrap(), "effect\n");
        fs::remove_dir(&history).unwrap();
        fs::rename(format!("{}.saved", history.display()), &history).unwrap();
        drop(manager);
        let manager = Manager::open(root.path()).unwrap();
        let log = request(&manager, &session, "DSPJOBLOG", &format!("JOB({number})")).unwrap();
        assert_eq!(log.tables[0].rows.len(), 1);
        assert!(log.tables[0].rows[0][4].is_none());
        assert_eq!(state(&manager, number), JobState::Interrupted);
        assert_eq!(fs::read_to_string(&effect).unwrap(), "effect\n");
    }
    #[test]
    fn job_spool_selection_requires_exact_session_and_current_durable_authority() {
        if crate::isolated_process_test(
            "service::batch::tests::job_spool_selection_requires_exact_session_and_current_durable_authority",
        ) {
            return;
        }
        let (root, manager, mut viewer) = fixture();
        viewer.batch = Some(manager.clone());
        let number = submit(&manager, &viewer, "TRUE");
        let pending = submit(&manager, &viewer, "TRUE");
        let job = locked(&manager.store)
            .unwrap()
            .claim_next()
            .unwrap()
            .unwrap();
        let worker = Session::create(root.path(), viewer.peer, None).unwrap();
        manager
            .bind_worker(&worker, &job, &RwLock::new(()), None)
            .unwrap();
        let path = root.path().join("QSYS/JOBOUT");
        fs::write(&path, []).unwrap();
        crate::context::with_context(&viewer.context, || {
            crate::catalog_object(&path, "*OUTQ", Some("OUTQ"), None)
        })
        .unwrap();
        let q = crate::spool::QueueRef {
            object_id: String::from_utf8(
                xattr::get(&path, crate::object::L400_ID_ATTR)
                    .unwrap()
                    .unwrap(),
            )
            .unwrap(),
            library: "QSYS".into(),
            name: "JOBOUT".into(),
        };
        {
            let mut store = crate::spool::Store::open(&root.path().join(".spool")).unwrap();
            for (index, source_job, session) in [
                (1, Some(number), worker.job_id.clone()),
                (2, Some(number), viewer.job_id.clone()),
                (3, Some(pending), viewer.job_id.clone()),
                (4, None, viewer.job_id.clone()),
            ] {
                store
                    .admit(
                        q.clone(),
                        crate::spool::Actor {
                            uid: viewer.peer.uid,
                            profile: viewer.context.identity.profile.clone(),
                            session: crate::scheduler::SessionId::try_from(session).unwrap(),
                            job: source_job,
                        },
                        &format!("test-{index}"),
                        "REPORT",
                        "private synthetic report",
                        false,
                    )
                    .unwrap();
            }
        }
        let read = |m: &super::super::spool::Manager, s: &Session, args: &str| {
            m.execute(s, "WRKSPLF", args, &RwLock::new(()), None)
        };
        let spool = super::super::spool::Manager::new(root.path());
        assert_eq!(read(&spool, &viewer, "").unwrap().tables[0].rows.len(), 4);
        let selected = read(&spool, &viewer, &format!("JOB({number})")).unwrap();
        assert_eq!(selected.tables[0].rows.len(), 1);
        assert_eq!(selected.tables[0].rows[0][0].as_deref(), Some("1"));
        assert_eq!(
            selected.tables[0].rows[0][5].as_deref(),
            Some(worker.job_id.as_str())
        );
        assert!(
            read(&spool, &viewer, &format!("JOB({pending})"))
                .unwrap()
                .tables[0]
                .rows
                .is_empty()
        );
        for raw in ["JOB(0)", "JOB(999)", "JOB(root)"] {
            assert!(read(&spool, &viewer, raw).is_err());
        }
        let mut other = Session::create(
            root.path(),
            PeerCredentials {
                uid: 65534,
                gid: 65534,
                ..viewer.peer
            },
            None,
        )
        .unwrap();
        other.batch = Some(manager.clone());
        assert!(read(&spool, &other, &format!("JOB({number})")).is_err());
        drop(spool);
        viewer.batch = None;
        other.batch = None;
        drop(manager);
        let manager = Manager::open(root.path()).unwrap();
        viewer.batch = Some(manager.clone());
        let spool = super::super::spool::Manager::new(root.path());
        assert_eq!(
            read(&spool, &viewer, &format!("JOB({number})"))
                .unwrap()
                .tables[0]
                .rows,
            selected.tables[0].rows
        );
        xattr::set(
            root.path().join("QSYS/QBATCH"),
            crate::object::L400_ID_ATTR,
            b"replaced-job-queue",
        )
        .unwrap();
        assert!(read(&spool, &viewer, &format!("JOB({number})")).is_err());
    }
    fn effect_job(root: &Path, session: &Session, manager: &Manager) -> (u64, std::path::PathBuf) {
        let program = root.join("QGPL/EFFECT");
        if !program.exists() {
            fs::copy("/bin/sh", &program).unwrap();
            crate::context::with_context(&session.context, || {
                crate::catalog_object(&program, "*PGM", Some("C"), None).unwrap();
                crate::storage::write_toolchain_manifest(
                    &program,
                    "c400c",
                    env!("CARGO_PKG_VERSION"),
                    None,
                )
                .unwrap();
            });
        }
        let effect = root.join("synthetic-effects.txt");
        let script = format!("echo effect >> '{}'", effect.display());
        let response = request(
            manager,
            session,
            "SBMJOB",
            &format!(
                "CMD(CALL PGM(QGPL/EFFECT) PARM('-c' {}))",
                crate::cl::quote_value(&script)
            ),
        )
        .unwrap();
        (
            response
                .message
                .split_whitespace()
                .nth(1)
                .unwrap()
                .parse()
                .unwrap(),
            effect,
        )
    }
    #[test]
    fn thread_creation_failure_records_no_execution_and_never_requeues() {
        if crate::isolated_process_test(
            "service::batch::tests::thread_creation_failure_records_no_execution_and_never_requeues",
        ) {
            return;
        }
        let (root, manager, session) = fixture();
        let (number, effect) = effect_job(root.path(), &session, &manager);
        let pending = submit(&manager, &session, "TRUE");
        let result = manager.tick_with_spawn(
            (
                None,
                None,
                None,
                crate::service::lifetime::fixture_lease(&manager.root).unwrap(),
            ),
            Arc::new(RwLock::new(())),
            None,
            Arc::new(AtomicBool::new(false)),
            |_work| Err(io::Error::from_raw_os_error(libc::EAGAIN)),
        );
        assert!(result.is_err());
        assert_eq!(state(&manager, number), JobState::Failed);
        assert!(manager.controls.lock().unwrap().is_empty());
        assert!(manager.workers.lock().unwrap().is_empty());
        assert!(!effect.exists());
        let store = manager.store.lock().unwrap();
        let job = &store.snapshot().unwrap().jobs[&number];
        assert!(
            matches!(&job.result, Some(JobResult::LaunchError(message)) if message.contains("thread creation failed"))
        );
        assert!(job.process.is_none());
        assert!(store.session_binding(number).unwrap().is_none());
        drop(store);
        manager.join().unwrap();
        drop(manager);
        let manager = Manager::open(root.path()).unwrap();
        assert_eq!(state(&manager, number), JobState::Failed);
        assert_eq!(state(&manager, pending), JobState::Queued);
        assert!(!effect.exists());
    }
    #[test]
    fn uncertain_binding_blocks_call_and_preserves_missing_association_on_reopen() {
        if crate::isolated_process_test(
            "service::batch::tests::uncertain_binding_blocks_call_and_preserves_missing_association_on_reopen",
        ) {
            return;
        }
        let (root, manager, session) = fixture();
        let (number, effect) = effect_job(root.path(), &session, &manager);
        let pending = submit(&manager, &session, "TRUE");
        let path = root.path().join(".scheduler/sessions.json");
        assert!(!path.exists(), "Session bindings are created lazily");
        fs::create_dir(&path).unwrap();
        tick(&manager, Arc::new(AtomicBool::new(false)));
        assert!(manager.join().is_err());
        assert!(!effect.exists());
        fs::remove_dir(&path).unwrap();
        drop(manager);
        let manager = Manager::open(root.path()).unwrap();
        assert_eq!(state(&manager, number), JobState::Interrupted);
        assert_eq!(state(&manager, pending), JobState::Queued);
        assert!(
            manager
                .store
                .lock()
                .unwrap()
                .session_binding(number)
                .unwrap()
                .is_none()
        );
        assert!(manager.store.lock().unwrap().claim_next().is_err());
        assert!(!effect.exists());
    }
    #[test]
    fn log_failure_after_effect_is_reported_and_never_replays_on_reopen() {
        if crate::isolated_process_test(
            "service::batch::tests::log_failure_after_effect_is_reported_and_never_replays_on_reopen",
        ) {
            return;
        }
        let (root, manager, session) = fixture();
        let (number, effect) = effect_job(root.path(), &session, &manager);
        let pending = submit(&manager, &session, "TRUE");
        fs::create_dir(root.path().join(format!(".scheduler/logs/{number}.log"))).unwrap();
        tick(&manager, Arc::new(AtomicBool::new(false)));
        assert!(manager.join().is_err());
        assert_eq!(fs::read_to_string(&effect).unwrap(), "effect\n");
        assert_eq!(state(&manager, number), JobState::Interrupted);
        assert!(manager.require_worker_health().is_err());
        drop(manager);
        let manager = Manager::open(root.path()).unwrap();
        assert_eq!(state(&manager, number), JobState::Interrupted);
        assert_eq!(state(&manager, pending), JobState::Queued);
        assert!(manager.store.lock().unwrap().claim_next().is_err());
        assert_eq!(fs::read_to_string(&effect).unwrap(), "effect\n");
    }
    #[test]
    fn concurrent_ticks_reserve_one_slot_before_execution_and_publish_one_worker() {
        if crate::isolated_process_test(
            "service::batch::tests::concurrent_ticks_reserve_one_slot_before_execution_and_publish_one_worker",
        ) {
            return;
        }
        let (root, manager, session) = fixture();
        let mut effect = None;
        for _ in 0..8 {
            effect = Some(effect_job(root.path(), &session, &manager).1);
        }
        manager
            .store
            .lock()
            .unwrap()
            .configure_queue(
                "QBATCH",
                JobQueue {
                    subsystem: "QBATCHSBS".into(),
                    held: false,
                    max_active: 1,
                },
            )
            .unwrap();
        let start = Arc::new(std::sync::Barrier::new(8));
        let gate = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
        std::thread::scope(|scope| {
            let mut ticks = Vec::new();
            for _ in 0..8 {
                let owner = manager.clone();
                let start = start.clone();
                let gate = gate.clone();
                ticks.push(scope.spawn(move || {
                    start.wait();
                    owner
                        .tick_with_spawn(
                            (
                                None,
                                None,
                                None,
                                crate::service::lifetime::fixture_lease(&owner.root).unwrap(),
                            ),
                            Arc::new(RwLock::new(())),
                            None,
                            Arc::new(AtomicBool::new(false)),
                            move |work| {
                                std::thread::Builder::new().spawn(move || {
                                    let (lock, ready) = &*gate;
                                    let mut released = lock.lock().unwrap();
                                    while !*released {
                                        released = ready.wait(released).unwrap();
                                    }
                                    drop(released);
                                    work();
                                })
                            },
                        )
                        .unwrap();
                }));
            }
            for tick in ticks {
                tick.join().unwrap();
            }
        });
        let store = manager.store.lock().unwrap();
        assert_eq!(
            store
                .snapshot()
                .unwrap()
                .jobs
                .values()
                .filter(|job| job.state == JobState::Starting)
                .count(),
            1
        );
        assert_eq!(
            store
                .snapshot()
                .unwrap()
                .jobs
                .values()
                .filter(|job| job.state == JobState::Queued)
                .count(),
            7
        );
        drop(store);
        assert_eq!(manager.workers.lock().unwrap().len(), 1);
        assert!(!effect.as_ref().unwrap().exists());
        *gate.0.lock().unwrap() = true;
        gate.1.notify_all();
        manager.join().unwrap();
        assert_eq!(fs::read_to_string(effect.unwrap()).unwrap(), "effect\n");
        let store = manager.store.lock().unwrap();
        assert_eq!(
            store
                .snapshot()
                .unwrap()
                .jobs
                .values()
                .filter(|job| job.state == JobState::Completed)
                .count(),
            1
        );
        assert_eq!(
            store
                .snapshot()
                .unwrap()
                .jobs
                .values()
                .filter(|job| job.state == JobState::Queued)
                .count(),
            7
        );
    }
    #[test]
    fn shutdown_classifies_unsettled_admission_and_preserves_recovery_barrier() {
        let (root, manager, session) = fixture();
        let uncertain = submit(&manager, &session, "TRUE");
        let pending = submit(&manager, &session, "TRUE");
        assert_eq!(
            manager
                .store
                .lock()
                .unwrap()
                .claim_next()
                .unwrap()
                .unwrap()
                .number,
            uncertain
        );
        assert!(manager.join().is_err());
        assert_eq!(state(&manager, uncertain), JobState::Interrupted);
        assert_eq!(state(&manager, pending), JobState::Queued);
        assert!(manager.require_worker_health().is_err());
        assert!(manager.join().is_err());
        drop(manager);
        let manager = Manager::open(root.path()).unwrap();
        assert_eq!(state(&manager, uncertain), JobState::Interrupted);
        assert_eq!(state(&manager, pending), JobState::Queued);
        assert!(manager.store.lock().unwrap().claim_next().is_err());
        let before = fs::read(root.path().join(".scheduler/state.json")).unwrap();
        assert!(request(&manager, &session, "RCVJOB", &format!("JOB({uncertain})")).is_err());
        assert_eq!(
            fs::read(root.path().join(".scheduler/state.json")).unwrap(),
            before
        );
    }
    #[test]
    fn uncertain_worker_finalization_surfaces_at_join_and_recovers_without_reexecution() {
        if crate::isolated_process_test(
            "service::batch::tests::uncertain_worker_finalization_surfaces_at_join_and_recovers_without_reexecution",
        ) {
            return;
        }
        let (root, manager, session) = fixture();
        let response = request(
            &manager,
            &session,
            "SBMJOB",
            "CMD(CALL PGM(QGPL/SLEEP) PARM('5'))",
        )
        .unwrap();
        let number = response
            .message
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse::<u64>()
            .unwrap();
        let pending = submit(&manager, &session, "TRUE");
        let stop = Arc::new(AtomicBool::new(false));
        tick(&manager, stop.clone());
        wait(&manager, number, JobState::Running);
        let process = manager.store.lock().unwrap().snapshot().unwrap().jobs[&number]
            .process
            .clone()
            .unwrap();
        let path = root.path().join(".scheduler/state.json");
        let saved = root.path().join(".scheduler/saved-state.json");
        fs::rename(&path, &saved).unwrap();
        fs::create_dir(&path).unwrap();
        stop.store(true, Ordering::Release);
        assert!(manager.join().is_err());
        assert!(manager.require_worker_health().is_err());
        assert!(!process.is_current().unwrap());
        assert!(manager.store.lock().unwrap().snapshot().is_err());
        fs::remove_dir(&path).unwrap();
        fs::rename(&saved, &path).unwrap();
        drop(manager);
        let manager = Manager::open(root.path()).unwrap();
        let store = manager.store.lock().unwrap();
        assert_eq!(
            store.snapshot().unwrap().jobs[&number].state,
            JobState::Interrupted
        );
        assert_eq!(
            store.snapshot().unwrap().jobs[&number].process.as_ref(),
            Some(&process)
        );
        assert_eq!(
            store.snapshot().unwrap().jobs[&pending].state,
            JobState::Queued
        );
        drop(store);
        assert!(manager.store.lock().unwrap().claim_next().is_err());
        assert_eq!(state(&manager, number), JobState::Interrupted);
    }
    #[test]
    fn worker_panic_stops_dispatch_instead_of_silently_dropping_failure() {
        let (_root, manager, session) = fixture();
        let number = submit(&manager, &session, "TRUE");
        let worker = std::thread::spawn(|| panic!("controlled worker failure"));
        while !worker.is_finished() {
            std::thread::yield_now();
        }
        manager.workers.lock().unwrap().push(worker);
        let result = manager.tick(
            (None, None, None, session.lifetime.clone()),
            Arc::new(RwLock::new(())),
            None,
            Arc::new(AtomicBool::new(false)),
        );
        assert!(result.unwrap_err().to_string().contains("panicked"));
        assert_eq!(state(&manager, number), JobState::Queued);
        assert!(
            manager
                .tick(
                    (None, None, None, session.lifetime.clone()),
                    Arc::new(RwLock::new(())),
                    None,
                    Arc::new(AtomicBool::new(false))
                )
                .is_err()
        );
        assert_eq!(state(&manager, number), JobState::Queued);
        assert!(manager.join().is_err());
    }
    #[test]
    fn held_queue_keeps_jobs_persistent_and_subsystem_stop_prevents_execution() {
        if crate::isolated_process_test(
            "service::batch::tests::held_queue_keeps_jobs_persistent_and_subsystem_stop_prevents_execution",
        ) {
            return;
        }
        let (root, manager, session) = fixture();
        request(&manager, &session, "HLDJOBQ", "").unwrap();
        let number = submit(&manager, &session, "TRUE");
        assert!(
            request(
                &manager,
                &session,
                "ENDJOB",
                &format!("JOB({number}) OPTION(*INVALID)")
            )
            .is_err()
        );
        tick(&manager, Arc::new(AtomicBool::new(false)));
        assert_eq!(state(&manager, number), JobState::Queued);
        drop(manager);
        let manager = Manager::open(root.path()).unwrap();
        assert_eq!(state(&manager, number), JobState::Queued);
        request(&manager, &session, "RLSJOBQ", "").unwrap();
        request(&manager, &session, "ENDSBS", "SBS(QBATCHSBS)").unwrap();
        tick(&manager, Arc::new(AtomicBool::new(false)));
        assert_eq!(state(&manager, number), JobState::Queued);
        request(&manager, &session, "STRSBS", "SBS(QBATCHSBS)").unwrap();
        tick(&manager, Arc::new(AtomicBool::new(false)));
        wait(&manager, number, JobState::Completed);
        manager.join().unwrap();
    }
    #[test]
    fn real_executor_preserves_result_log_and_retains_independent_qtemp() {
        if crate::isolated_process_test(
            "service::batch::tests::real_executor_preserves_result_log_and_retains_independent_qtemp",
        ) {
            return;
        }
        let (root, manager, session) = fixture();
        let jobs = root.path().join(".jobs");
        let qtemp_identity = |path: &Path| {
            let metadata = fs::symlink_metadata(path).unwrap();
            assert!(metadata.is_dir());
            (metadata.dev(), metadata.ino())
        };
        let worker_qtemp = |manager: &Manager, number| {
            let store = manager.store.lock().unwrap();
            let binding = store.session_binding(number).unwrap().unwrap();
            qtemp_identity(&jobs.join(binding.session.as_str()).join("QTEMP"))
        };
        let submitter = qtemp_identity(&session.context.qtemp);
        let first = submit(&manager, &session, "TRUE");
        tick(&manager, Arc::new(AtomicBool::new(false)));
        wait(&manager, first, JobState::Completed);
        manager.join().unwrap();
        // RetainOnly preserves each worker's namespace after its process exits.
        assert_eq!(fs::read_dir(&jobs).unwrap().count(), 2);
        let completed = worker_qtemp(&manager, first);
        assert_ne!(completed, submitter);
        assert!(
            fs::read_to_string(root.path().join(format!(".scheduler/logs/{first}.log")))
                .unwrap()
                .contains("CPF0000")
        );
        drop(manager);
        let manager = Manager::open(root.path()).unwrap();
        assert_eq!(state(&manager, first), JobState::Completed);
        let number = submit(&manager, &session, "FALSE");
        tick(&manager, Arc::new(AtomicBool::new(false)));
        wait(&manager, number, JobState::Failed);
        manager.join().unwrap();
        assert_eq!(
            manager.store.lock().unwrap().snapshot().unwrap().jobs[&number].result,
            Some(JobResult::Exit(1))
        );
        assert_eq!(fs::read_dir(&jobs).unwrap().count(), 3);
        assert_eq!(qtemp_identity(&session.context.qtemp), submitter);
        assert_eq!(worker_qtemp(&manager, first), completed);
        let failed = worker_qtemp(&manager, number);
        assert_ne!(failed, submitter);
        assert_ne!(failed, completed);
    }
    #[test]
    fn native_hold_release_and_immediate_end_have_observed_effects() {
        let (_root, manager, session) = fixture();
        let response = request(
            &manager,
            &session,
            "SBMJOB",
            "CMD(CALL PGM(QGPL/SLEEP) PARM('5'))",
        )
        .unwrap();
        let number: u64 = response
            .message
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        tick(&manager, stop.clone());
        wait(&manager, number, JobState::Running);
        request(&manager, &session, "HLDJOB", &format!("JOB({number})")).unwrap();
        assert_eq!(state(&manager, number), JobState::RunningHeld);
        std::thread::sleep(Duration::from_millis(20));
        assert_eq!(state(&manager, number), JobState::RunningHeld);
        request(&manager, &session, "RLSJOB", &format!("JOB({number})")).unwrap();
        assert_eq!(state(&manager, number), JobState::Running);
        request(
            &manager,
            &session,
            "ENDJOB",
            &format!("JOB({number}) OPTION(*IMMED)"),
        )
        .unwrap();
        wait(&manager, number, JobState::Ended);
        manager.join().unwrap();
        assert_eq!(
            manager.store.lock().unwrap().snapshot().unwrap().jobs[&number].result,
            Some(JobResult::Signal(libc::SIGKILL))
        );
    }
    #[test]
    fn shutdown_interrupts_owned_worker_without_resubmission() {
        if crate::isolated_process_test(
            "service::batch::tests::shutdown_interrupts_owned_worker_without_resubmission",
        ) {
            return;
        }
        let (root, manager, session) = fixture();
        let response = request(
            &manager,
            &session,
            "SBMJOB",
            "CMD(CALL PGM(QGPL/SLEEP) PARM('5'))",
        )
        .unwrap();
        let number: u64 = response
            .message
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        tick(&manager, stop.clone());
        wait(&manager, number, JobState::Running);
        stop.store(true, Ordering::Release);
        manager.join().unwrap();
        assert_eq!(state(&manager, number), JobState::Interrupted);
        drop(manager);
        let manager = Manager::open(root.path()).unwrap();
        assert_eq!(state(&manager, number), JobState::Interrupted);
        assert!(manager.store.lock().unwrap().claim_next().is_err());
        assert!(request(&manager, &session, "RCVJOB", &format!("JOB({number})")).is_err());
        request(
            &manager,
            &session,
            "RCVJOB",
            &format!("JOB({number}) CONFIRM(*YES)"),
        )
        .unwrap();
        assert!(
            manager
                .store
                .lock()
                .unwrap()
                .claim_next()
                .unwrap()
                .is_none()
        );
    }
    #[test]
    fn queue_authority_is_checked_again_after_durable_admission() {
        let (root, manager, session) = fixture();
        let number = submit(&manager, &session, "TRUE");
        // Removing the queue after admission must prevent launch, without requeue.
        crate::delete_object(&root.path().join("QSYS/QBATCH")).unwrap();
        tick(&manager, Arc::new(AtomicBool::new(false)));
        wait(&manager, number, JobState::Failed);
        manager.join().unwrap();
        let store = manager.store.lock().unwrap();
        assert!(store.snapshot().unwrap().jobs[&number].process.is_none());
        assert!(store.session_binding(number).unwrap().is_none());
    }
    #[test]
    fn another_uid_cannot_inspect_control_or_read_an_owned_job_log() {
        let (root, manager, session) = fixture();
        let number = submit(&manager, &session, "TRUE");
        let peer = Session::create(
            root.path(),
            PeerCredentials {
                pid: std::process::id() as i32,
                uid: 65534,
                gid: 65534,
            },
            None,
        )
        .unwrap();
        for command in ["WRKJOB", "HLDJOB", "ENDJOB", "DSPJOBLOG"] {
            assert!(request(&manager, &peer, command, &format!("JOB({number})")).is_err());
        }
        assert_eq!(state(&manager, number), JobState::Queued);
        tick(&manager, Arc::new(AtomicBool::new(false)));
        wait(&manager, number, JobState::Completed);
        manager.join().unwrap();
        assert!(request(&manager, &peer, "DSPJOBLOG", &format!("JOB({number})")).is_err());
        assert!(request(&manager, &peer, "WRKJOB", &format!("JOB({number})")).is_err());
        assert!(
            manager
                .store
                .lock()
                .unwrap()
                .session_binding(number)
                .unwrap()
                .is_some()
        );
        assert!(
            request(&manager, &session, "DSPJOBLOG", &format!("JOB({number})"))
                .unwrap()
                .message
                .contains("CPF0000")
        );
    }
    #[test]
    fn completed_jobs_keep_unique_worker_sessions_and_do_not_bind_submitter() {
        if crate::isolated_process_test(
            "service::batch::tests::completed_jobs_keep_unique_worker_sessions_and_do_not_bind_submitter",
        ) {
            return;
        }
        let (root, manager, session) = fixture();
        let first = submit(&manager, &session, "TRUE");
        let second = submit(&manager, &session, "TRUE");
        let stop = Arc::new(AtomicBool::new(false));
        tick(&manager, stop.clone());
        wait(&manager, first, JobState::Completed);
        tick(&manager, stop);
        wait(&manager, second, JobState::Completed);
        manager.join().unwrap();
        let first_id = manager
            .store
            .lock()
            .unwrap()
            .session_binding(first)
            .unwrap()
            .unwrap()
            .session
            .clone();
        let second_id = manager
            .store
            .lock()
            .unwrap()
            .session_binding(second)
            .unwrap()
            .unwrap()
            .session
            .clone();
        assert_ne!(first_id, second_id);
        assert_ne!(first_id.as_str(), session.job_id);
        let response = request(&manager, &session, "WRKJOB", &format!("JOB({first})")).unwrap();
        assert_eq!(
            response.tables[0].rows[0][11].as_deref(),
            Some(first_id.as_str())
        );
        drop(manager);
        let manager = Manager::open(root.path()).unwrap();
        assert_eq!(
            manager
                .store
                .lock()
                .unwrap()
                .session_binding(first)
                .unwrap()
                .unwrap()
                .session,
            first_id
        );
        assert_eq!(state(&manager, first), JobState::Completed);
    }
    #[test]
    fn changed_authenticated_identity_cannot_inspect_session_association() {
        let (_root, manager, mut session) = fixture();
        let number = submit(&manager, &session, "TRUE");
        tick(&manager, Arc::new(AtomicBool::new(false)));
        wait(&manager, number, JobState::Completed);
        manager.join().unwrap();
        session.context.identity.profile = "FORGED".into();
        assert!(request(&manager, &session, "WRKJOB", &format!("JOB({number})")).is_err());
    }
    #[test]
    fn catalog_contention_worker_association_waits_for_transient_writer_before_binding() {
        let (_root, manager, session) = fixture();
        let number = submit(&manager, &session, "TRUE");
        let job = manager.store.lock().unwrap().claim_next().unwrap().unwrap();
        let catalog = Arc::new(RwLock::new(()));
        let holder = super::super::catalog_contention_tests::hold_writer(
            catalog.clone(),
            Duration::from_millis(30),
        );
        let result = manager.bind_worker(&session, &job, &catalog, None);
        holder.join().unwrap();
        assert!(result.is_ok(), "{result:?}");
        assert!(
            manager
                .store
                .lock()
                .unwrap()
                .session_binding(number)
                .unwrap()
                .is_some()
        );
    }
    #[test]
    fn catalog_contention_worker_rechecks_binding_after_wait_and_parent_deadline_wins() {
        let (root, manager, session) = fixture();
        let number = submit(&manager, &session, "TRUE");
        let job = manager.store.lock().unwrap().claim_next().unwrap().unwrap();
        let catalog = Arc::new(RwLock::new(()));
        let copy = catalog.clone();
        let path = root.path().join("QSYS/QBATCH");
        let prior = xattr::get(&path, crate::object::L400_ID_ATTR)
            .unwrap()
            .unwrap();
        let changed = path.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let holder = std::thread::spawn(move || {
            let _write = copy.write().unwrap();
            tx.send(()).unwrap();
            std::thread::sleep(Duration::from_millis(20));
            xattr::set(
                &changed,
                crate::object::L400_ID_ATTR,
                b"replaced-while-waiting",
            )
            .unwrap();
        });
        rx.recv().unwrap();
        assert!(manager.bind_worker(&session, &job, &catalog, None).is_err());
        holder.join().unwrap();
        assert!(
            manager
                .store
                .lock()
                .unwrap()
                .session_binding(number)
                .unwrap()
                .is_none()
        );
        {
            let _write = catalog.write().unwrap();
            xattr::set(&path, crate::object::L400_ID_ATTR, &prior).unwrap();
        }
        assert!(
            crate::cancellation::deadline(Duration::ZERO, || manager
                .bind_worker(&session, &job, &catalog, None))
            .is_err()
        );
        assert!(
            manager
                .store
                .lock()
                .unwrap()
                .session_binding(number)
                .unwrap()
                .is_none()
        );
    }
    #[test]
    fn catalog_contention_worker_association_and_native_call_share_one_class_budget() {
        let (root, manager, session) = fixture();
        definitions::command(
            &session,
            &Request {
                version: PROTOCOL_VERSION,
                command: "L400CRTCLS".into(),
                arguments: crate::cl::tokenize("CLS(QGPL/ONESEC) CPUSEC(3) MEMMB(64) TIMEOUT(1)")
                    .unwrap(),
                structured: true,
            },
        )
        .unwrap();
        definitions::command(
            &session,
            &Request {
                version: PROTOCOL_VERSION,
                command: "L400CRTJOBD".into(),
                arguments: crate::cl::tokenize(
                    "JOBD(QGPL/ONEDESC) CLS(QGPL/ONESEC) CURLIB(QGPL) INLLIBL(QGPL QSYS)",
                )
                .unwrap(),
                structured: true,
            },
        )
        .unwrap();
        let number = request(
            &manager,
            &session,
            "SBMJOB",
            "CMD(CALL PGM(QGPL/SLEEP) PARM(0.8)) JOBD(QGPL/ONEDESC)",
        )
        .unwrap()
        .message
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse::<u64>()
        .unwrap();
        let catalog = Arc::new(RwLock::new(()));
        let copy = catalog.clone();
        let mut holder = None;
        manager
            .tick_with_spawn(
                (
                    None,
                    None,
                    None,
                    crate::service::lifetime::fixture_lease(&manager.root).unwrap(),
                ),
                catalog,
                None,
                Arc::new(AtomicBool::new(false)),
                |work| {
                    holder = Some(super::super::catalog_contention_tests::hold_writer(
                        copy,
                        Duration::from_millis(300),
                    ));
                    std::thread::Builder::new().spawn(work)
                },
            )
            .unwrap();
        holder.unwrap().join().unwrap();
        wait(&manager, number, JobState::Failed);
        manager.join().unwrap();
        let log =
            fs::read_to_string(root.path().join(format!(".scheduler/logs/{number}.log"))).unwrap();
        assert!(log.contains("elapsed execution deadline exceeded"), "{log}");
        assert_eq!(
            manager.store.lock().unwrap().snapshot().unwrap().jobs[&number]
                .policy
                .as_ref()
                .unwrap()
                .elapsed_seconds,
            1
        );
    }
    #[test]
    fn catalog_conflict_or_forged_worker_does_not_commit_association() {
        let (_root, manager, mut session) = fixture();
        let number = submit(&manager, &session, "TRUE");
        let job = manager.store.lock().unwrap().claim_next().unwrap().unwrap();
        let catalog = RwLock::new(());
        {
            let _write = catalog.write().unwrap();
            assert!(
                crate::cancellation::deadline(Duration::ZERO, || manager
                    .bind_worker(&session, &job, &catalog, None))
                .is_err()
            );
        }
        assert!(
            manager
                .store
                .lock()
                .unwrap()
                .session_binding(number)
                .unwrap()
                .is_none()
        );
        session.context.current_library = "QSYS".into();
        assert!(manager.bind_worker(&session, &job, &catalog, None).is_err());
        assert!(
            manager
                .store
                .lock()
                .unwrap()
                .session_binding(number)
                .unwrap()
                .is_none()
        );
    }
    #[test]
    fn retired_wait_observation_survives_reopen_and_reauthorizes_without_payload() {
        if crate::isolated_process_test(
            "service::batch::tests::retired_wait_observation_survives_reopen_and_reauthorizes_without_payload",
        ) {
            return;
        }
        let (root, manager, mut caller) = fixture();
        caller.batch = Some(manager.clone());
        let path = root.path().join("QSYS/WAITMSG");
        fs::write(&path, []).unwrap();
        let grant = |authority| {
            crate::context::with_context(&caller.context, || {
                crate::auth::set_object_authorities(
                    &path,
                    &[
                        (caller.context.identity.profile.clone(), authority),
                        ("*PUBLIC".into(), crate::auth::L400Authority::Exclude),
                    ]
                    .into(),
                )
                .unwrap();
            })
        };
        crate::context::with_context(&caller.context, || {
            crate::catalog_object(&path, "*MSGQ", Some("MSGQ"), None).unwrap();
            xattr::set(&path, crate::object::L400_OWNER_ATTR, b"DAEMON").unwrap();
            xattr::set(&path, crate::object::L400_OWNER_UID_ATTR, b"1").unwrap();
        });
        grant(crate::auth::L400Authority::All);
        let messages = super::super::messages::Manager::open(root.path()).unwrap();
        let number = submit(&manager, &caller, "TRUE");
        let job = manager.store.lock().unwrap().claim_next().unwrap().unwrap();
        let owner = manager.clone();
        let message_owner = messages.clone();
        let peer = caller.peer;
        let worker_root = root.path().to_owned();
        let catalog = Arc::new(RwLock::new(()));
        let worker_catalog = catalog.clone();
        let worker = std::thread::spawn(move || {
            let mut session = Session::create(&worker_root, peer, None).unwrap();
            session.control = Some(Control::new(owner.store.clone(), number));
            {
                let mut store = owner.store.lock().unwrap();
                store
                    .bind_session(
                        number,
                        crate::scheduler::SessionId::try_from(session.job_id.clone()).unwrap(),
                        &job.context,
                    )
                    .unwrap();
                store
                    .mark_started(number, ProcessIdentity::read(std::process::id()).unwrap())
                    .unwrap();
            }
            let sent = message_owner.execute(&session, "SNDPGMMSG", "TOMSGQ(QSYS/WAITMSG) MSGTYPE(*INQ) KEY(retired-wait) MSG('synthetic private wait')", &worker_catalog, None).unwrap();
            let key = sent.tables[0].rows[0][0].clone().unwrap();
            let reply = message_owner
                .execute(
                    &session,
                    "L400WAITMSG",
                    &format!("MSGQ(QSYS/WAITMSG) MSGKEY({key}) WAIT(1)"),
                    &worker_catalog,
                    None,
                )
                .unwrap();
            assert_eq!(reply.tables[0].rows[0][1].as_deref(), Some("TIMEOUT"));
            key
        });
        let key = worker.join().unwrap();
        let query = format!("JOB({number})");
        let before = messages
            .execute(&caller, "L400DSPWAIT", &query, &catalog, None)
            .unwrap();
        assert_eq!(
            super::super::JobWaitView::decode(&before, number)
                .unwrap()
                .state,
            "TIMEOUT"
        );
        for (command, fields) in [
            (
                "SNDRPY",
                format!(
                    "MSGQ(QSYS/WAITMSG) MSGKEY({key}) KEY(retired-reply) RPY('synthetic private response')"
                ),
            ),
            (
                "L400ACKMSG",
                format!("MSGQ(QSYS/WAITMSG) MSGKEY({key}) KEY(retired-ack)"),
            ),
            (
                "L400DLTMSG",
                format!("MSGQ(QSYS/WAITMSG) MSGKEY({key}) KEY(retired-delete)"),
            ),
        ] {
            messages
                .execute(&caller, command, &fields, &catalog, None)
                .unwrap();
        }
        let bytes = fs::read(root.path().join(".messages/waits.json")).unwrap();
        assert!(
            String::from_utf8(bytes.clone())
                .unwrap()
                .contains("Timeout")
        );
        drop(messages);
        let messages = super::super::messages::Manager::open(root.path()).unwrap();
        let result = messages
            .execute(&caller, "L400DSPWAIT", &query, &catalog, None)
            .unwrap();
        let view = super::super::JobWaitView::decode(&result, number).unwrap();
        assert_eq!(view.state, "HISTORY_REMOVED");
        assert!(!view.active);
        assert_eq!(view.message, Some(key.parse().unwrap()));
        assert!(!result.message.contains("synthetic private"));
        grant(crate::auth::L400Authority::Exclude);
        assert!(
            messages
                .execute(&caller, "L400DSPWAIT", &query, &catalog, None)
                .is_err()
        );
        grant(crate::auth::L400Authority::All);
        assert_eq!(
            serde_json::to_value(
                messages
                    .execute(&caller, "L400DSPWAIT", &query, &catalog, None)
                    .unwrap()
                    .tables
            )
            .unwrap(),
            serde_json::to_value(result.tables).unwrap()
        );
        assert_eq!(
            fs::read(root.path().join(".messages/waits.json")).unwrap(),
            bytes
        );
    }
    #[test]
    fn actual_wait_query_isolated_and_revocation_aborts_without_resend() {
        if crate::isolated_process_test(
            "service::batch::tests::actual_wait_query_isolated_and_revocation_aborts_without_resend",
        ) {
            return;
        }
        let (root, manager, mut caller) = fixture();
        caller.batch = Some(manager.clone());
        let path = root.path().join("QSYS/WAITMSG");
        fs::write(&path, []).unwrap();
        crate::context::with_context(&caller.context, || {
            crate::catalog_object(&path, "*MSGQ", Some("MSGQ"), None).unwrap();
            xattr::set(&path, crate::object::L400_OWNER_ATTR, b"DAEMON").unwrap();
            xattr::set(&path, crate::object::L400_OWNER_UID_ATTR, b"1").unwrap();
            crate::auth::set_object_authorities(
                &path,
                &[
                    (
                        caller.context.identity.profile.clone(),
                        crate::auth::L400Authority::All,
                    ),
                    ("*PUBLIC".into(), crate::auth::L400Authority::Exclude),
                ]
                .into(),
            )
            .unwrap();
        });
        let messages = super::super::messages::Manager::open(root.path()).unwrap();
        let number = submit(&manager, &caller, "TRUE");
        let job = manager.store.lock().unwrap().claim_next().unwrap().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let owner = manager.clone();
        let message_owner = messages.clone();
        let peer = caller.peer;
        let worker_root = root.path().to_owned();
        let catalog = Arc::new(RwLock::new(()));
        let worker_catalog = catalog.clone();
        let worker = std::thread::spawn(move || {
            let mut session = Session::create(&worker_root, peer, None).unwrap();
            session.control = Some(Control::new(owner.store.clone(), number));
            {
                let mut store = owner.store.lock().unwrap();
                store
                    .bind_session(
                        number,
                        crate::scheduler::SessionId::try_from(session.job_id.clone()).unwrap(),
                        &job.context,
                    )
                    .unwrap();
                store
                    .mark_started(number, ProcessIdentity::read(std::process::id()).unwrap())
                    .unwrap();
            }
            let sent = message_owner
                .execute(
                    &session,
                    "SNDPGMMSG",
                    "TOMSGQ(QSYS/WAITMSG) MSGTYPE(*INQ) KEY(unit-wait) MSG('secret unit body')",
                    &worker_catalog,
                    None,
                )
                .unwrap();
            let key = sent.tables[0].rows[0][0].as_deref().unwrap();
            tx.send(()).unwrap();
            message_owner.execute(
                &session,
                "L400WAITMSG",
                &format!("MSGQ(QSYS/WAITMSG) MSGKEY({key}) WAIT(2)"),
                &worker_catalog,
                None,
            )
        });
        rx.recv_timeout(Duration::from_secs(2)).unwrap();
        let deadline = Instant::now() + Duration::from_secs(1);
        loop {
            let r = messages
                .execute(
                    &caller,
                    "L400DSPWAIT",
                    &format!("JOB({number})"),
                    &catalog,
                    None,
                )
                .unwrap();
            if super::super::JobWaitView::decode(&r, number)
                .unwrap()
                .active
            {
                assert!(!r.message.contains("secret unit body"));
                break;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
        }
        let mut other = Session::create(
            root.path(),
            PeerCredentials {
                uid: 65534,
                gid: 65534,
                ..peer
            },
            None,
        )
        .unwrap();
        other.batch = Some(manager.clone());
        assert!(
            messages
                .execute(
                    &other,
                    "L400DSPWAIT",
                    &format!("JOB({number})"),
                    &catalog,
                    None
                )
                .is_err()
        );
        crate::context::with_context(&caller.context, || {
            crate::auth::set_object_authorities(
                &path,
                &[
                    (
                        caller.context.identity.profile.clone(),
                        crate::auth::L400Authority::Exclude,
                    ),
                    ("*PUBLIC".into(), crate::auth::L400Authority::Exclude),
                ]
                .into(),
            )
            .unwrap()
        });
        assert!(
            messages
                .execute(
                    &caller,
                    "L400DSPWAIT",
                    &format!("JOB({number})"),
                    &catalog,
                    None
                )
                .is_err()
        );
        assert!(worker.join().unwrap().is_err());
        crate::context::with_context(&caller.context, || {
            crate::auth::set_object_authorities(
                &path,
                &[
                    (
                        caller.context.identity.profile.clone(),
                        crate::auth::L400Authority::All,
                    ),
                    ("*PUBLIC".into(), crate::auth::L400Authority::Exclude),
                ]
                .into(),
            )
            .unwrap()
        });
        let bytes = fs::read(root.path().join(".messages/waits.json")).unwrap();
        let r = messages
            .execute(
                &caller,
                "L400DSPWAIT",
                &format!("JOB({number})"),
                &catalog,
                None,
            )
            .unwrap();
        let view = super::super::JobWaitView::decode(&r, number).unwrap();
        assert!(!view.active);
        assert_eq!(view.state, "ABORTED");
        assert_eq!(
            fs::read(root.path().join(".messages/waits.json")).unwrap(),
            bytes
        );
        // Valid JSON alone cannot claim delivery absent an immutable inquiry reply.
        let mut forged: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        forged["attempts"][0]["state"] = "Answered".into();
        let forged_bytes = serde_json::to_vec(&forged).unwrap();
        fs::write(root.path().join(".messages/waits.json"), &forged_bytes).unwrap();
        drop(messages);
        let messages = super::super::messages::Manager::open(root.path()).unwrap();
        assert!(
            messages
                .execute(
                    &caller,
                    "L400DSPWAIT",
                    &format!("JOB({number})"),
                    &catalog,
                    None
                )
                .is_err()
        );
        assert_eq!(
            fs::read(root.path().join(".messages/waits.json")).unwrap(),
            forged_bytes
        );
    }
    #[test]
    fn pending_job_has_no_effective_wait_and_identity_parameters_are_rejected() {
        if crate::isolated_process_test(
            "service::batch::tests::pending_job_has_no_effective_wait_and_identity_parameters_are_rejected",
        ) {
            return;
        }
        let (root, manager, mut caller) = fixture();
        caller.batch = Some(manager.clone());
        let n = submit(&manager, &caller, "TRUE");
        let messages = super::super::messages::Manager::open(root.path()).unwrap();
        let catalog = RwLock::new(());
        let r = messages
            .execute(&caller, "L400DSPWAIT", &format!("JOB({n})"), &catalog, None)
            .unwrap();
        let v = super::super::JobWaitView::decode(&r, n).unwrap();
        assert_eq!(v.state, "NO_WAIT");
        assert!(v.session.is_none());
        assert!(!root.path().join(".messages/waits.json").exists());
        for arg in [
            format!("JOB({n}) USER(ROOT)"),
            "JOB(0)".into(),
            format!("JOB({n}) JOB({n})"),
        ] {
            assert!(
                messages
                    .execute(&caller, "L400DSPWAIT", &arg, &catalog, None)
                    .is_err()
            );
        }
    }
    #[test]
    fn native_system_status_counts_starting_observations_and_hides_replaced_binding_without_effects()
     {
        let (root, manager, session) = fixture();
        submit(&manager, &session, "TRUE");
        assert_eq!(manager.stored_status(&session).unwrap().0["Queued"], 1);
        manager.store.lock().unwrap().claim_next().unwrap().unwrap();
        let before = fs::read(root.path().join(".scheduler/state.json")).unwrap();
        let (counts, failed) = manager.stored_status(&session).unwrap();
        assert_eq!(counts["Starting"], 1);
        assert!(!failed);
        assert_eq!(
            fs::read(root.path().join(".scheduler/state.json")).unwrap(),
            before
        );
        let queue = root.path().join("QSYS/QBATCH");
        let id = xattr::get(&queue, crate::object::L400_ID_ATTR)
            .unwrap()
            .unwrap();
        xattr::set(
            &queue,
            crate::object::L400_ID_ATTR,
            b"synthetic-replacement",
        )
        .unwrap();
        assert_eq!(
            manager
                .stored_status(&session)
                .unwrap()
                .0
                .values()
                .sum::<u64>(),
            0
        );
        assert_eq!(
            fs::read(root.path().join(".scheduler/state.json")).unwrap(),
            before
        );
        xattr::set(queue, crate::object::L400_ID_ATTR, &id).unwrap();
    }
    #[test]
    fn native_system_status_reports_observed_supervisor_failure_without_repair_or_replay() {
        let (root, manager, session) = fixture();
        submit(&manager, &session, "TRUE");
        let before = fs::read(root.path().join(".scheduler/state.json")).unwrap();
        manager.worker_failed.store(true, Ordering::Release);
        let (counts, failed) = manager.stored_status(&session).unwrap();
        assert!(failed);
        assert_eq!(counts["Queued"], 1);
        assert_eq!(
            fs::read(root.path().join(".scheduler/state.json")).unwrap(),
            before
        );
    }
}

#[cfg(test)]
mod controlled_cleanup_review_tests {
    use super::*;
    #[test]
    fn preservation_latch_skips_session_drop_effects_before_claim_or_on_unwind() {
        let (_root, mut session) = crate::service::catalog_contention_tests::fixture();
        let store = Scheduler::open(&session.context.root.join(".scheduler")).unwrap();
        // Metadata-latch unit only: no native identity, running attempt, signal
        // or authority claim is manufactured by this unlaunched Control.
        let control = Control::new(Arc::new(Mutex::new(store)), 1);
        control.controlled_requested.store(true, Ordering::Release);
        session.control = Some(control);
        let directory = session.directory.clone();
        let sentinel = directory.join("keep-after-unwind");
        fs::write(&sentinel, b"unique-fixture-state").unwrap();
        assert!(
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
                let _owned = session;
                panic!("synthetic unwind before cleanup coordinator");
            }))
            .is_err()
        );
        assert_eq!(fs::read(sentinel).unwrap(), b"unique-fixture-state");
        assert!(directory.exists());
    }
    #[test]
    fn preserved_admission_without_a_ledger_does_not_fall_back_to_normal_teardown() {
        let (_root, mut session) = crate::service::catalog_contention_tests::fixture();
        let store = Scheduler::open(&session.context.root.join(".scheduler")).unwrap();
        // Metadata/quarantine policy only. This Control has no running attempt,
        // native identity, signal, accepted ENDJOB or fabricated cleanup receipt.
        let control = Control::new(Arc::new(Mutex::new(store)), 1);
        control.controlled_requested.store(true, Ordering::Release);
        session.control = Some(control);
        let directory = session.directory.clone();
        let sentinel = directory.join("retain-unconfirmed-admission");
        fs::write(&sentinel, b"retained").unwrap();
        let response = crate::service::execute_request(
            &mut session,
            Request {
                version: crate::service::PROTOCOL_VERSION,
                command: "SNDPGMMSG".into(),
                arguments: vec![],
                structured: true,
            },
            &RwLock::new(()),
            None,
        );
        assert!(!response.succeeded());
        assert!(session.end_cleanup_claimed);
        session.control = None;
        drop(session);
        assert_eq!(fs::read(sentinel).unwrap(), b"retained");
    }
}
