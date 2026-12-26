//! Borrow an existing Resource invocation port and an already authorized Host.
//! This API neither selects a program nor enables a wire/service CALL route.
use super::{Argument, CallerFrame, DynamicHost, ExecuteError, Fault, Scope, Step, Template};
pub use crate::cancellation::end_ack::{Boundary, EngineBoundary, Stop};
use crate::compiler::cl_plan::Host;

/// Only a trusted host can associate its existing invocation, identity and quota.
/// Production implements this on the real Resource Context, never a new Budget.
pub trait JobPort {
    type Error;
    fn identity(&mut self) -> Result<Scope, Self::Error>;
    fn enter(&mut self) -> Result<(), Self::Error>;
    fn leave(&mut self);
    fn reject(&mut self);
    fn boundary(&mut self) -> Result<Boundary, Self::Error> {
        Ok(Boundary::untracked())
    }
    fn engine_boundary(&mut self) -> Result<EngineBoundary, Self::Error> {
        Ok(EngineBoundary::untracked())
    }
    /// Opaque request provenance from the actual retained Context only.
    /// Returning this value cannot publish an engine-exit acknowledgement.
    fn requested_stop(&mut self) -> Option<Stop> {
        None
    }
}
#[derive(Debug)]
pub enum Error<R, H> {
    Resource(R),
    Effect(H),
    IdentityChanged,
    Stopped(Stop),
}
pub type Outcome<R, H> = Result<(), ExecuteError<Error<R, H>>>;
struct Caller<'a, P, H: Host> {
    port: &'a mut P,
    host: &'a mut H,
    scope: Scope,
    authorize: fn(&mut H) -> Result<(), H::Error>,
}
impl<P: JobPort, H: Host> Caller<'_, P, H> {
    fn effect_boundary(&mut self) -> Result<Boundary, Error<P::Error, H::Error>> {
        // The observed check ends before an effect can reach the provider,
        // even when the caller keeps its lease across the whole operation.
        #[cfg(test)]
        let _entry = crate::execution_witness::current_checkpoint()
            .is_none()
            .then(|| crate::execution_witness::checkpoint(Step::Statement));
        self.port.boundary().map_err(Error::Resource)
    }
    fn check(&mut self) -> Result<(), Error<P::Error, H::Error>> {
        // The alias write and the two checks around each host effect are
        // engine checkpoints too. Scope the observer to the check itself,
        // never to provider code. Preserve the more precise pulse if present.
        #[cfg(test)]
        let _statement = crate::execution_witness::current_checkpoint()
            .is_none()
            .then(|| crate::execution_witness::checkpoint(Step::Statement));
        let _boundary = self.port.boundary().map_err(Error::Resource)?;
        if let Some(stop) = self.port.requested_stop() {
            return Err(Error::Stopped(stop));
        }
        let actual = self.port.identity().map_err(Error::Resource)?;
        if !self.scope.same(&actual) {
            return Err(Error::IdentityChanged);
        }
        (self.authorize)(self.host).map_err(Error::Effect)
    }
}
impl<P: JobPort, H: Host> Host for Caller<'_, P, H> {
    type Error = Error<P::Error, H::Error>;
    fn run_sql(&mut self, sql: &str) -> Result<(), Self::Error> {
        let _effect = self.effect_boundary()?;
        self.check()?;
        self.host.run_sql(sql).map_err(Error::Effect)?;
        self.check()
    }
    fn send_message(&mut self, message: &str) -> Result<(), Self::Error> {
        let _effect = self.effect_boundary()?;
        self.check()?;
        self.host.send_message(message).map_err(Error::Effect)?;
        self.check()
    }
}
impl<P: JobPort, H: Host> DynamicHost for Caller<'_, P, H> {
    fn scope(&self) -> &Scope {
        &self.scope
    }
    fn checkpoint(&mut self, _: Step) -> Result<(), Self::Error> {
        self.check()
    }
    fn mutation_boundary(&mut self) -> Result<Boundary, Self::Error> {
        let boundary = self.effect_boundary()?;
        self.check()?;
        Ok(boundary)
    }
}

/// Host must already enforce selected object/command authority and use the
/// caller's existing SQL port. Neither Host nor resources are recreated here.
pub fn execute<P: JobPort, H: Host>(
    port: &mut P,
    host: &mut H,
    frame: &mut CallerFrame,
    program: &Template,
    arguments: &[Argument],
) -> Outcome<P::Error, H::Error> {
    execute_checked(port, host, frame, program, arguments, |_| Ok(()))
}

/// Recheck the selected program's live authority at every engine checkpoint,
/// including pure expressions and alias assignments. The callback must retain
/// the actual selected object and authenticated caller, not select a new one.
pub fn execute_checked<P: JobPort, H: Host>(
    port: &mut P,
    host: &mut H,
    frame: &mut CallerFrame,
    program: &Template,
    arguments: &[Argument],
    authorize: fn(&mut H) -> Result<(), H::Error>,
) -> Outcome<P::Error, H::Error> {
    let initial_boundary = match port.boundary() {
        Ok(boundary) => boundary,
        Err(error) => {
            port.reject();
            return Err(ExecuteError::Host(Error::Resource(error)));
        }
    };
    let scope = match port.identity() {
        Ok(scope) => scope,
        Err(e) => {
            port.reject();
            return Err(ExecuteError::Host(Error::Resource(e)));
        }
    };
    // Reject a foreign frame before entering a local invocation or any effect.
    if !frame.matches(&scope) {
        port.reject();
        return Err(ExecuteError::Local(Fault::ForeignScope));
    }
    if let Err(e) = port.enter() {
        port.reject();
        return Err(ExecuteError::Host(Error::Resource(e)));
    }
    let engine = match port.engine_boundary() {
        Ok(engine) => engine,
        Err(error) => {
            port.leave();
            port.reject();
            return Err(ExecuteError::Host(Error::Resource(error)));
        }
    };
    drop(initial_boundary);
    let mut result = program.execute(
        &mut Caller {
            port,
            host,
            scope,
            authorize,
        },
        frame,
        arguments,
    );
    // Keep admission excluded through the final observation and local-frame
    // retirement. Only a previously successful body may become a typed stop;
    // an identity/authority/effect failure is never relabelled afterwards.
    let final_check = {
        #[cfg(test)]
        let _entry = result
            .is_ok()
            .then(|| crate::execution_witness::checkpoint(Step::Exit));
        port.boundary()
    };
    let final_boundary = match final_check {
        Ok(boundary) => {
            #[cfg(test)]
            let _exit = crate::execution_witness::checkpoint(Step::Exit);
            if result.is_ok()
                && let Some(stop) = port.requested_stop()
            {
                result = Err(ExecuteError::Host(Error::Stopped(stop)));
            }
            Some(boundary)
        }
        Err(error) => {
            if result.is_ok() {
                result = Err(ExecuteError::Host(Error::Resource(error)));
            }
            None
        }
    };
    #[cfg(test)]
    crate::execution_witness::current(
        if result.is_ok() {
            crate::execution_witness::Kind::EngineReturnedOk
        } else {
            crate::execution_witness::Kind::EngineReturnedErr
        },
        0,
    );
    port.leave();
    if result.is_err() {
        // A producer cannot swallow an uncertain Host error and accept success.
        port.reject();
    }
    if final_boundary.is_some() {
        engine.retire();
    }
    // A failed final boundary leaves EngineBoundary's fail-closed Drop intact.
    drop(final_boundary);
    result
}
