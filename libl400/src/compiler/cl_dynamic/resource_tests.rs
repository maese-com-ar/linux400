use super::*;
use crate::compiler::cl_plan::Host;

struct Port {
    scope: Scope,
    depth: usize,
    entered: usize,
    rejected: bool,
    unobserved: usize,
}
impl resource::JobPort for Port {
    type Error = ();
    fn identity(&mut self) -> Result<Scope, ()> {
        Ok(self.scope.clone())
    }
    fn enter(&mut self) -> Result<(), ()> {
        self.entered += 1;
        self.depth += 1;
        Ok(())
    }
    fn boundary(&mut self) -> Result<resource::Boundary, ()> {
        if self.depth != 0 && crate::execution_witness::current_checkpoint().is_none() {
            self.unobserved += 1;
        }
        Ok(resource::Boundary::untracked())
    }
    fn requested_stop(&mut self) -> Option<resource::Stop> {
        assert!(crate::execution_witness::current_checkpoint().is_some());
        None
    }
    fn leave(&mut self) {
        self.depth -= 1;
    }
    fn reject(&mut self) {
        self.rejected = true;
    }
}
struct Authority {
    remaining: usize,
    effects: usize,
}
impl Authority {
    fn check(&mut self) -> Result<(), &'static str> {
        if self.remaining == 0 {
            return Err("revoked");
        }
        self.remaining -= 1;
        Ok(())
    }
}
impl Host for Authority {
    type Error = &'static str;
    fn run_sql(&mut self, _: &str) -> Result<(), Self::Error> {
        assert_eq!(crate::execution_witness::current_checkpoint(), None);
        self.effects += 1;
        Ok(())
    }
    fn send_message(&mut self, _: &str) -> Result<(), Self::Error> {
        assert_eq!(crate::execution_witness::current_checkpoint(), None);
        self.effects += 1;
        Ok(())
    }
}

#[test]
fn selected_authority_is_checked_before_alias_writes_and_prior_writes_survive_revocation() {
    let template = Template::parse("PGM PARM(&A &B)\nDCL VAR(&A) TYPE(*INT)\nDCL VAR(&B) TYPE(*INT)\nCHGVAR VAR(&A) VALUE(1)\nCHGVAR VAR(&B) VALUE(2)\nSNDPGMMSG MSG('after')\nENDPGM").unwrap();
    // Sweep the authority boundary instead of assuming a fixed checkpoint count.
    // New write barriers may add checks, but a revocation after the first alias
    // write must preserve that write and stop before the second/message.
    let mut observed_partial_write = false;
    let mut observed_success = false;
    for remaining in 0..32 {
        assert_eq!(crate::execution_witness::current_checkpoint(), None);
        let mut port = Port {
            scope: Scope::new(),
            depth: 0,
            entered: 0,
            rejected: false,
            unobserved: 0,
        };
        let mut frame = CallerFrame::new(port.scope.clone());
        frame.define("&X", Width::Int4, 7).unwrap();
        let mut host = Authority {
            remaining,
            effects: 0,
        };
        let result = resource::execute_checked(
            &mut port,
            &mut host,
            &mut frame,
            &template,
            &arguments("&X &X").unwrap(),
            Authority::check,
        );
        let value = frame.value("&X").unwrap();
        if remaining == 0 {
            assert!(matches!(
                result,
                Err(ExecuteError::Host(resource::Error::Effect("revoked")))
            ));
            assert_eq!(value, 7);
            assert_eq!(host.effects, 0);
        } else if value == 1 {
            observed_partial_write = true;
            assert!(matches!(
                result,
                Err(ExecuteError::Host(resource::Error::Effect("revoked")))
            ));
            assert_eq!(host.effects, 0);
        } else if result.is_ok() {
            observed_success = true;
            assert_eq!(value, 2);
            assert_eq!(host.effects, 1);
        } else {
            assert!(matches!(
                result,
                Err(ExecuteError::Host(resource::Error::Effect("revoked")))
            ));
            assert!(matches!(value, 7 | 2));
        }
        assert_eq!(port.depth, 0);
        assert_eq!(port.rejected, result.is_err());
        // After a prior authorization failure, the retirement boundary
        // must not attribute a later cancellation to the engine result.
        assert_eq!(port.unobserved, usize::from(result.is_err()));
    }
    assert!(observed_partial_write);
    assert!(observed_success);
}

#[test]
fn authorized_aliases_share_storage_and_an_unbound_frame_never_enters() {
    let template = Template::parse("PGM PARM(&A &B)\nDCL VAR(&A) TYPE(*INT)\nDCL VAR(&B) TYPE(*INT)\nCHGVAR VAR(&A) VALUE(1)\nCHGVAR VAR(&B) VALUE(&A + 1)\nENDPGM").unwrap();
    for foreign in [false, true] {
        assert_eq!(crate::execution_witness::current_checkpoint(), None);
        let mut port = Port {
            scope: Scope::new(),
            depth: 0,
            entered: 0,
            rejected: false,
            unobserved: 0,
        };
        let scope = if foreign {
            Scope::new()
        } else {
            port.scope.clone()
        };
        let mut frame = CallerFrame::new(scope);
        frame.define("&X", Width::Int4, 7).unwrap();
        let mut host = Authority {
            remaining: 100,
            effects: 0,
        };
        let result = resource::execute_checked(
            &mut port,
            &mut host,
            &mut frame,
            &template,
            &arguments("&X &X").unwrap(),
            Authority::check,
        );
        if foreign {
            assert!(matches!(
                result,
                Err(ExecuteError::Local(Fault::ForeignScope))
            ));
            assert_eq!(frame.value("&X").unwrap(), 7);
            assert_eq!(host.remaining, 100);
        } else {
            result.unwrap();
            assert_eq!(frame.value("&X").unwrap(), 2);
        }
        assert_eq!(port.depth, 0);
        assert_eq!(port.rejected, foreign);
        assert_eq!(port.entered, usize::from(!foreign));
    }
}
