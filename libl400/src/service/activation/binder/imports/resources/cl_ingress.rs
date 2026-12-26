//! Service-owned body for an explicitly admitted context-only root. No producer entry.
use super::*;
impl<S> Graph<'_, S> {
    pub(super) fn respond_cl_request(
        &self,
        access: &dyn Access,
        export_name: &str,
        limits: super::super::Limits,
        request: &crate::service::Request,
        selected: crate::service::own_services::cl_job::Selected,
    ) -> Result<crate::service::Response, ActivationError> {
        let export = self.nodes[0]
            .service
            .registry
            .descriptor
            .exports
            .iter()
            .find(|e| e.name == export_name)
            .ok_or(ActivationError::Invalid("Unknown CL context export"))?;
        if export.native_symbol != "own_cl_request_context_v1"
            || export.semantic_version != 1
            || export.context != CONTEXT
            || !export.parameters.is_empty()
            || export.result.is_some()
        {
            return Err(ActivationError::Invalid(
                "Explicit context-only CL export required",
            ));
        }
        let _read = self.catalog.try_read().map_err(|_| ActivationError::Busy)?;
        self.check()?;
        let token = self
            .binder
            .manager
            .job(self.owner, &self.job.handle, false)?
            .resource_identity
            .clone();
        access.verify(self.owner, &token)?;
        let mut budget = Budget::new(limits)?;
        budget.enter(0)?;
        let procedure = self.nodes[0].service.resolve(export)?;
        if !matches!(
            procedure.registry.exports[procedure.export].entry,
            EntryPoint::Resources(_)
        ) {
            return Err(ActivationError::Invalid("Rust resource context required"));
        }
        let mut bytes = vec![0; MAX_COPY_OUT];
        let called = self.binder.manager.invoke(
            self.owner,
            &self.job.handle,
            &procedure.binding,
            &mut bytes,
            |resident| {
                if !Arc::ptr_eq(&resident.registry, &procedure.registry) {
                    return Err("CL resident association mismatch".into());
                }
                let mut context = Context {
                    inner: super::super::Context {
                        graph: self,
                        budget: &mut budget,
                        node: 0,
                        local_frames: 0,
                        resources: Some(access),
                    },
                };
                let response = context.respond_cl_wire_pinned(request, Some(selected));
                if context.inner.local_frames != 0 {
                    return Err("CL local frames leaked".into());
                }
                // A rejected command may deliver only its fixed diagnostic envelope.
                // It never accepts producer scalar/copyout or clears the shared rejection.
                if response.succeeded() {
                    context.inner.budget.check().map_err(|e| e.to_string())?;
                }
                if !response.tables.is_empty() {
                    return Err("CL constants have no copyout tables".into());
                }
                self.check().map_err(|e| e.to_string())?;
                serde_json::to_vec(&response).map_err(|_| "CL response encoding".into())
            },
        );
        self.check()?;
        let count = called?;
        let response: crate::service::Response = serde_json::from_slice(&bytes[..count])
            .map_err(|_| ActivationError::Invalid("CL response schema"))?;
        self.binder
            .manager
            .accept(self.owner, &self.job.handle, &procedure.binding, || {
                self.check()?;
                if response.succeeded() {
                    budget.check()?;
                }
                Ok(response)
            })?
    }
}
