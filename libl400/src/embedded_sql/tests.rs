//! Synthetic protocol/backend, not a database engine. All dispatch stays in process.
use super::{wire::*, *};
use l400_rpg_frontend::sql::SqlProgram;
use session::{Effect, Session, SqlState, Transaction, TransactionState};
use std::{
    cell::RefCell,
    collections::{BTreeMap, VecDeque},
    rc::Rc,
};
struct Mem {
    state: Tx,
    usable: bool,
    events: Vec<String>,
    queries: Vec<Query>,
    replies: VecDeque<Result<Reply, Fault>>,
    metadata_lost_after_execute: bool,
}
impl Default for Mem {
    fn default() -> Self {
        Self {
            state: Tx::Idle,
            usable: true,
            events: vec![],
            queries: vec![],
            replies: VecDeque::new(),
            metadata_lost_after_execute: false,
        }
    }
}
impl Backend for Mem {
    fn transaction_state(&mut self) -> Result<Tx, Fault> {
        if self.metadata_lost_after_execute && self.events.iter().any(|e| e == "execute") {
            return Err(Fault::unknown("synthetic metadata failure"));
        }
        Ok(self.state)
    }
    fn usable(&self) -> bool {
        self.usable
    }
    fn execute(&mut self, q: &Query) -> Result<Reply, Fault> {
        self.events.push("execute".into());
        self.queries.push(q.clone());
        let r = self
            .replies
            .pop_front()
            .unwrap_or(Ok(Reply::Command { affected_rows: 1 }));
        if r.is_err() && self.state == Tx::Active {
            self.state = Tx::Failed;
        }
        r
    }
    fn transaction(&mut self, c: Control) -> Result<(), Fault> {
        self.events.push(format!("{c:?}"));
        self.state = if c == Control::Begin {
            Tx::Active
        } else {
            Tx::Idle
        };
        Ok(())
    }
    fn open(&mut self, n: &str, q: &Query) -> Result<usize, Fault> {
        self.events.push(format!("open:{n}"));
        self.queries.push(q.clone());
        Ok(q.columns.max(1))
    }
    fn fetch(&mut self, n: &str, c: usize, _: &Bounds) -> Result<Reply, Fault> {
        self.events.push(format!("fetch:{n}"));
        self.replies.pop_front().unwrap_or(Ok(Reply::Rows {
            columns: c,
            rows: vec![],
        }))
    }
    fn close(&mut self, n: &str) -> Result<(), Fault> {
        self.events.push(format!("close:{n}"));
        Ok(())
    }
}
type Shared = Rc<RefCell<(Server, Mem)>>;
struct Loop(Shared);
impl Transport for Loop {
    fn exchange(&mut self, r: &Request) -> Result<Envelope, String> {
        let encoded = encode(r).map_err(|e| e.message)?;
        let decoded = decode(&encoded).map_err(|e| e.message)?;
        let mut x = self.0.borrow_mut();
        let (s, b) = &mut *x;
        let reply = s.dispatch(b, decoded);
        decode(&encode(&reply).map_err(|e| e.message)?).map_err(|e| e.message)
    }
}
fn setup() -> (Session<JobDriver<Loop>>, Shared) {
    let shared = Rc::new(RefCell::new((Server::default(), Mem::default())));
    let d = JobDriver::new(Loop(shared.clone())).unwrap();
    (Session::new(d), shared)
}
fn program(body: &str) -> SqlProgram {
    SqlProgram::precompile(&format!("**free\ndcl-s Text char(8) inz('Keep');\ndcl-s Price packed(8:2) inz(12.50);\ndcl-s N int(5) inz(-1);\n{body}")).unwrap()
}
#[test]
fn parameters_nulls_and_exact_decimals_survive_same_job_transport_without_interpolation() {
    let p = program("exec sql insert into fixture values(:Text,:Price :N);");
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    f.set("Text", "x';--").unwrap();
    let (mut s, shared) = setup();
    let c = s.run(p.statements()[0], &mut f).unwrap();
    assert_eq!(c.state, SqlState::SUCCESS);
    let x = shared.borrow();
    assert_eq!(x.1.events, ["execute"]);
    let q = &x.1.queries[0];
    assert!(!q.sql.contains("x';--"));
    assert!(q.sql.contains("$1::text") && q.sql.contains("$2::text"));
    assert_eq!(q.parameters, [Some("x';--   ".into()), None]);
}
#[test]
fn backend_sqlstate_failed_transaction_and_explicit_rollback_are_preserved() {
    let p = program("exec sql delete from fixture where amount=:Price;");
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut s, shared) = setup();
    s.transaction(Transaction::Begin).unwrap();
    shared.borrow_mut().1.replies.push_back(Err(Fault {
        state: Some("23505".into()),
        origin: "Backend".into(),
        effect: "ServerReported".into(),
        message: "synthetic uniqueness failure".into(),
    }));
    let e = s.run(p.statements()[0], &mut f).unwrap_err();
    assert_eq!(e.state.unwrap().as_str(), "23505");
    assert_eq!(e.effect, Effect::ServerReported);
    assert_eq!(s.transaction_state(), TransactionState::Failed);
    assert_eq!(
        s.transaction(Transaction::Commit).unwrap_err().effect,
        Effect::NotSent
    );
    s.transaction(Transaction::Rollback).unwrap();
    assert_eq!(shared.borrow().1.events, ["Begin", "execute", "Rollback"]);
}
#[test]
fn scoped_cursors_do_not_collide_and_drop_adds_no_controls() {
    let p = program("exec sql select name,price into :Text,:Price :N from fixture;");
    let (mut s, shared) = setup();
    s.transaction(Transaction::Begin).unwrap();
    let c = s
        .open_cursor(p.statements()[0], &p.host_frame(&BTreeMap::new()).unwrap())
        .unwrap();
    let mut second = Session::new(JobDriver::new(Loop(shared.clone())).unwrap());
    let c2 = second
        .open_cursor(p.statements()[0], &p.host_frame(&BTreeMap::new()).unwrap())
        .unwrap();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    shared.borrow_mut().1.replies.push_back(Ok(Reply::Rows {
        columns: 2,
        rows: vec![vec![Some("Next".into()), None]],
    }));
    s.fetch_next(&c, &mut f).unwrap();
    assert_eq!(f.text("N").unwrap(), "-1");
    second.close_cursor(&c2).unwrap();
    let n = shared.borrow().1.events.len();
    drop(s);
    drop(c);
    assert_eq!(shared.borrow().1.events.len(), n);
    let x = shared.borrow();
    assert!(x.1.events[1].starts_with("open:l400_cobsql_1_"));
    assert!(x.1.events[2].starts_with("open:l400_cobsql_2_"));
}
#[test]
fn malformed_scope_version_cursor_and_payload_have_no_business_effect() {
    let mut server = Server::default();
    let mut b = Mem::default();
    for r in [
        Request {
            version: 999,
            scope: 1,
            operation: Op::Transaction(Control::Begin),
        },
        Request {
            version: VERSION,
            scope: 200,
            operation: Op::Transaction(Control::Begin),
        },
        Request {
            version: VERSION,
            scope: 0,
            operation: Op::Transaction(Control::Begin),
        },
    ] {
        assert!(server.dispatch(&mut b, r).result.is_err());
    }
    assert!(b.events.is_empty());
    for c in [
        "x",
        "l400_sql_cursor_0",
        "l400_sql_cursor_01",
        "l400_sql_cursor_1\";COMMIT",
    ] {
        assert!(cursor(c).is_err());
    }
    assert!(decode::<Request>(r#"{"version":1,"scope":0,"operation":"Status","uid":1}"#).is_err());
    assert!(decode::<Request>(&"x".repeat(MAX_WIRE + 1)).is_err());
}
struct Bad {
    calls: Rc<RefCell<usize>>,
    bad_fault: bool,
}
impl Transport for Bad {
    fn exchange(&mut self, r: &Request) -> Result<Envelope, String> {
        *self.calls.borrow_mut() += 1;
        let status = matches!(r.operation, Op::Status);
        Ok(Envelope {
            version: if status || self.bad_fault {
                VERSION
            } else {
                999
            },
            scope: 1,
            backend: BACKEND.into(),
            transaction: Tx::Idle,
            usable: true,
            result: if status {
                Ok(Reply::Status)
            } else if self.bad_fault {
                Err(Fault {
                    state: Some("bad".into()),
                    origin: "Backend".into(),
                    effect: "ServerReported".into(),
                    message: "invalid SQLSTATE fixture".into(),
                })
            } else {
                Ok(Reply::Command { affected_rows: 1 })
            },
        })
    }
}
#[test]
fn malformed_response_or_error_state_is_terminal_and_never_replayed() {
    for bad_fault in [false, true] {
        let calls = Rc::new(RefCell::new(0));
        let mut s = Session::new(
            JobDriver::new(Bad {
                calls: calls.clone(),
                bad_fault,
            })
            .unwrap(),
        );
        let p = program("exec sql delete from fixture;");
        let mut f = p.host_frame(&BTreeMap::new()).unwrap();
        assert_eq!(
            s.run(p.statements()[0], &mut f).unwrap_err().effect,
            Effect::Unknown
        );
        assert!(!s.is_usable());
        assert!(s.run(p.statements()[0], &mut f).is_err());
        assert_eq!(*calls.borrow(), 2);
    }
}
#[test]
fn oversized_result_stops_driver_without_partial_host_assignment() {
    let p = program("exec sql select name,price into :Text,:Price :N from fixture;");
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let before = f.text("Text").unwrap();
    let (mut s, shared) = setup();
    shared.borrow_mut().1.replies.push_back(Ok(Reply::Rows {
        columns: 2,
        rows: vec![vec![Some("x".repeat(5000)), Some("1.00".into())]],
    }));
    assert_eq!(
        s.run(p.statements()[0], &mut f).unwrap_err().effect,
        Effect::Unknown
    );
    assert_eq!(f.text("Text").unwrap(), before);
    assert!(!s.is_usable());
    assert_eq!(shared.borrow().1.events, ["execute"]);
}
#[test]
fn entry_validates_source_before_transport_and_never_invents_cleanup() {
    let shared = Rc::new(RefCell::new((Server::default(), Mem::default())));
    assert!(
        run_with_transport("bad", "CSQL", Loop(shared.clone()), |_| panic!(
            "invalid source must not call entry"
        ))
        .is_err()
    );
    assert_eq!(shared.borrow().0.issued_for_test(), 0);
    let r = run_with_transport(
        include_str!("../../../rpg_frontend/examples/sql_producer.cob"),
        "CPROD",
        Loop(shared.clone()),
        |p| {
            assert!(!p.is_null());
            27
        },
    )
    .unwrap();
    assert_eq!(r.returned, 27);
    assert!(r.local_errors.is_empty());
    assert!(shared.borrow().1.events.is_empty());
}
#[test]
fn ffi_rejects_invalid_spans_before_any_context_or_entry() {
    let n =
        unsafe { super::entry::l400_cobsql_run_v1(std::ptr::null(), 0, std::ptr::null(), 0, None) };
    assert_eq!(n, 1);
    assert_eq!(crate::ffi::l400_last_cpf_code(), 1);
    crate::ffi::clear_last_cpf();
}

#[test]
fn bind_argument_roundtrip_keeps_quotes_parentheses_and_parameters_separate() {
    let q = Query {
        sql: "SELECT ($1::text) -- literal ')'".into(),
        parameters: vec![Some("O'Neil (x)\\\"".into()), None],
        rows: true,
        columns: 1,
        bounds: Bounds {
            columns: 2,
            cell_bytes: 100,
            result_bytes: 1024,
        },
    };
    let r = Request {
        version: VERSION,
        scope: 7,
        operation: Op::Execute(q),
    };
    let args = arguments(&r).unwrap();
    crate::cl::validate_arguments(&args).unwrap();
    let f = crate::cl::parse_fields(&args.join(" ")).unwrap();
    assert_eq!(f.len(), 1);
    let decoded: Request = decode(&f["BIND"]).unwrap();
    let Op::Execute(q) = decoded.operation else {
        panic!("execute expected")
    };
    assert_eq!(q.parameters, [Some("O'Neil (x)\\\"".into()), None]);
    assert_eq!(decoded.scope, 7);
}
struct WrongControl {
    calls: Rc<RefCell<usize>>,
}
impl Transport for WrongControl {
    fn exchange(&mut self, r: &Request) -> Result<Envelope, String> {
        *self.calls.borrow_mut() += 1;
        Ok(Envelope {
            version: VERSION,
            scope: 1,
            backend: BACKEND.into(),
            transaction: Tx::Idle,
            usable: true,
            result: Ok(if matches!(r.operation, Op::Status) {
                Reply::Status
            } else {
                Reply::Command { affected_rows: 0 }
            }),
        })
    }
}
#[test]
fn control_acknowledgement_cannot_claim_begin_without_actual_active_state() {
    let calls = Rc::new(RefCell::new(0));
    let mut s = Session::new(
        JobDriver::new(WrongControl {
            calls: calls.clone(),
        })
        .unwrap(),
    );
    let e = s.transaction(Transaction::Begin).unwrap_err();
    assert_eq!(e.effect, Effect::Unknown);
    assert!(!s.is_usable());
    assert!(s.transaction(Transaction::Rollback).is_err());
    assert_eq!(*calls.borrow(), 2);
}
#[test]
fn external_transaction_end_invalidates_cursor_without_advancing_or_reopening() {
    let p = program("exec sql select name into :Text from fixture;");
    let (mut s, shared) = setup();
    s.transaction(Transaction::Begin).unwrap();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let c = s.open_cursor(p.statements()[0], &f).unwrap();
    let n = shared.borrow().1.events.len();
    shared.borrow_mut().1.state = Tx::Idle;
    let e = s.fetch_next(&c, &mut f).unwrap_err();
    assert_eq!(e.state, Some(SqlState::NO_TRANSACTION));
    assert_eq!(e.effect, Effect::NotSent);
    assert_eq!(shared.borrow().1.events.len(), n);
    assert_eq!(s.transaction_state(), TransactionState::Idle);
}

#[test]
fn uncertain_statement_result_cannot_be_hidden_by_a_successful_cobol_return() {
    let report = |effect| session::cobol::Report {
        returned: 0,
        steps: vec![session::cobol::Step {
            index: 0,
            result: Err(session::Failure::new(
                None,
                session::Origin::Transport,
                effect,
                "synthetic outcome",
            )),
        }],
        local_errors: vec![],
        open_cursors: BTreeMap::new(),
    };
    assert!(super::entry::program_result(report(Effect::Unknown)).is_err());
    assert_eq!(
        super::entry::program_result(report(Effect::ServerReported)).unwrap(),
        0
    );
}

struct InitialFailure;
impl Transport for InitialFailure {
    fn exchange(&mut self, _: &Request) -> Result<Envelope, String> {
        Ok(Envelope {
            version: VERSION,
            scope: 0,
            backend: BACKEND.into(),
            transaction: Tx::Unknown,
            usable: false,
            result: Err(Fault {
                state: Some("42501".into()),
                origin: "Backend".into(),
                effect: "ServerReported".into(),
                message: "synthetic initial metadata denial".into(),
            }),
        })
    }
}
#[test]
fn initial_metadata_error_preserves_sqlstate_without_fabricating_a_context() {
    let e = match JobDriver::new(InitialFailure) {
        Ok(_) => panic!("failure must not construct driver"),
        Err(e) => e,
    };
    assert_eq!(e.state.unwrap().as_str(), "42501");
    assert_eq!(e.effect, Effect::ServerReported);
}
#[test]
fn reported_statement_error_survives_metadata_loss_and_context_becomes_unavailable() {
    let p = program("exec sql delete from fixture;");
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut s, shared) = setup();
    let mut x = shared.borrow_mut();
    x.1.metadata_lost_after_execute = true;
    x.1.replies.push_back(Err(Fault {
        state: Some("23505".into()),
        origin: "Backend".into(),
        effect: "ServerReported".into(),
        message: "synthetic statement failure".into(),
    }));
    drop(x);
    let e = s.run(p.statements()[0], &mut f).unwrap_err();
    assert_eq!(e.state.unwrap().as_str(), "23505");
    assert_eq!(e.effect, Effect::ServerReported);
    assert!(!s.is_usable());
    assert_eq!(s.transaction_state(), TransactionState::Unknown);
    assert!(s.run(p.statements()[0], &mut f).is_err());
    assert_eq!(shared.borrow().1.events, ["execute"]);
}

#[test]
fn external_portal_observation_removes_only_owned_closed_handles_and_never_adopts() {
    let mut server = Server::default();
    let mut mem = Mem::default();
    let status = |scope, operation| Request {
        version: VERSION,
        scope,
        operation,
    };
    let a = server.dispatch(&mut mem, status(0, Op::Status)).scope;
    let b = server.dispatch(&mut mem, status(0, Op::Status)).scope;
    server
        .dispatch(&mut mem, status(a, Op::Transaction(Control::Begin)))
        .result
        .unwrap();
    let q = Query {
        sql: "select n from synthetic".into(),
        parameters: vec![],
        rows: true,
        columns: 1,
        bounds: Bounds {
            columns: 1,
            cell_bytes: 4096,
            result_bytes: 131072,
        },
    };
    for scope in [a, b] {
        server
            .dispatch(
                &mut mem,
                status(
                    scope,
                    Op::Open {
                        cursor: "l400_sql_cursor_1".into(),
                        query: q.clone(),
                    },
                ),
            )
            .result
            .unwrap();
    }
    let before = mem.events.len();
    let live = [
        format!("l400_cobsql_{b}_1"),
        format!("l400_cobsql_{a}_999"),
        "unowned_portal".into(),
    ]
    .into_iter()
    .collect();
    assert!(
        server
            .observe_command(a, Tx::Active, Some(&live))
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        server.observe_command(b, Tx::Active, Some(&live)).unwrap(),
        ["l400_sql_cursor_1"]
    );
    assert!(server.observe_command(0, Tx::Active, Some(&live)).is_err());
    assert!(
        server
            .observe_command(b + 1, Tx::Active, Some(&live))
            .is_err()
    );
    assert!(
        server
            .observe_command(b, Tx::Idle, None)
            .unwrap()
            .is_empty()
    );
    assert_eq!(mem.events.len(), before); // metadata only, never closes any portal
    assert_eq!(server.issued_for_test(), b);
}

#[test]
fn cursor_declaration_without_into_accepts_bounded_open_schema_then_checks_fetch_schema() {
    let p = program(
        "exec sql declare C cursor for select amount from fixture;exec sql open C;exec sql fetch C into :Price :N;exec sql close C;",
    );
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut session, shared) = setup();
    session.transaction(Transaction::Begin).unwrap();
    shared.borrow_mut().1.replies.push_back(Ok(Reply::Rows {
        columns: 1,
        rows: vec![vec![None]],
    }));
    let mut bound = session.bind_program(&p);
    bound.step(0, &mut f).unwrap();
    bound.step(1, &mut f).unwrap();
    bound.step(2, &mut f).unwrap();
    bound.step(3, &mut f).unwrap();
    assert_eq!(f.text("Price").unwrap(), "12.50");
    assert_eq!(f.text("N").unwrap(), "-1");
    assert_eq!(shared.borrow().1.queries[0].columns, 0);
}
