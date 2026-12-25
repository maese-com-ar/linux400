//! Read-only live observations for an explicitly selected WRKJOB. This is not
//! scheduler settlement, resource disposal, process probing or recovery.
use super::*;

fn table(
    reap: &str,
    resource: &str,
    sql: &str,
    activity: &str,
    close: Option<crate::service::sql_close::Facts>,
) -> ResultTable {
    let mut result = ResultTable {
        columns: vec!["FACT".into(), "OBSERVATION".into()],
        rows: [
            ("LIFECYCLE_DECISION", "RetainOnly"),
            ("OWNED_PRIMARY_WAIT", reap),
            ("LAST_RESOURCE_FINISH_BOUNDARY", resource),
            ("SQL_FINISH_BOUNDARY", sql),
            ("SERVICE_WORK", activity),
            ("SESSION_AND_QTEMP_CLOSE", "NOT_CERTIFIED"),
            ("PROCESS_GROUP_CLOSURE", "NOT_CERTIFIED"),
            ("CALLER_DELIVERY", "NotRecorded"),
            ("EXTERNAL_EFFECTS", "NotAttested"),
        ]
        .into_iter()
        .map(|(a, b)| vec![Some(a.into()), Some(b.into())])
        .collect(),
    };
    crate::service::sql_close::append(&mut result, close);
    result
}
impl Manager {
    fn diagnostic_authority(
        &self,
        viewer: &Session,
        selected: &crate::scheduler::ScheduledJob,
    ) -> io::Result<bool> {
        viewer.lifetime.check_root(&self.root)?;
        if crate::cancellation::requested() {
            return Err(invalid("Lifecycle observation cancelled"));
        }
        let Ok(binding) = Self::job_binding(selected) else {
            return Ok(false);
        };
        if verify_binding(viewer, binding).is_err() {
            return Ok(false);
        }
        if viewer.peer.uid != selected.context.uid
            && Self::authority(
                viewer,
                &selected.queue,
                "*JOBQ",
                crate::auth::L400Authority::All,
            )
            .is_err()
        {
            return Ok(false);
        }
        Ok(true)
    }
    pub(super) fn lifecycle_diagnostic(
        &self,
        viewer: &Session,
        selected: &crate::scheduler::ScheduledJob,
        binding: Option<&crate::scheduler::SessionBinding>,
    ) -> io::Result<ResultTable> {
        if !self.diagnostic_authority(viewer, selected)? {
            return Ok(table(
                "UNAVAILABLE",
                "UNAVAILABLE",
                "UNAVAILABLE",
                "UNAVAILABLE",
                None,
            ));
        }
        let Some(binding) = binding else {
            return Ok(table(
                "UNAVAILABLE",
                "UNAVAILABLE",
                "UNAVAILABLE",
                "UNAVAILABLE",
                None,
            ));
        };
        let control = locked(&self.controls)?.get(&selected.number).cloned();
        let Some(control) = control else {
            // Historical Stage/JobResult is not a surviving live receipt.
            return Ok(table(
                "UNAVAILABLE",
                "UNAVAILABLE",
                "UNAVAILABLE",
                "UNAVAILABLE",
                None,
            ));
        };
        #[cfg(test)]
        before_state();
        let (reap, resource, sql, activity, close) = {
            // No scheduler/controls guard is held while taking Control.state.
            let state = locked(&control.state)?;
            let reaped = match (&state.reaped_child, &selected.process) {
                (Some(receipt), Some(expected)) => receipt.matches(viewer, expected)?,
                _ => false,
            };
            let resource = state
                ._resource_cleanup
                .as_ref()
                .map(|r| r.diagnostic(viewer, binding.session.as_str(), selected.context.uid))
                .transpose()?
                .flatten();
            (
                if reaped {
                    "OBSERVED_AT_OWNED_WAIT"
                } else {
                    "NOT_RECORDED"
                },
                resource.map_or("NOT_RECORDED", |r| r.0),
                resource.map_or("NOT_RECORDED", |r| r.1),
                if state.service_activity.idle() {
                    "IDLE_AT_SAMPLE"
                } else {
                    "ACTIVE_OR_UNCERTAIN"
                },
                state
                    .sql_close
                    .as_ref()
                    .map(|o| o.diagnostic(viewer, binding.session.as_str(), selected.context.uid))
                    .transpose()?
                    .flatten(),
            )
        };
        // Control.state is released before touching the scheduler again. Do not
        // turn a different attempt/binding into the observation we just sampled.
        let same = {
            let store = locked(&self.store)?;
            let current = store.snapshot()?.jobs.get(&selected.number);
            current.is_some_and(|j| {
                j.context == selected.context
                    && j.binding == selected.binding
                    && j.process == selected.process
                    && j.state == selected.state
            }) && store.session_binding(selected.number)? == Some(binding)
        };
        if !self.diagnostic_authority(viewer, selected)? {
            return Err(invalid("Lifecycle authority changed before publication"));
        }
        if !same {
            return Ok(table(
                "CHANGED_DURING_SAMPLE",
                "UNAVAILABLE",
                "UNAVAILABLE",
                "UNAVAILABLE",
                None,
            ));
        }
        Ok(table(reap, resource, sql, activity, close))
    }
}

#[cfg(test)]
thread_local! { static BEFORE_STATE: std::cell::RefCell<Option<Box<dyn FnOnce()>>> = const { std::cell::RefCell::new(None) }; }
#[cfg(test)]
fn before_state() {
    if let Some(observer) = BEFORE_STATE.with(|slot| slot.borrow_mut().take()) {
        observer();
    }
}

#[cfg(test)]
impl Manager {
    /// Only new own fixture roots. Real scheduler admission and binding; no fake
    /// Control, SQL witness, process/reap or cleanup receipt is constructed.
    pub(in crate::service) fn fixture_bind_sql_diagnostic(
        self: &Arc<Self>,
        worker: &mut Session,
        viewer: &Session,
    ) -> io::Result<u64> {
        let program = self.root.join("QGPL/TRUE");
        fs::copy("/bin/true", &program)?;
        crate::catalog_object(&program, "*PGM", Some("C"), None).map_err(invalid)?;
        crate::storage::write_toolchain_manifest(
            &program,
            "c400c",
            env!("CARGO_PKG_VERSION"),
            None,
        )
        .map_err(invalid)?;
        let response = self.command(
            viewer,
            &Request {
                version: PROTOCOL_VERSION,
                command: "SBMJOB".into(),
                arguments: crate::cl::tokenize("CMD(CALL PGM(QGPL/TRUE)) JOB(SQLCLOSE)")
                    .map_err(invalid)?,
                structured: true,
            },
        )?;
        let number = response
            .message
            .split_whitespace()
            .nth(1)
            .ok_or_else(|| invalid("No fixture job"))?
            .parse::<u64>()
            .map_err(invalid)?;
        {
            let mut store = locked(&self.store)?;
            let selected = store
                .claim_next()?
                .ok_or_else(|| invalid("No admitted fixture job"))?;
            if selected.number != number {
                return Err(invalid("Different admitted fixture job"));
            }
            store.bind_session(
                number,
                worker.job_id.clone().try_into().map_err(invalid)?,
                &selected.context,
            )?;
        }
        let control = Control::new(self.store.clone(), number);
        worker.control = Some(control.clone());
        locked(&self.controls)?.insert(number, control);
        Ok(number)
    }
    pub(in crate::service) fn fixture_sql_job_state(&self, number: u64) -> io::Result<JobState> {
        Ok(locked(&self.store)?.snapshot()?.jobs[&number].state)
    }
}

#[cfg(test)]
mod tests;
