//! Real retained Resource identity and invocation quota for the CL library.
//! No dispatcher calls these helpers; CLJOB1 PARM admission remains closed.
use super::*;
use crate::compiler::{cl_dynamic as cl, cl_plan::Host};

impl<S> cl::resource::JobPort for Context<'_, '_, S> {
    type Error = Error;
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
    fn reject(&mut self) {
        self.inner.budget.rejected = true;
    }
}
impl<S> Context<'_, '_, S> {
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
        cl::resource::execute(self, host, frame, program, arguments)
    }
}
