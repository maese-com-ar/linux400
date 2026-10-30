//! Authenticated candidate completion only; normal ingress is not registered.
use super::*;

fn failure(error: cl::ExecuteError<cl::resource::Error<Error, ClCallError>>) -> std::io::Error {
    match error {
        cl::ExecuteError::Host(cl::resource::Error::Effect(ClCallError::Authority(error))) => error,
        other => std::io::Error::other(format!("{other:?}")),
    }
}
fn same_caller(a: &crate::service::SessionInfo, b: &crate::service::SessionInfo) -> bool {
    a.job_id == b.job_id
        && a.uid == b.uid
        && a.profile == b.profile
        && a.current_library == b.current_library
        && a.library_list == b.library_list
}
impl<S> Context<'_, '_, S> {
    /// Reviewed producer only. Session metadata and deadline come from the actual
    /// borrowed caller, never Request parameters. No normal wire admission is added.
    pub fn respond_cl_wire_candidate(
        &mut self,
        request: &crate::service::Request,
    ) -> crate::service::Response {
        self.respond_cl_wire_pinned(request, None)
    }
    pub(super) fn call_cl_wire_pinned(
        &mut self,
        request: &crate::service::Request,
        selection: Option<crate::service::own_services::cl_job::Selected>,
    ) -> ClCallResult {
        let result = (|| {
            let call = crate::service::own_services::cl_job::wire::prepare(request)
                .map_err(cl::ExecuteError::Local)?;
            let mut frame = self.cl_frame().map_err(resource_error)?;
            self.call_cl_with_selection(call.reference(), &mut frame, call.arguments(), selection)
        })();
        if result.is_err() {
            self.inner.budget.rejected = true;
        }
        result
    }
    pub(in crate::service) fn respond_cl_wire_pinned(
        &mut self,
        request: &crate::service::Request,
        selection: Option<crate::service::own_services::cl_job::Selected>,
    ) -> crate::service::Response {
        let mut completed_session = None;
        let result = (|| {
            let authority = self
                .inner
                .resources
                .and_then(|a| a.cl_authorization())
                .ok_or_else(|| std::io::Error::other("Authenticated CL authority loan absent"))?;
            // Check cancellation, live caller credentials, CALL authority and catalog
            // before parsing untrusted parameters, then verify the real manager Job.
            let before = authority.boundary()?;
            self.cl_frame()
                .map_err(|e| std::io::Error::other(format!("{e:?}")))?;
            crate::cancellation::deadline(std::time::Duration::from_secs(before.seconds), || {
                let value = self.call_cl_wire_pinned(request, selection);
                // Deadline remains bound through final acceptance. Rechecking even
                // failures preserves the no-retry/uncertain-effects boundary.
                let after = authority.boundary()?;
                if !same_caller(&before.info, &after.info) {
                    return Err(std::io::Error::other(
                        "CL caller changed; inspect effects before retry",
                    ));
                }
                completed_session = Some(after.info);
                value.map_err(failure)
            })
        })();
        if result.is_err() {
            self.inner.budget.rejected = true;
        }
        let mut response = crate::service::call::completion(result);
        response.session = completed_session;
        response
    }
}
