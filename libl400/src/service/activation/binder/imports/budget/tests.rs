//! Actual production Budget and CL adapter; owner/effect ports are models.
//! These do not replace the pending full Resource Context/manager consumer.
use super::*;
use crate::compiler::{cl_dynamic as cl, cl_plan::Host};
use cl::resource::{Error as BridgeError, JobPort};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
};

struct Port {
    identity: Rc<RefCell<Arc<()>>>,
    live: Rc<Cell<bool>>,
    budget: Budget,
}
impl Port {
    fn new(work: u64, calls: u32, depth: usize) -> Self {
        let mut budget = Budget::new(Limits { work, calls, depth }).unwrap();
        budget.enter(7).unwrap();
        Self {
            identity: Rc::new(RefCell::new(Arc::new(()))),
            live: Rc::new(Cell::new(true)),
            budget,
        }
    }
    fn scope(&self) -> cl::Scope {
        cl::Scope::from_identity(self.identity.borrow().clone())
    }
}
impl JobPort for Port {
    type Error = Error;
    fn identity(&mut self) -> Result<cl::Scope, Error> {
        // A failing port may fail before marking its own budget; wrapper must
        // still reject acceptance if the producer catches the returned error.
        if !self.live.get() {
            return Err(Error::OwnerChanged);
        }
        self.budget.work(1)?;
        Ok(self.scope())
    }
    fn enter(&mut self) -> Result<(), Error> {
        self.budget.enter_cl()
    }
    fn leave(&mut self) {
        assert!(self.budget.local_depth > 0);
        self.budget.local_depth -= 1;
    }
    fn reject(&mut self) {
        self.budget.rejected = true;
    }
}
struct Effects {
    events: Vec<String>,
    failure: Arc<()>,
    fail_sql: bool,
    revoke: Option<Rc<Cell<bool>>>,
    switch: Option<Rc<RefCell<Arc<()>>>>,
}
impl Default for Effects {
    fn default() -> Self {
        Self {
            events: vec![],
            failure: Arc::new(()),
            fail_sql: false,
            revoke: None,
            switch: None,
        }
    }
}
impl Host for Effects {
    type Error = Arc<()>;
    fn run_sql(&mut self, sql: &str) -> Result<(), Self::Error> {
        self.events.push(format!("SQL:{sql}"));
        if self.fail_sql {
            Err(self.failure.clone())
        } else {
            Ok(())
        }
    }
    fn send_message(&mut self, message: &str) -> Result<(), Self::Error> {
        self.events.push(format!("MSG:{message}"));
        if let Some(live) = &self.revoke {
            live.set(false);
        }
        if let Some(identity) = &self.switch {
            *identity.borrow_mut() = Arc::new(());
        }
        Ok(())
    }
}
#[test]
fn caught_preflight_failure_must_reject_shared_acceptance() {
    let mut p = Port::new(100, 8, 4);
    let mut frame = cl::CallerFrame::new(p.scope());
    p.live.set(false);
    let mut h = Effects::default();
    let t = cl::Template::parse("PGM\nRETURN\nENDPGM").unwrap();
    assert!(cl::resource::execute(&mut p, &mut h, &mut frame, &t, &[]).is_err());
    assert!(p.budget.check().is_err());
    assert_eq!(p.budget.local_depth, 0);
    assert!(h.events.is_empty());
}
#[test]
fn repeated_cl_calls_spend_the_actual_shared_calls_and_work_without_refund() {
    let mut p = Port::new(100, 3, 4);
    let mut f = cl::CallerFrame::new(p.scope());
    let mut h = Effects::default();
    let t = cl::Template::parse("PGM\nSNDPGMMSG MSG('one')\nENDPGM").unwrap();
    cl::resource::execute(&mut p, &mut h, &mut f, &t, &[]).unwrap();
    let work = p.budget.work;
    cl::resource::execute(&mut p, &mut h, &mut f, &t, &[]).unwrap();
    assert!(p.budget.work < work);
    assert_eq!(p.budget.calls, 0);
    assert_eq!(p.budget.stack, [7]);
    assert_eq!(p.budget.local_depth, 0);
    assert!(cl::resource::execute(&mut p, &mut h, &mut f, &t, &[]).is_err());
    assert_eq!(h.events, ["MSG:one", "MSG:one"]);
    assert!(p.budget.check().is_err());
}
#[test]
fn shared_depth_blocks_before_effect_and_failed_entry_never_leaks_a_frame() {
    let mut p = Port::new(100, 8, 1);
    let mut f = cl::CallerFrame::new(p.scope());
    let mut h = Effects::default();
    let t = cl::Template::parse("PGM\nSNDPGMMSG MSG('never')\nENDPGM").unwrap();
    assert!(cl::resource::execute(&mut p, &mut h, &mut f, &t, &[]).is_err());
    assert_eq!(p.budget.local_depth, 0);
    assert!(p.budget.rejected);
    assert!(h.events.is_empty());
}
#[test]
fn original_host_error_rejects_acceptance_but_preserves_alias_writes_and_prior_effects() {
    let mut p = Port::new(100, 8, 4);
    let mut f = cl::CallerFrame::new(p.scope());
    f.define("&X", cl::Width::Int4, 0).unwrap();
    let mut h = Effects {
        fail_sql: true,
        ..Effects::default()
    };
    let t = cl::Template::parse("PGM PARM(&A &B)\nDCL VAR(&A) TYPE(*INT)\nDCL VAR(&B) TYPE(*INT)\nCHGVAR VAR(&A) VALUE(2)\nCHGVAR VAR(&B) VALUE(&A + 1)\nSNDPGMMSG MSG('before')\nRUNSQL SQL('once')\nCHGVAR VAR(&A) VALUE(99)\nENDPGM").unwrap();
    match cl::resource::execute(&mut p, &mut h, &mut f, &t, &cl::arguments("&X &X").unwrap()) {
        Err(cl::ExecuteError::Host(BridgeError::Effect(e))) => assert!(Arc::ptr_eq(&e, &h.failure)),
        _ => panic!("original error required"),
    }
    assert_eq!(f.value("&X").unwrap(), 3);
    assert_eq!(h.events, ["MSG:before", "SQL:once"]);
    assert_eq!(p.budget.local_depth, 0);
    assert!(p.budget.check().is_err());
    assert!(
        cl::resource::execute(&mut p, &mut h, &mut f, &t, &cl::arguments("&X &X").unwrap())
            .is_err()
    );
    assert_eq!(h.events.len(), 2);
}
#[test]
fn late_owner_rejection_keeps_effect_and_withholds_later_writes() {
    let mut p = Port::new(100, 8, 4);
    let mut f = cl::CallerFrame::new(p.scope());
    f.define("&X", cl::Width::Int4, 7).unwrap();
    let mut h = Effects {
        revoke: Some(p.live.clone()),
        ..Effects::default()
    };
    let t = cl::Template::parse("PGM PARM(&N)\nDCL VAR(&N) TYPE(*INT)\nSNDPGMMSG MSG('effect')\nCHGVAR VAR(&N) VALUE(99)\nENDPGM").unwrap();
    assert!(matches!(
        cl::resource::execute(&mut p, &mut h, &mut f, &t, &cl::arguments("&X").unwrap()),
        Err(cl::ExecuteError::Host(BridgeError::Resource(
            Error::OwnerChanged
        )))
    ));
    assert_eq!(f.value("&X").unwrap(), 7);
    assert_eq!(h.events, ["MSG:effect"]);
    assert!(p.budget.rejected);
    assert_eq!(p.budget.local_depth, 0);
}
#[test]
fn job_identity_switch_after_effect_is_not_adopted() {
    let mut p = Port::new(100, 8, 4);
    let mut f = cl::CallerFrame::new(p.scope());
    let mut h = Effects {
        switch: Some(p.identity.clone()),
        ..Effects::default()
    };
    let t =
        cl::Template::parse("PGM\nSNDPGMMSG MSG('effect')\nRUNSQL SQL('never')\nENDPGM").unwrap();
    assert!(matches!(
        cl::resource::execute(&mut p, &mut h, &mut f, &t, &[]),
        Err(cl::ExecuteError::Host(BridgeError::IdentityChanged))
    ));
    assert_eq!(h.events, ["MSG:effect"]);
    assert!(p.budget.rejected);
    assert_eq!(p.budget.local_depth, 0);
}
#[test]
fn invalid_binding_releases_only_the_adapter_frame_and_rejects_shared_acceptance() {
    let mut p = Port::new(100, 8, 4);
    p.budget.local_depth = 1;
    let mut f = cl::CallerFrame::new(p.scope());
    let mut h = Effects::default();
    let t = cl::Template::parse("PGM PARM(&N)\nDCL VAR(&N) TYPE(*INT)\nENDPGM").unwrap();
    assert!(matches!(
        cl::resource::execute(&mut p, &mut h, &mut f, &t, &cl::arguments("3").unwrap()),
        Err(cl::ExecuteError::Local(cl::Fault::TypeMismatch))
    ));
    assert_eq!(p.budget.local_depth, 1);
    assert_eq!(p.budget.stack, [7]);
    assert!(p.budget.rejected);
    assert!(h.events.is_empty());
}
#[test]
fn budget_boundaries_zero_charge_and_reentry_keep_original_fail_closed_rules() {
    for l in [
        Limits {
            work: 0,
            calls: 1,
            depth: 1,
        },
        Limits {
            work: 1_000_001,
            calls: 1,
            depth: 1,
        },
        Limits {
            work: 1,
            calls: 4097,
            depth: 1,
        },
        Limits {
            work: 1,
            calls: 1,
            depth: 9,
        },
    ] {
        assert!(Budget::new(l).is_err());
    }
    for units in [0, 101] {
        let mut p = Port::new(100, 8, 4);
        assert!(p.budget.work(units).is_err());
        assert!(p.budget.work(1).is_err());
    }
    let mut p = Port::new(100, 8, 4);
    assert!(p.budget.enter(7).is_err());
    assert!(p.budget.rejected);
}

