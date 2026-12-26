//! Compiled by the native integration test against the exact current runtime rlib.
//! Real GnuCOBOL body, Rust Session/JobDriver; in-memory wire replies, no database.
use l400::embedded_sql::{self, Context, Transport, wire::*};
use std::{cell::RefCell, rc::Rc};
unsafe extern "C" {
    fn COBSQLPRODUCER(context: *mut *const Context) -> i32;
    fn cob_init(argc: i32, argv: *mut *mut std::ffi::c_char);
}
struct Memory {
    fail: bool,
    events: Rc<RefCell<Vec<String>>>,
}
impl Transport for Memory {
    fn exchange(&mut self, r: &Request) -> Result<Envelope, String> {
        let r: Request = decode(&encode(r).unwrap()).unwrap();
        let result = match r.operation {
            Op::Status => {
                self.events.borrow_mut().push("Status".into());
                Ok(Reply::Status)
            }
            Op::Execute(q) => {
                self.events.borrow_mut().push("Execute".into());
                assert!(q.sql.contains("$1::text"));
                assert!(!q.sql.contains("9007199254740992.13"));
                assert_eq!(q.parameters, [Some("9007199254740992.13".into())]);
                if self.fail {
                    Err(Fault {
                        state: Some("23505".into()),
                        origin: "Backend".into(),
                        effect: "ServerReported".into(),
                        message: "synthetic uniqueness failure; no database".into(),
                    })
                } else {
                    Ok(Reply::Command { affected_rows: 1 })
                }
            }
            _ => {
                self.events.borrow_mut().push("unexpected".into());
                panic!("No implicit resource operations permitted")
            }
        };
        let reply = Envelope {
            version: VERSION,
            scope: 1,
            backend: BACKEND.into(),
            transaction: Tx::Idle,
            usable: true,
            result,
        };
        Ok(decode(&encode(&reply).unwrap()).unwrap())
    }
}
fn main() {
    unsafe {
        cob_init(0, std::ptr::null_mut());
    }
    for fail in [false, true] {
        let events = Rc::new(RefCell::new(vec![]));
        let report = embedded_sql::run_with_transport(
            include_str!("../../../rpg_frontend/examples/sql_producer.cob"),
            "CPROD",
            Memory {
                fail,
                events: events.clone(),
            },
            |context| {
                let mut borrowed = context;
                unsafe { COBSQLPRODUCER(&mut borrowed) }
            },
        )
        .unwrap();
        assert!(report.local_errors.is_empty(), "{:?}", report.local_errors);
        assert!(report.open_cursors.is_empty());
        assert_eq!(*events.borrow(), ["Status", "Execute"]);
        assert_eq!(report.steps.len(), 1);
        if fail {
            assert_eq!(report.returned, 7);
            let e = report.steps[0].result.as_ref().unwrap_err();
            assert_eq!(e.state.unwrap().as_str(), "23505");
        } else {
            assert_eq!(report.returned, 0);
            assert!(report.steps[0].result.is_ok());
        }
    }
    println!(
        "COBSQL_JOB_DRIVER_NATIVE_OK 9007199254740992.13; SQLSTATE23505; no implicit controls, no database"
    );
}
