//! Read-only live observations for an explicitly selected WRKJOB. This is not
//! scheduler settlement, resource disposal, process probing or recovery.
use super::*;

fn table(reap: &str, resource: &str, sql: &str, activity: &str) -> ResultTable {
    ResultTable {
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
    }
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
        if viewer.peer.uid != selected.context.uid {
            if Self::authority(
                viewer,
                &selected.queue,
                "*JOBQ",
                crate::auth::L400Authority::All,
            )
            .is_err()
            {
                return Ok(false);
            }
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
            ));
        }
        let Some(binding) = binding else {
            return Ok(table(
                "UNAVAILABLE",
                "UNAVAILABLE",
                "UNAVAILABLE",
                "UNAVAILABLE",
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
            ));
        };
        #[cfg(test)]
        before_state();
        let (reap, resource, sql, activity) = {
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
            ));
        }
        Ok(table(reap, resource, sql, activity))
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
mod tests;
