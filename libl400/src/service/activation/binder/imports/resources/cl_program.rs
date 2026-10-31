//! Real retained Resource identity and invocation quota for the CL library.
//! No dispatcher calls these helpers; CLJOB1 PARM admission remains closed.
use super::*;
use crate::compiler::{cl_dynamic as cl, cl_plan::Host};

#[derive(Debug)]
pub enum ClCallError {
    Authority(std::io::Error),
    Resource(Error),
}
pub type ClCallResult = Result<String, cl::ExecuteError<cl::resource::Error<Error, ClCallError>>>;
fn authority_error(
    error: std::io::Error,
) -> cl::ExecuteError<cl::resource::Error<Error, ClCallError>> {
    cl::ExecuteError::Host(cl::resource::Error::Effect(ClCallError::Authority(error)))
}
fn resource_error(error: Error) -> cl::ExecuteError<cl::resource::Error<Error, ClCallError>> {
    cl::ExecuteError::Host(cl::resource::Error::Resource(error))
}
struct Authenticated<'a> {
    authority: &'a dyn crate::service::own_services::cl_job::Authorization,
    selected: crate::service::own_services::cl_job::Selected,
    access: &'a dyn Access,
    sql_allowed: bool,
    output: String,
}
impl Authenticated<'_> {
    fn check_call(&mut self) -> Result<(), ClCallError> {
        self.authority
            .check(&self.selected, "CALL")
            .map_err(ClCallError::Authority)
    }
}
impl Host for Authenticated<'_> {
    type Error = ClCallError;
    fn run_sql(&mut self, sql: &str) -> Result<(), Self::Error> {
        self.authority
            .check(&self.selected, "STRSQL")
            .map_err(ClCallError::Authority)?;
        if !self.sql_allowed {
            return Err(ClCallError::Resource(
                ActivationError::Invalid("Undeclared CL SQL capability").into(),
            ));
        }
        crate::context::with_context(self.authority.execution_context(), || {
            self.access.cl_sql(sql)
        })
        .map_err(ClCallError::Resource)?;
        self.authority
            .check(&self.selected, "STRSQL")
            .map_err(ClCallError::Authority)
    }
    fn send_message(&mut self, text: &str) -> Result<(), Self::Error> {
        self.authority
            .check(&self.selected, "SNDPGMMSG")
            .map_err(ClCallError::Authority)?;
        crate::service::own_services::cl_job::append_output(&mut self.output, text);
        self.authority
            .check(&self.selected, "SNDPGMMSG")
            .map_err(ClCallError::Authority)
    }
}

impl<S> cl::resource::JobPort for Context<'_, '_, S> {
    type Error = Error;
    fn boundary(&mut self) -> Result<cl::resource::Boundary, Error> {
        crate::cancellation::end_ack::enter_boundary(self.inner.graph.owner)
            .map_err(ActivationError::from)
            .map_err(Error::from)
    }
    fn engine_boundary(&mut self) -> Result<cl::resource::EngineBoundary, Error> {
        crate::cancellation::end_ack::enter_engine(self.inner.graph.owner)
            .map_err(ActivationError::from)
            .map_err(Error::from)
    }
    fn identity(&mut self) -> Result<cl::Scope, Error> {
        // Common access barrier charges the same budget and verifies live graph,
        // actual owner/resource identity, capabilities and SQL facade usability.
        let result = (|| {
            self.access(false, None, |_| Ok(()))?;
            self.inner.budget.check()?;
            let identity = self
                .inner
                .graph
                .binder
                .manager
                .job(self.inner.graph.owner, &self.inner.graph.job.handle, false)?
                .resource_identity
                .clone();
            Ok(cl::Scope::from_identity(identity))
        })();
        if result.is_err() {
            self.inner.budget.rejected = true;
        }
        result
    }
    fn enter(&mut self) -> Result<(), Error> {
        self.inner.budget.enter_cl()?;
        self.inner.local_frames += 1;
        Ok(())
    }
    fn leave(&mut self) {
        self.inner.leave_local();
    }
    fn requested_stop(&mut self) -> Option<cl::resource::Stop> {
        self.inner.graph.owner.fresh().ok()?;
        let stop = crate::cancellation::end_ack::requested(self.inner.graph.owner)?;
        #[cfg(test)]
        crate::execution_witness::cancellation_observed(
            crate::cancellation::Reason::ExplicitCancellation,
        );
        Some(stop)
    }
    fn reject(&mut self) {
        self.inner.budget.rejected = true;
    }
}
impl<S> Context<'_, '_, S> {
    // This adapter passed the actual Context to the engine; the generic JobPort
    // helper cannot mint an acknowledgement on behalf of a substituted port.
    fn note_cl_exit<H>(&self, result: &cl::resource::Outcome<Error, H>) {
        #[cfg(test)]
        if result.is_err() {
            crate::execution_witness::current(
                crate::execution_witness::Kind::EngineExitClass,
                match result {
                    Err(cl::ExecuteError::Host(cl::resource::Error::Stopped(_))) => 1,
                    Err(cl::ExecuteError::Host(cl::resource::Error::Resource(_))) => 2,
                    Err(cl::ExecuteError::Host(cl::resource::Error::Effect(_))) => 3,
                    _ => 4,
                },
            );
        }
        // A nested local return alone does not witness the outer engine exit.
        if self.inner.local_frames != 0 {
            return;
        }
        if let Err(cl::ExecuteError::Host(cl::resource::Error::Stopped(stop))) = result {
            crate::cancellation::end_ack::actual_engine_left(self.inner.graph.owner, stop);
        }
    }
    /// Candidate adapter for future interactive literal CALL, reviewed producer only.
    /// The normal wire dispatcher does not call it. Constants use a private frame
    /// minted by this actual Context; no client variable storage or copyout exists.
    pub fn call_cl_wire_candidate(&mut self, request: &crate::service::Request) -> ClCallResult {
        self.call_cl_wire_pinned(request, None)
    }

