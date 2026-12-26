//! Full Context/manager consumer. Requires a fresh core test executable;
//! isolated Budget/engine tests cannot qualify this module.
use super::*;
use crate::compiler::{cl_dynamic as cl, cl_plan::Host};

struct Effects<'a> {
    state: &'a mut State,
    fail: bool,
}
impl Host for Effects<'_> {
    type Error = &'static str;
    fn run_sql(&mut self, _: &str) -> Result<(), Self::Error> {
        Err("This fixture does not qualify the service SQL effect binding")
    }
    fn send_message(&mut self, _: &str) -> Result<(), Self::Error> {
        self.state.entries += 1;
        if self.fail {
            Err("synthetic uncertain message effect")
        } else {
            Ok(())
        }
    }
}
fn entry(
    s: &mut State,
    args: &mut Arguments<'_>,
    context: &mut Context<'_, '_, State>,
) -> Result<Option<String>, String> {
    let mode = args.get(0)?.parse::<u8>().unwrap();
    let template = cl::Template::parse("PGM PARM(&N)\nDCL VAR(&N) TYPE(*INT)\nDOWHILE COND(&N GT 0)\nSNDPGMMSG MSG('one')\nCHGVAR VAR(&N) VALUE(&N - 1)\nENDDO\nENDPGM").unwrap();
    for _ in 0..if mode == 2 { 3 } else { 2 } {
        let mut frame = context.cl_frame().map_err(|e| e.to_string())?;
        frame.define("&X", cl::Width::Int4, 2).unwrap();
        let result = context.execute_cl(
            &mut Effects {
                state: s,
                fail: mode == 1,
            },
            &mut frame,
            &template,
            &cl::arguments("&X").unwrap(),
        );
        if result.is_err() {
            // Deliberate producer catch: shared rejection must block copy-out.
            args.set(1, "99.00".into())?;
            return Ok(Some("99".into()));
        }
        assert_eq!(frame.value("&X").unwrap(), 0);
    }
    args.set(1, "4.00".into())?;
    Ok(Some(s.entries.to_string()))
}
fn setup(f: &Fixture) -> (Binder<State>, Descriptor) {
    let r = registration("CL", vec![], sql_requirements(), entry);
    let d = r.descriptor().clone();
    install(f, "CL", &r.artifact().unwrap(), "own-cl");
    (Binder::new(2, 8, vec![r]).unwrap(), d)
}
#[test]
fn actual_resource_context_borrows_job_identity_quota_and_transaction() {
    let f = Fixture::new();
    let (b, d) = setup(&f);
    let owner = f.owner(0);
    let job = b.open(&owner).unwrap();
    let lock = RwLock::new(());
    let graph = Graph::link(&b, &owner, &job, &lock, "APP/CL", &d).unwrap();
    let (driver, trace) = Synthetic::new();
    let mut session = Session::new(driver);
    session.transaction(sql::Transaction::Begin).unwrap();
    let mut scope = Scope::new(&b, &owner, &job, &mut session, None).unwrap();
    let mut out = [165; 256];
    let n = graph
        .invoke_with_resources(
            &mut scope,
            &d.exports[0],
            &["0"],
            Limits {
                work: 512,
                calls: 3,
                depth: 4,
            },
            &mut out,
        )
        .unwrap();
    let reply: Reply = serde_json::from_slice(&out[..n]).unwrap();
    assert_eq!(reply.result.as_deref(), Some("4"));
    assert_eq!(
        scope.session().transaction_state(),
        sql::TransactionState::Active
    );
    assert_eq!(event_count(&trace), 1); // Only explicit outer BEGIN; no SQL effect.
    assert!(out[n..].iter().all(|b| *b == 165));
}
#[test]
fn caught_host_failure_and_actual_shared_call_exhaustion_withhold_copy_out() {
    for mode in ["1", "2"] {
        let f = Fixture::new();
        let (b, d) = setup(&f);
        let owner = f.owner(0);
        let job = b.open(&owner).unwrap();
        let lock = RwLock::new(());
        let graph = Graph::link(&b, &owner, &job, &lock, "APP/CL", &d).unwrap();
        let (driver, _) = Synthetic::new();
        let mut session = Session::new(driver);
        let mut scope = Scope::new(&b, &owner, &job, &mut session, None).unwrap();
        let mut out = [165; 256];
        assert!(
            graph
                .invoke_with_resources(
                    &mut scope,
                    &d.exports[0],
                    &[mode],
                    Limits {
                        work: 512,
                        calls: 3,
                        depth: 4
                    },
                    &mut out
                )
                .is_err()
        );
        assert_eq!(out, [165; 256]);
        assert_eq!(
            scope.session().transaction_state(),
            sql::TransactionState::Idle
        );
    }
}
