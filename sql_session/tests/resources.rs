//! Scripted protocol acknowledgements, not a database or a SQL interpreter.
use TransactionState::{Active, Failed, Idle, Unknown};
use l400_rpg_frontend::sql::{HostType, SqlProgram};
use l400_sql_session::{
    CursorName, Driver, Effect, Failure, Limits, Origin, Reply, Request, Session, SqlState,
    Transaction, TransactionState,
};
use std::{
    cell::RefCell,
    collections::{BTreeMap, VecDeque},
    rc::Rc,
};

struct Step(&'static str, TransactionState, Result<Reply, Failure>);
#[derive(Debug)]
struct Event {
    op: String,
    sql: String,
    params: Vec<Option<String>>,
    columns: usize,
    bytes: usize,
}
struct Trace {
    state: TransactionState,
    steps: VecDeque<Step>,
    events: Vec<Event>,
}
struct Fixture(Rc<RefCell<Trace>>);
impl Fixture {
    fn step(
        &mut self,
        op: String,
        sql: String,
        params: Vec<Option<String>>,
        columns: usize,
        bytes: usize,
    ) -> Result<Reply, Failure> {
        let mut t = self.0.borrow_mut();
        let Step(expected, after, reply) =
            t.steps.pop_front().expect("unrequested protocol operation");
        assert_eq!(op.split(':').next().unwrap(), expected);
        t.events.push(Event {
            op,
            sql,
            params,
            columns,
            bytes,
        });
        t.state = after;
        reply
    }
}
impl Driver for Fixture {
    fn backend(&self) -> &str {
        "scripted contract; NO SQL ENGINE"
    }
    fn placeholder(&self, n: usize, _: HostType) -> Result<String, Failure> {
        Ok(format!("?slot{n}"))
    }
    fn transaction_state(&self) -> TransactionState {
        self.0.borrow().state
    }
    fn execute(&mut self, r: Request<'_>) -> Result<Reply, Failure> {
        self.step(
            "execute".into(),
            r.query.into(),
            r.parameters.iter().map(|p| p.text.clone()).collect(),
            r.expected_columns,
            r.limits.result_bytes,
        )
    }
    fn transaction(&mut self, op: Transaction) -> Result<(), Failure> {
        self.step(format!("{op:?}"), String::new(), vec![], 0, 0)
            .map(|_| ())
    }
    fn open_cursor(&mut self, name: CursorName, r: Request<'_>) -> Result<(), Failure> {
        self.step(
            format!("open:{name}"),
            r.query.into(),
            r.parameters.iter().map(|p| p.text.clone()).collect(),
            r.expected_columns,
            r.limits.result_bytes,
        )
        .map(|_| ())
    }
    fn fetch_cursor(
        &mut self,
        name: CursorName,
        columns: usize,
        limits: Limits,
    ) -> Result<Reply, Failure> {
        self.step(
            format!("fetch:{name}"),
            String::new(),
            vec![],
            columns,
            limits.result_bytes,
        )
    }
    fn close_cursor(&mut self, name: CursorName) -> Result<(), Failure> {
        self.step(format!("close:{name}"), String::new(), vec![], 0, 0)
            .map(|_| ())
    }
}
fn ok(op: &'static str, state: TransactionState) -> Step {
    Step(op, state, Ok(Reply::Command { affected_rows: 0 }))
}
fn rows(cells: &[Option<&str>]) -> Step {
    Step(
        "fetch",
        Active,
        Ok(Reply::Rows {
            columns: cells.len(),
            rows: vec![cells.iter().map(|s| s.map(str::to_owned)).collect()],
        }),
    )
}
fn fixture(state: TransactionState, steps: Vec<Step>) -> (Session<Fixture>, Rc<RefCell<Trace>>) {
    let t = Rc::new(RefCell::new(Trace {
        state,
        steps: steps.into(),
        events: vec![],
    }));
    (Session::new(Fixture(t.clone())), t)
}
fn program() -> SqlProgram {
    SqlProgram::precompile("**free\ndcl-s Filter int(5) inz(1);\ndcl-s N int(5) inz(7);\ndcl-s NullFlag int(5);\nexec sql select n into :N :NullFlag from synthetic where n >= :Filter;").unwrap()
}
fn error(state: &str, effect: Effect) -> Failure {
    Failure::new(
        Some(SqlState::parse(state).unwrap()),
        Origin::Backend,
        effect,
        "synthetic protocol error, not server execution",
    )
}
#[test]
fn explicit_begin_open_fetch_null_eof_close_commit_sequence() {
    let p = program();
    let plan = p.statements()[0];
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut s, t) = fixture(
        Idle,
        vec![
            ok("Begin", Active),
            ok("open", Active),
            rows(&[Some("2")]),
            rows(&[None]),
            Step(
                "fetch",
                Active,
                Ok(Reply::Rows {
                    columns: 1,
                    rows: vec![],
                }),
            ),
            ok("close", Active),
            ok("Commit", Idle),
        ],
    );
    assert_eq!(s.open_cursor(plan, &f).unwrap_err().effect, Effect::NotSent);
    assert_eq!(
        s.transaction(Transaction::Begin).unwrap().transaction,
        Active
    );
    let cursor = s.open_cursor(plan, &f).unwrap();
    f.set("Filter", "99").unwrap(); // Parameters must remain those captured at OPEN.
    assert_eq!(s.fetch_next(&cursor, &mut f).unwrap().rows_assigned, 1);
    assert_eq!(f.text("N").unwrap(), "2");
    s.fetch_next(&cursor, &mut f).unwrap();
    assert_eq!(f.text("N").unwrap(), "2");
    assert_eq!(f.text("NullFlag").unwrap(), "-1");
    assert_eq!(
        s.fetch_next(&cursor, &mut f).unwrap().state,
        SqlState::NO_DATA
    );
    assert_eq!(f.text("NullFlag").unwrap(), "-1");
    s.close_cursor(&cursor).unwrap();
    assert_eq!(
        s.fetch_next(&cursor, &mut f).unwrap_err().state,
        Some(SqlState::CURSOR)
    );
    s.transaction(Transaction::Commit).unwrap();
    assert_eq!(s.transaction_state(), Idle);
    let t = t.borrow();
    assert!(t.steps.is_empty());
    assert_eq!(t.events.len(), 7);
    assert_eq!(t.events[1].params, [Some("1".into())]);
    assert!(t.events[1].sql.contains("?slot1"));
    assert!(!t.events[1].sql.contains("INTO"));
    assert!(t.events[2].params.is_empty());
    assert_eq!(t.events[2].columns, 1);
    assert_eq!(t.events[2].bytes, 131072);
    assert_eq!(t.events[1].op, "open:l400_sql_cursor_1");
}
#[test]
fn nested_begin_and_idle_end_are_not_dispatched() {
    let (mut s, t) = fixture(Idle, vec![ok("Begin", Active), ok("Rollback", Idle)]);
    for op in [Transaction::Commit, Transaction::Rollback] {
        assert_eq!(
            s.transaction(op).unwrap_err().state,
            Some(SqlState::NO_TRANSACTION)
        );
    }
    s.transaction(Transaction::Begin).unwrap();
    assert_eq!(
        s.transaction(Transaction::Begin).unwrap_err().state,
        Some(SqlState::ACTIVE_TRANSACTION)
    );
    s.transaction(Transaction::Rollback).unwrap();
    assert_eq!(t.borrow().events.len(), 2);
}
#[test]
fn failed_transaction_requires_explicit_rollback_and_invalidates_handles() {
    let p = program();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut s, t) = fixture(
        Active,
        vec![
            ok("open", Active),
            Step("fetch", Failed, Err(error("22012", Effect::ServerReported))),
            ok("Rollback", Idle),
        ],
    );
    let c = s.open_cursor(p.statements()[0], &f).unwrap();
    let e = s.fetch_next(&c, &mut f).unwrap_err();
    assert_eq!(e.state.unwrap().as_str(), "22012");
    assert!(s.is_usable());
    assert_eq!(s.transaction_state(), Failed);
    assert_eq!(f.text("N").unwrap(), "7");
    assert_eq!(
        s.transaction(Transaction::Commit).unwrap_err().state,
        Some(SqlState::FAILED_TRANSACTION)
    );
    assert_eq!(
        s.fetch_next(&c, &mut f).unwrap_err().effect,
        Effect::NotSent
    );
    assert_eq!(s.close_cursor(&c).unwrap_err().effect, Effect::NotSent);
    assert_eq!(t.borrow().events.len(), 2);
    s.transaction(Transaction::Rollback).unwrap();
    assert_eq!(
        s.fetch_next(&c, &mut f).unwrap_err().state,
        Some(SqlState::CURSOR)
    );
    assert_eq!(t.borrow().events.len(), 3);
}
#[test]
fn commit_closes_all_no_hold_cursors_and_new_transaction_does_not_revive_them() {
    let p = program();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut s, t) = fixture(
        Active,
        vec![
            ok("open", Active),
            ok("Commit", Idle),
            ok("Begin", Active),
            ok("open", Active),
        ],
    );
    let c = s.open_cursor(p.statements()[0], &f).unwrap();
    s.transaction(Transaction::Commit).unwrap();
    s.transaction(Transaction::Begin).unwrap();
    assert_eq!(
        s.fetch_next(&c, &mut f).unwrap_err().state,
        Some(SqlState::CURSOR)
    );
    s.open_cursor(p.statements()[0], &f).unwrap();
    assert_eq!(t.borrow().events[3].op, "open:l400_sql_cursor_2");
}
#[test]
fn cursor_handle_is_scoped_to_session_even_with_same_ordinal() {
    let p = program();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut a, _) = fixture(Active, vec![ok("open", Active)]);
    let c = a.open_cursor(p.statements()[0], &f).unwrap();
    let (mut b, t) = fixture(Active, vec![ok("open", Active)]);
    b.open_cursor(p.statements()[0], &f).unwrap();
    assert_eq!(
        b.fetch_next(&c, &mut f).unwrap_err().state,
        Some(SqlState::CURSOR)
    );
    assert_eq!(b.close_cursor(&c).unwrap_err().effect, Effect::NotSent);
    assert_eq!(t.borrow().events.len(), 1);
}
#[test]
fn conversion_failure_does_not_replay_or_revert_fetch_and_hosts_are_atomic() {
    let p = program();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut s, t) = fixture(
        Active,
        vec![
            ok("open", Active),
            rows(&[Some("32768")]),
            rows(&[Some("3")]),
        ],
    );
    let c = s.open_cursor(p.statements()[0], &f).unwrap();
    let e = s.fetch_next(&c, &mut f).unwrap_err();
    assert_eq!(
        (e.state, e.effect),
        (Some(SqlState::DATA), Effect::Completed)
    );
    assert_eq!(f.text("N").unwrap(), "7");
    assert_eq!(t.borrow().events.len(), 2);
    s.fetch_next(&c, &mut f).unwrap();
    assert_eq!(f.text("N").unwrap(), "3");
    assert_eq!(t.borrow().events.len(), 3);
}
#[test]
fn invalid_output_schema_is_rejected_before_cursor_advance() {
    let p = program();
    let f = p.host_frame(&BTreeMap::new()).unwrap();
    let other =
        SqlProgram::precompile("**free\ndcl-s X char(2);\nexec sql select 1 into :X;").unwrap();
    let mut bad = other.host_frame(&BTreeMap::new()).unwrap();
    let (mut s, t) = fixture(Active, vec![ok("open", Active)]);
    let c = s.open_cursor(p.statements()[0], &f).unwrap();
    assert_eq!(
        s.fetch_next(&c, &mut bad).unwrap_err().effect,
        Effect::NotSent
    );
    assert_eq!(t.borrow().events.len(), 1);
}
#[test]
fn unknown_outcome_stops_all_dispatch_without_automatic_end_or_replay() {
    let (mut s, t) = fixture(
        Active,
        vec![Step(
            "Commit",
            Unknown,
            Err(error("08006", Effect::Unknown)),
        )],
    );
    assert_eq!(
        s.transaction(Transaction::Commit).unwrap_err().effect,
        Effect::Unknown
    );
    assert!(!s.is_usable());
    for op in [
        Transaction::Commit,
        Transaction::Rollback,
        Transaction::Begin,
    ] {
        assert_eq!(s.transaction(op).unwrap_err().effect, Effect::NotSent);
    }
    drop(s);
    assert_eq!(t.borrow().events.len(), 1);
}
#[test]
fn acknowledged_wrong_state_is_protocol_failure_not_a_success() {
    let (mut s, t) = fixture(Idle, vec![ok("Begin", Idle)]);
    assert_eq!(
        s.transaction(Transaction::Begin).unwrap_err().effect,
        Effect::Unknown
    );
    assert!(!s.is_usable());
    assert_eq!(t.borrow().events.len(), 1);
}
#[test]
fn server_commit_rejection_is_preserved_without_automatic_rollback() {
    let (mut s, t) = fixture(
        Active,
        vec![Step(
            "Commit",
            Idle,
            Err(error("40001", Effect::ServerReported)),
        )],
    );
    let e = s.transaction(Transaction::Commit).unwrap_err();
    assert_eq!(e.state.unwrap().as_str(), "40001");
    assert_eq!(e.effect, Effect::ServerReported);
    assert_eq!(s.transaction_state(), Idle);
    assert!(s.is_usable());
    assert_eq!(t.borrow().events.len(), 1);
}
#[test]
fn unknown_driver_metadata_disables_resource_operations() {
    let p = program();
    let f = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut s, t) = fixture(Unknown, vec![]);
    assert_eq!(
        s.transaction(Transaction::Begin).unwrap_err().state,
        Some(SqlState::UNSUPPORTED)
    );
    assert_eq!(
        s.open_cursor(p.statements()[0], &f).unwrap_err().state,
        Some(SqlState::UNSUPPORTED)
    );
    assert!(t.borrow().events.is_empty());
}
#[test]
fn cursor_resources_are_bounded_and_close_returns_capacity() {
    let p = program();
    let f = p.host_frame(&BTreeMap::new()).unwrap();
    let mut steps: Vec<_> = (0..64).map(|_| ok("open", Active)).collect();
    steps.extend([ok("close", Active), ok("open", Active)]);
    let (mut s, t) = fixture(Active, steps);
    let first = s.open_cursor(p.statements()[0], &f).unwrap();
    for _ in 1..64 {
        s.open_cursor(p.statements()[0], &f).unwrap();
    }
    assert_eq!(
        s.open_cursor(p.statements()[0], &f).unwrap_err().state,
        Some(SqlState::LIMIT)
    );
    s.close_cursor(&first).unwrap();
    s.open_cursor(p.statements()[0], &f).unwrap();
    assert_eq!(t.borrow().events.len(), 66);
}
#[test]
fn dropping_handles_or_session_sends_no_implicit_close_commit_or_rollback() {
    let p = program();
    let f = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut s, t) = fixture(Active, vec![ok("open", Active)]);
    let c = s.open_cursor(p.statements()[0], &f).unwrap();
    drop(c);
    drop(s);
    assert_eq!(t.borrow().events.len(), 1);
}
#[test]
fn failed_open_is_not_registered_or_retried_and_dml_is_not_a_cursor() {
    let p = program();
    let f = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut s, t) = fixture(
        Active,
        vec![
            Step("open", Active, Err(error("42P03", Effect::ServerReported))),
            ok("open", Active),
        ],
    );
    assert!(s.open_cursor(p.statements()[0], &f).is_err());
    s.open_cursor(p.statements()[0], &f).unwrap();
    assert_eq!(t.borrow().events[1].op, "open:l400_sql_cursor_2");
    let p = SqlProgram::precompile(
        "**free\ndcl-s N int(5);\nexec sql delete from synthetic where n=:N;",
    )
    .unwrap();
    assert_eq!(
        s.open_cursor(p.statements()[0], &p.host_frame(&BTreeMap::new()).unwrap())
            .unwrap_err()
            .state,
        Some(SqlState::ARGUMENT)
    );
    assert_eq!(t.borrow().events.len(), 2);
}
