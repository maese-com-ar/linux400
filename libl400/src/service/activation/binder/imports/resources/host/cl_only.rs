//! Actual manager-bound CL capability. No SQL Driver, facade or display is constructed.
use super::super::*;
use super::{Host, Invocation};
use std::cell::Cell;

struct ClOnly<'a> {
    owner: Owner,
    identity: Arc<()>,
    authorization: &'a dyn crate::service::own_services::cl_job::Authorization,
    rejected: Cell<bool>,
}
impl ClOnly<'_> {
    fn deny<T>(&self) -> Result<T, Error> {
        self.rejected.set(true);
        Err(ActivationError::Invalid("CL-only scope has no SQL/display port").into())
    }
}
impl Access for ClOnly<'_> {
    fn cl_authorization(&self) -> Option<&dyn crate::service::own_services::cl_job::Authorization> {
        Some(self.authorization)
    }
    fn verify(&self, owner: &Owner, identity: &Arc<()>) -> Result<(), ActivationError> {
        if self.owner != *owner || !Arc::ptr_eq(identity, &self.identity) {
            return Err(ActivationError::OwnerChanged);
        }
        if self.rejected.get() {
            return Err(ActivationError::Unavailable);
        }
        Ok(())
    }
    fn usable(&self) -> Result<bool, ActivationError> {
        Ok(!self.rejected.get())
    }
    fn record(&self, _: &str) -> Result<crate::service::CommandOutput, Error> {
        self.deny()
    }
    fn reject_record(&self) -> Result<(), Error> {
        self.deny()
    }
    fn sql_run(&self, _: &SqlPlan, _: &mut HostFrame) -> Result<sql::Completion, Error> {
        self.deny()
    }
    fn transaction(&self, _: sql::Transaction) -> Result<sql::TransactionCompletion, Error> {
        self.deny()
    }
    fn transaction_state(&self) -> Result<sql::TransactionState, Error> {
        self.deny()
    }
    fn open_cursor(&self, _: &SqlPlan, _: &HostFrame) -> Result<sql::Cursor, Error> {
        self.deny()
    }
    fn fetch_next(&self, _: &sql::Cursor, _: &mut HostFrame) -> Result<sql::Completion, Error> {
        self.deny()
    }
    fn fetch_into(
        &self,
        _: &sql::Cursor,
        _: &l400_rpg_frontend::sql::RowBinding,
        _: &mut HostFrame,
    ) -> Result<sql::Completion, Error> {
        self.deny()
    }
    fn owns_cursor(&self, _: &sql::Cursor) -> Result<bool, Error> {
        self.deny()
    }
    fn close_cursor(&self, _: &sql::Cursor) -> Result<sql::Completion, Error> {
        self.deny()
    }
    fn display_contract(&self) -> Option<&DisplayContract> {
        None
    }
    fn display(
        &self,
        _: &mut display::ProgramData,
        _: &mut dyn FnMut(&Submission) -> Result<Vec<FieldError>, DisplayError>,
    ) -> Result<display::Completion, Error> {
        self.deny()
    }
}
impl Host {
    pub(super) fn invoke_cl_only_for(
        &self,
        owner: &Owner,
        job: &Job<mixed::State>,
        invocation: Invocation<'_>,
        out: &mut [u8],
        authorization: &dyn crate::service::own_services::cl_job::Authorization,
    ) -> Result<usize, ActivationError> {
        let Invocation {
            root,
            export,
            inputs,
            limits,
        } = invocation;
        if !Arc::ptr_eq(&self.identity, &root.host) {
            return Err(ActivationError::Invalid("Root belongs to another host"));
        }
        let export = root
            .descriptor
            .exports
            .iter()
            .find(|e| e.name == export)
            .ok_or(ActivationError::Invalid("Export not in pinned root"))?;
        owner.fresh()?;
        let identity = self
            .binder
            .manager
            .job(owner, &job.handle, false)?
            .resource_identity
            .clone();
        let graph = Graph::link_pinned(
            &self.binder,
            owner,
            job,
            &self.catalog,
            &root.pin,
            &root.descriptor,
        )?;
        if graph.nodes.iter().any(|node| {
            node.service
                .registry
                .resource_requirements
                .as_ref()
                .is_none_or(|r| !r.cl || r.sql || r.display.is_some())
        }) {
            return Err(ActivationError::Invalid(
                "CL-only invocation requires a wholly CL-only graph",
            ));
        }
        graph.invoke_with_access(
            &ClOnly {
                owner: owner.clone(),
                identity,
                authorization,
                rejected: Cell::new(false),
            },
            export,
            inputs,
            limits,
            out,
        )
    }
}

pub(super) struct DirectCall<'a> {
    pub(super) root: &'a super::Root,
    pub(super) export: &'a str,
    pub(super) limits: super::super::super::Limits,
    pub(super) request: &'a crate::service::Request,
    pub(super) selected: crate::service::own_services::cl_job::Selected,
}
impl Host {
    pub(super) fn respond_cl_request_for(
        &self,
        owner: &Owner,
        job: &Job<mixed::State>,
        call: DirectCall<'_>,
        authorization: &dyn crate::service::own_services::cl_job::Authorization,
    ) -> Result<crate::service::Response, ActivationError> {
        let DirectCall {
            root,
            export,
            limits,
            request,
            selected,
        } = call;
        if !Arc::ptr_eq(&self.identity, &root.host) {
            return Err(ActivationError::OwnerChanged);
        }
        let identity = self
            .binder
            .manager
            .job(owner, &job.handle, false)?
            .resource_identity
            .clone();
        let graph = Graph::link_pinned(
            &self.binder,
            owner,
            job,
            &self.catalog,
            &root.pin,
            &root.descriptor,
        )?;
        if graph.nodes.iter().any(|n| {
            n.service
                .registry
                .resource_requirements
                .as_ref()
                .is_none_or(|r| !r.cl || r.sql || r.display.is_some())
        }) {
            return Err(ActivationError::Invalid(
                "Direct CL requires a wholly CL-only graph",
            ));
        }
        graph.respond_cl_request(
            &ClOnly {
                owner: owner.clone(),
                identity,
                authorization,
                rejected: Cell::new(false),
            },
            export,
            limits,
            request,
            selected,
        )
    }
}