    /// Prepare typed CALL text from a reviewed producer using its actual frame.
    /// No wire dispatcher calls this helper or creates caller storage from text.
    pub fn call_cl_invocation(&mut self, raw: &str, frame: &mut cl::CallerFrame) -> ClCallResult {
        let invocation = match cl::Invocation::parse(raw) {
            Ok(invocation) => invocation,
            Err(error) => {
                self.inner.budget.rejected = true;
                return Err(cl::ExecuteError::Local(error));
            }
        };
        self.call_cl_with(invocation.reference(), frame, invocation.arguments())
    }
    /// Invoke an explicitly selected existing CLJOB1 body on this authenticated
    /// caller's exact facade and quota. No parameters, native/ELF fallback,
    /// Session clone, new SQL context, wire CALL or implicit transaction cleanup.
    pub fn call_cl(&mut self, reference: &str) -> ClCallResult {
        let mut frame = self.cl_frame().map_err(resource_error)?;
        self.call_cl_with(reference, &mut frame, &[])
    }
    /// Reviewed Resource producer only: borrow the actual caller's typed frame.
    /// Selection, authority and the invocation quota are retained by this Context.
    /// CLJOB2 publication does not enable wire PARM or arbitrary native admission.
    pub fn call_cl_with(
        &mut self,
        reference: &str,
        frame: &mut cl::CallerFrame,
        arguments: &[cl::Argument],
    ) -> ClCallResult {
        self.call_cl_with_selection(reference, frame, arguments, None)
    }
    fn call_cl_with_selection(
        &mut self,
        reference: &str,
        frame: &mut cl::CallerFrame,
        arguments: &[cl::Argument],
        selection: Option<crate::service::own_services::cl_job::Selected>,
    ) -> ClCallResult {
        let result = (|| {
            let access = self
                .inner
                .resources
                .ok_or(ActivationError::Invalid("Caller resource loan absent"))
                .map_err(|e| resource_error(e.into()))?;
            let authority = access
                .cl_authorization()
                .ok_or(ActivationError::Invalid(
                    "Authenticated CL authority loan absent",
                ))
                .map_err(|e| resource_error(e.into()))?;
            let selected = match selection {
                Some(selected) => {
                    if !selected.matches_reference(reference) {
                        return Err(authority_error(std::io::Error::other(
                            "CL selected target differs",
                        )));
                    }
                    authority
                        .check(&selected, "CALL")
                        .map_err(authority_error)?;
                    selected
                }
                None => authority.select(reference).map_err(authority_error)?,
            };
            let template = selected.template().map_err(authority_error)?;
            let sql_allowed = self.inner.graph.nodes[self.inner.node]
                .service
                .registry
                .resource_requirements
                .as_ref()
                .ok_or(ActivationError::Invalid("Resource requirements absent"))
                .map_err(|e| resource_error(e.into()))?
                .sql;
            let mut host = Authenticated {
                authority,
                selected,
                access,
                sql_allowed,
                output: String::new(),
            };
            let execution = cl::resource::execute_checked(
                self,
                &mut host,
                frame,
                &template,
                arguments,
                Authenticated::check_call,
            );
            self.note_cl_exit(&execution);
            execution?;
            // Final program authority is checked even for RETURN/no-effect bodies.
            host.authority
                .check(&host.selected, "CALL")
                .map_err(authority_error)?;
            Ok(host.output)
        })();
        if result.is_err() {
            self.inner.budget.rejected = true;
        }
        result
    }
    /// Trusted producer frame bound to the actual Resource Job identity.
    /// No native selection/admission or installed CALL entry is implied.
    pub fn cl_frame(&mut self) -> Result<cl::CallerFrame, Error> {
        use cl::resource::JobPort;
        Ok(cl::CallerFrame::new(self.identity()?))
    }
    /// Internal producer helper only. The supplied Host retains its own object,
    /// command and SQL ownership checks; no fallback or second SQL path exists.
    /// Service CALL does not invoke this API until consumer qualification.
    pub fn execute_cl<H: Host>(
        &mut self,
        host: &mut H,
        frame: &mut cl::CallerFrame,
        program: &cl::Template,
        arguments: &[cl::Argument],
    ) -> cl::resource::Outcome<Error, H::Error> {
        let result = cl::resource::execute(self, host, frame, program, arguments);
        self.note_cl_exit(&result);
        result
    }
}

#[path = "cl_program/wire.rs"]
mod wire;
