//! Borrowed authenticated metadata only; never a Session clone or SQL owner.
use super::*;
pub(in crate::service) struct CallBoundary {
    pub(in crate::service) info: service::SessionInfo,
    pub(in crate::service) seconds: u64,
}
pub(in crate::service) trait Authorization {
    fn boundary(&self) -> io::Result<CallBoundary>;
    fn execution_context(&self) -> &crate::context::ExecutionContext;
    fn select(&self, reference: &str) -> io::Result<Selected>;
    fn check(&self, selected: &Selected, command: &str) -> io::Result<()>;
}
pub(in crate::service) struct Borrowed<'a> {
    session: &'a Session,
    catalog: &'a RwLock<()>,
}
impl<'a> Borrowed<'a> {
    pub(in crate::service) fn new(session: &'a Session, catalog: &'a RwLock<()>) -> Self {
        Self { session, catalog }
    }
}
impl Authorization for Borrowed<'_> {
    fn boundary(&self) -> io::Result<CallBoundary> {
        let _read = self
            .catalog
            .try_read()
            .map_err(|_| invalid("CL caller catalog busy"))?;
        super::check_caller(
            self.session,
            self.catalog,
            self.session.kernel_guard.as_ref(),
        )?;
        Ok(CallBoundary {
            info: self.session.info(),
            seconds: service::call::elapsed_seconds(self.session)?,
        })
    }
    fn execution_context(&self) -> &crate::context::ExecutionContext {
        &self.session.context
    }
    fn select(&self, reference: &str) -> io::Result<Selected> {
        let (library, name) = reference
            .split_once('/')
            .ok_or_else(|| invalid("Explicit CL library/program required"))?;
        for part in [library, name] {
            crate::object::validate_object_name(part).map_err(invalid)?;
            if part != part.to_ascii_uppercase() {
                return Err(invalid("Canonical CL program reference required"));
            }
        }
        if self.session.call_depth >= 16 {
            return Err(invalid("Maximum CALL nesting depth is 16"));
        }
        let arguments = crate::cl::tokenize(&format!("PGM({reference})")).map_err(invalid)?;
        let selected = super::select_inner(self.session, &arguments, self.catalog, true)?
            .ok_or_else(|| invalid("Resource CL requires CLJOB1 or CLJOB2; no legacy handoff"))?;
        self.check(&selected, "CALL")?;
        Ok(selected)
    }
    fn check(&self, selected: &Selected, command: &str) -> io::Result<()> {
        selected.check(
            self.session,
            self.catalog,
            self.session.kernel_guard.as_ref(),
        )?;
        service::command_catalog::authorize_compiled(self.session, command)
    }
}