#[test]
fn pure_loop_consumes_the_real_shared_work_budget_before_the_local_ceiling() {
    let mut p = Port::new(15, 8, 4);
    let mut f = cl::CallerFrame::new(p.scope());
    let mut h = Effects::default();
    let t = cl::Template::parse("PGM\nDOWHILE COND(1 EQ 1)\nENDDO\nENDPGM").unwrap();
    assert!(matches!(
        cl::resource::execute(&mut p, &mut h, &mut f, &t, &[]),
        Err(cl::ExecuteError::Host(BridgeError::Resource(_)))
    ));
    assert_eq!(p.budget.work, 0);
    assert!(p.budget.rejected);
    assert_eq!(p.budget.local_depth, 0);
    assert!(h.events.is_empty());
}

#[test]
fn foreign_frame_never_spends_a_call_or_adopts_an_identity() {
    let mut p = Port::new(100, 8, 4);
    let mut f = cl::CallerFrame::new(cl::Scope::new());
    let mut h = Effects::default();
    let t = cl::Template::parse("PGM\nRETURN\nENDPGM").unwrap();
    assert!(matches!(
        cl::resource::execute(&mut p, &mut h, &mut f, &t, &[]),
        Err(cl::ExecuteError::Local(cl::Fault::ForeignScope))
    ));
    assert_eq!(p.budget.calls, 7);
    assert_eq!(p.budget.local_depth, 0);
    assert!(p.budget.rejected);
    assert!(h.events.is_empty());
}
