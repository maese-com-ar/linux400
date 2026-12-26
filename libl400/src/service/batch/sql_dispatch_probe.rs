//! Test-only bounded observation AFTER actual root close, not a SQL/lifetime double.
//! Holds no scheduler/catalog/Control locks and never creates close/reap receipts.
use super::*;
use std::sync::Condvar;
use std::time::{Duration, Instant};
#[derive(Clone)]
pub(in crate::service) struct Boundary {
    pub number: u64,
    pub session: String,
    pub database_retained: bool,
    pub response_succeeded: bool,
    pub response_error: Option<String>,
    pub root_error: Option<String>,
}
#[derive(Default)]
struct State {
    boundary: Option<Boundary>,
    released: bool,
}
#[derive(Default)]
pub(in crate::service) struct Probe {
    state: Mutex<State>,
    changed: Condvar,
}
impl Probe {
    pub(in crate::service) fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }
    pub(super) fn observe(
        &self,
        session: &Session,
        result: &io::Result<Response>,
    ) -> io::Result<()> {
        let number = session
            .control
            .as_ref()
            .ok_or_else(|| invalid("Actual worker Control required"))?
            .number;
        let mut state = locked(&self.state)?;
        if state.boundary.is_some() {
            return Err(invalid("Unexpected second worker boundary"));
        }
        state.boundary = Some(Boundary {
            number,
            session: session.job_id.clone(),
            database_retained: session.database.is_some(),
            response_succeeded: result.as_ref().is_ok_and(|r| r.succeeded()),
            response_error: result
                .as_ref()
                .ok()
                .filter(|r| !r.succeeded())
                .map(|r| format!("{} {}", r.code, r.message)),
            root_error: result.as_ref().err().map(ToString::to_string),
        });
        self.changed.notify_all();
        let (state, timeout) = self
            .changed
            .wait_timeout_while(state, Duration::from_secs(10), |s| !s.released)
            .map_err(invalid)?;
        if timeout.timed_out() && !state.released {
            return Err(invalid(
                "Own observation barrier timed out; no success invented",
            ));
        }
        Ok(())
    }
    pub(in crate::service) fn wait(&self) -> io::Result<Boundary> {
        let state = locked(&self.state)?;
        let (state, _) = self
            .changed
            .wait_timeout_while(state, Duration::from_secs(8), |s| s.boundary.is_none())
            .map_err(invalid)?;
        state
            .boundary
            .clone()
            .ok_or_else(|| invalid("Actual root SQL boundary was not reached"))
    }
    pub(in crate::service) fn release(&self) {
        if let Ok(mut s) = self.state.lock() {
            s.released = true;
            self.changed.notify_all();
        }
    }
}
impl Manager {
    pub(in crate::service) fn fixture_sql_dispatch_probe(
        &self,
        probe: Arc<Probe>,
    ) -> io::Result<()> {
        if !locked(&self.workers)?.is_empty() {
            return Err(invalid("Own fixture must start without workers"));
        }
        *locked(&self.sql_dispatch_probe)? = Some(probe);
        Ok(())
    }
    pub(in crate::service) fn fixture_join_sql_dispatch(&self) -> io::Result<()> {
        let until = Instant::now() + Duration::from_secs(12);
        loop {
            if locked(&self.workers)?.iter().all(JoinHandle::is_finished) {
                break;
            }
            if Instant::now() >= until {
                return Err(invalid("Own batch worker still active; retain fixture"));
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        self.join()
    }
}
