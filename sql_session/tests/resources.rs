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

#[path = "resources/mixed.rs"]
mod mixed_lifecycle;

#[test]
fn debug_body_uses_same_session_cursor_null_sqlstate_and_explicit_commit_contract() {
    use l400_rpg_frontend::debug::{Command, Options, SiteKind, SqlStatus};
    let p = SqlProgram::precompile(include_str!("../../rpg_frontend/examples/debug_sql.rpgle"))
        .unwrap();
    let (mut s, t) = fixture(
        Idle,
        vec![
            ok("Begin", Active),
            ok("open", Active),
            rows(&[Some("2")]),
            rows(&[None]),
            rows(&[Some("5")]),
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
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let mut stops = vec![];
    let report = s
        .bind_program(&p)
        .debug_body(&mut f, None, Some("State"), &Options::default(), |stop| {
            stops.push(stop.clone());
            Command::StepInto
        })
        .unwrap();
    assert!(matches!(report.execution.status, SqlStatus::Completed));
    assert_eq!(report.completed.len(), 9);
    assert_eq!(t.borrow().events.len(), 8);
    assert!(t.borrow().steps.is_empty());
    assert_eq!(f.text("Total").unwrap(), "7.00");
    assert_eq!(f.text("State").unwrap(), "00000");
    assert_eq!(s.transaction_state(), Idle);
    assert!(stops.iter().any(|x| x.globals["STATE"].text == "02000"));
    assert!(
        stops.iter().any(
            |x| x.site.kind == SiteKind::Sql && x.site.procedure.as_deref() == Some("NEXTLINE")
        )
    );
}
#[test]
fn debug_end_before_fetch_preserves_active_cursor_and_adds_no_cleanup_on_handoff() {
    use l400_rpg_frontend::debug::{Breakpoint, Command, Options, SqlStatus};
    let source = include_str!("../../rpg_frontend/examples/debug_sql.rpgle");
    let p = SqlProgram::precompile(source).unwrap();
    let line = source
        .lines()
        .position(|s| s.contains("exec sql fetch"))
        .unwrap()
        + 1;
    let options = Options {
        stop_at_entry: false,
        breakpoints: vec![Breakpoint { line, column: None }],
        ..Options::default()
    };
    let (mut s, t) = fixture(Idle, vec![ok("Begin", Active), ok("open", Active)]);
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let mut binding = s.bind_program(&p);
    let report = binding
        .debug_body(&mut f, None, Some("State"), &options, |_| Command::Stop)
        .unwrap();
    assert!(matches!(report.execution.status, SqlStatus::Stopped));
    assert_eq!(report.completed.len(), 3);
    let handles = binding.into_cursors();
    assert_eq!(handles.len(), 1);
    assert_eq!(s.transaction_state(), Active);
    drop(handles);
    assert_eq!(t.borrow().events.len(), 2);
    assert!(t.borrow().steps.is_empty());
}
#[test]
fn debug_backend_failure_preserves_effect_sqlstate_and_active_resources_without_retry() {
    use l400_rpg_frontend::{
        debug::{Command, Options, SqlStatus},
        sql::BodyError,
    };
    let source = include_str!("../../rpg_frontend/examples/debug_sql.rpgle");
    let p = SqlProgram::precompile(source).unwrap();
    let line = source
        .lines()
        .position(|s| s.contains("exec sql fetch"))
        .unwrap()
        + 1;
    let (mut s, t) = fixture(
        Idle,
        vec![
            ok("Begin", Active),
            ok("open", Active),
            Step("fetch", Failed, Err(error("22012", Effect::ServerReported))),
        ],
    );
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let mut binding = s.bind_program(&p);
    let report = binding
        .debug_body(&mut f, None, Some("State"), &Options::default(), |_| {
            Command::StepInto
        })
        .unwrap();
    assert!(
        matches!(&report.execution.status,SqlStatus::Failed(BodyError::Sql{line:l,error:Failure{state:Some(code),effect:Effect::ServerReported,..},..}) if *l==line&&code.as_str()=="22012")
    );
    assert_eq!(f.text("State").unwrap(), "22012");
    assert_eq!(report.completed.len(), 3);
    assert_eq!(binding.into_cursors().len(), 1);
    assert_eq!(s.transaction_state(), Failed);
    assert_eq!(t.borrow().events.len(), 3);
}
#[test]
fn debug_bad_status_host_or_breakpoint_has_no_session_operations() {
    use l400_rpg_frontend::debug::{Breakpoint, Options};
    let p = SqlProgram::precompile(include_str!("../../rpg_frontend/examples/debug_sql.rpgle"))
        .unwrap();
    let (mut s, t) = fixture(Idle, vec![]);
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let mut binding = s.bind_program(&p);
    assert!(
        binding
            .debug_body(&mut f, None, Some("N"), &Options::default(), |_| panic!())
            .is_err()
    );
    let bad = Options {
        breakpoints: vec![Breakpoint {
            line: 999,
            column: None,
        }],
        ..Options::default()
    };
    assert!(
        binding
            .debug_body(&mut f, None, Some("State"), &bad, |_| panic!())
            .is_err()
    );
    assert!(t.borrow().events.is_empty());
    assert_eq!(f.text("State").unwrap(), "HELLO");
}
#[test]
fn debug_budget_failure_after_explicit_begin_does_not_end_transaction() {
    use l400_rpg_frontend::{
        ExecutionLimits,
        debug::{Options, SqlStatus},
        sql::BodyError,
    };
    let p = SqlProgram::precompile(include_str!("../../rpg_frontend/examples/debug_sql.rpgle"))
        .unwrap();
    let (mut s, t) = fixture(Idle, vec![ok("Begin", Active)]);
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let options = Options {
        stop_at_entry: false,
        limits: ExecutionLimits {
            steps: 2,
            ..Default::default()
        },
        ..Options::default()
    };
    let r = s
        .bind_program(&p)
        .debug_body(&mut f, None, Some("State"), &options, |_| panic!())
        .unwrap();
    assert!(matches!(
        r.execution.status,
        SqlStatus::Failed(BodyError::Rpg(_))
    ));
    assert_eq!(r.completed.len(), 2);
    assert_eq!(t.borrow().events.len(), 1);
    assert_eq!(s.transaction_state(), Active);
}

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

fn embedded_program(body: &str) -> SqlProgram {
    SqlProgram::precompile(&format!("**free\ndcl-s N int(5) inz(7);\ndcl-s Filter int(5) inz(1);\ndcl-s Text char(8) inz('Keep');\ndcl-s Flag int(5);\n{body}")).unwrap()
}
#[test]
fn source_instructions_drive_explicit_cursor_null_eof_and_commit_protocol() {
    use l400_sql_session::StepCompletion as C;
    let p = embedded_program(
        "exec sql declare c cursor for select n from synthetic where n>=:Filter;exec sql begin;exec sql open c;exec sql fetch next from c into :N :Flag;exec sql close c;exec sql commit;",
    );
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut s, t) = fixture(
        Idle,
        vec![
            ok("Begin", Active),
            ok("open", Active),
            rows(&[Some("3")]),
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
    let mut b = s.bind_program(&p);
    assert!(t.borrow().events.is_empty());
    assert!(matches!(b.step(0, &mut f).unwrap(), C::Declared { .. }));
    assert!(t.borrow().events.is_empty());
    assert!(matches!(b.step(1, &mut f).unwrap(), C::Transaction(_)));
    assert!(matches!(b.step(2, &mut f).unwrap(), C::Opened { .. }));
    f.set("Filter", "99").unwrap();
    assert!(matches!(b.step(3, &mut f).unwrap(), C::Fetched(_)));
    assert_eq!(f.text("N").unwrap(), "3");
    b.step(3, &mut f).unwrap();
    assert_eq!(f.text("N").unwrap(), "3");
    assert_eq!(f.text("Flag").unwrap(), "-1");
    let C::Fetched(done) = b.step(3, &mut f).unwrap() else {
        panic!()
    };
    assert_eq!(done.state, SqlState::NO_DATA);
    b.step(4, &mut f).unwrap();
    b.step(5, &mut f).unwrap();
    assert!(b.into_cursors().is_empty());
    let t = t.borrow();
    assert_eq!(t.events.len(), 7);
    assert!(t.steps.is_empty());
    assert_eq!(t.events[1].params, [Some("1".into())]);
    assert!(t.events[1].sql.contains("?slot1"));
    assert!(!t.events[1].sql.to_ascii_uppercase().contains("INTO"));
}
#[test]
fn fetch_uses_each_source_into_schema_and_not_declaration_outputs() {
    let p = embedded_program(
        "exec sql declare c cursor for select n from synthetic;exec sql open c;exec sql fetch c into :N;exec sql fetch c into :Text;",
    );
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut s, t) = fixture(
        Active,
        vec![
            ok("open", Active),
            rows(&[Some("2")]),
            rows(&[Some("Second")]),
        ],
    );
    let mut b = s.bind_program(&p);
    b.step(1, &mut f).unwrap();
    b.step(2, &mut f).unwrap();
    b.step(3, &mut f).unwrap();
    assert_eq!(f.text("N").unwrap(), "2");
    assert_eq!(f.text("Text").unwrap(), "Second  ");
    assert_eq!(t.borrow().events.len(), 3);
}
#[test]
fn duplicate_open_closed_fetch_and_invalid_index_do_not_send_commands() {
    let p = embedded_program(
        "exec sql declare c cursor for select 1;exec sql open c;exec sql fetch c into :N;exec sql close c;",
    );
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut s, t) = fixture(Active, vec![ok("open", Active), ok("close", Active)]);
    let mut b = s.bind_program(&p);
    assert_eq!(b.step(2, &mut f).unwrap_err().state, Some(SqlState::CURSOR));
    b.step(1, &mut f).unwrap();
    assert_eq!(b.step(1, &mut f).unwrap_err().effect, Effect::NotSent);
    assert_eq!(
        b.step(99, &mut f).unwrap_err().state,
        Some(SqlState::ARGUMENT)
    );
    b.step(3, &mut f).unwrap();
    assert_eq!(b.step(2, &mut f).unwrap_err().effect, Effect::NotSent);
    assert_eq!(t.borrow().events.len(), 2);
}
#[test]
fn named_cursor_reopens_after_explicit_transaction_end_without_reviving_old_handle() {
    let p = embedded_program(
        "exec sql declare c cursor for select 1;exec sql open c;exec sql commit;exec sql begin;exec sql fetch c into :N;",
    );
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
    let mut b = s.bind_program(&p);
    b.step(1, &mut f).unwrap();
    b.step(2, &mut f).unwrap();
    b.step(3, &mut f).unwrap();
    assert_eq!(b.step(4, &mut f).unwrap_err().state, Some(SqlState::CURSOR));
    b.step(1, &mut f).unwrap();
    assert_eq!(t.borrow().events[3].op, "open:l400_sql_cursor_2");
}
#[test]
fn source_commit_in_failed_transaction_requires_caller_to_dispatch_rollback() {
    let p = embedded_program(
        "exec sql declare c cursor for select 1;exec sql open c;exec sql fetch c into :N;exec sql commit;exec sql rollback;",
    );
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut s, t) = fixture(
        Active,
        vec![
            ok("open", Active),
            Step("fetch", Failed, Err(error("22012", Effect::ServerReported))),
            ok("Rollback", Idle),
        ],
    );
    let mut b = s.bind_program(&p);
    b.step(1, &mut f).unwrap();
    let e = b.step(2, &mut f).unwrap_err();
    assert_eq!(e.state.unwrap().as_str(), "22012");
    assert_eq!(b.step(3, &mut f).unwrap_err().effect, Effect::NotSent);
    assert_eq!(t.borrow().events.len(), 2);
    b.step(4, &mut f).unwrap();
    assert!(b.into_cursors().is_empty());
    assert_eq!(t.borrow().events.len(), 3);
}
#[test]
fn dispatcher_does_not_execute_surrounding_rpg_assignments_or_branch_decisions() {
    let p = embedded_program("N=99999;if N=0;exec sql begin;else;exec sql rollback;endif;");
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut s, t) = fixture(Idle, vec![ok("Begin", Active)]);
    let mut b = s.bind_program(&p);
    assert_eq!(f.text("N").unwrap(), "7");
    b.step(0, &mut f).unwrap();
    assert_eq!(f.text("N").unwrap(), "7");
    assert_eq!(t.borrow().events.len(), 1);
}
#[test]
fn binding_handle_handoff_preserves_explicit_lifecycle_without_drop_commands() {
    let p = embedded_program(
        "exec sql declare c cursor for select 1;exec sql open c;exec sql fetch c into :N;",
    );
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut s, t) = fixture(
        Active,
        vec![ok("open", Active), rows(&[Some("4")]), ok("close", Active)],
    );
    let mut b = s.bind_program(&p);
    b.step(1, &mut f).unwrap();
    let handles = b.into_cursors();
    assert_eq!(t.borrow().events.len(), 1);
    let l400_rpg_frontend::sql::InstructionKind::FetchCursor { output, .. } =
        p.instructions()[2].kind()
    else {
        panic!()
    };
    s.fetch_next_into(&handles["C"], output, &mut f).unwrap();
    assert_eq!(f.text("N").unwrap(), "4");
    s.close_cursor(&handles["C"]).unwrap();
    assert_eq!(t.borrow().events.len(), 3);
}
#[test]
fn declaration_query_cannot_be_run_as_an_unbounded_direct_statement() {
    let p =
        embedded_program("exec sql declare c cursor for select n from synthetic;exec sql open c;");
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut s, t) = fixture(Active, vec![ok("open", Active)]);
    let l400_rpg_frontend::sql::InstructionKind::DeclareCursor { query, .. } =
        p.instructions()[0].kind()
    else {
        panic!()
    };
    assert_eq!(s.run(query, &mut f).unwrap_err().effect, Effect::NotSent);
    assert!(t.borrow().events.is_empty());
    let c = s.open_cursor(query, &f).unwrap();
    assert_eq!(
        s.fetch_next(&c, &mut f).unwrap_err().effect,
        Effect::NotSent
    );
    assert_eq!(t.borrow().events.len(), 1);
}

#[test]
fn fetch_source_output_limit_is_checked_before_advancing_the_cursor() {
    let p = embedded_program(
        "exec sql declare c cursor for select n,name from synthetic;exec sql open c;exec sql fetch c into :N,:Text;",
    );
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let (s, t) = fixture(Active, vec![ok("open", Active)]);
    let mut s = Session::with_limits(
        s.into_driver(),
        Limits {
            columns: 1,
            ..Limits::default()
        },
    )
    .unwrap();
    let mut binding = s.bind_program(&p);
    binding.step(1, &mut f).unwrap();
    let e = binding.step(2, &mut f).unwrap_err();
    assert_eq!(
        (e.state, e.effect),
        (Some(SqlState::LIMIT), Effect::NotSent)
    );
    assert_eq!(t.borrow().events.len(), 1);
    assert_eq!(f.text("N").unwrap(), "7");
    assert_eq!(f.text("Text").unwrap(), "Keep    ");
}

#[test]
fn whole_body_assignments_select_and_branches_bind_actual_reached_values() {
    let p = embedded_program(
        "Filter=2;exec sql begin;exec sql select n into :N from synthetic where n>=:Filter;if N=4;N*=3;exec sql insert into synthetic values(:N);else;N=99999;exec sql rollback;endif;exec sql commit;",
    );
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut s, t) = fixture(
        Idle,
        vec![
            ok("Begin", Active),
            Step(
                "execute",
                Active,
                Ok(Reply::Rows {
                    columns: 1,
                    rows: vec![vec![Some("4".into())]],
                }),
            ),
            Step("execute", Active, Ok(Reply::Command { affected_rows: 1 })),
            ok("Commit", Idle),
        ],
    );
    let mut b = s.bind_program(&p);
    let report = b.execute_body(&mut f).unwrap();
    assert_eq!(f.text("N").unwrap(), "12");
    assert_eq!(
        report.completed.iter().map(|x| x.index).collect::<Vec<_>>(),
        [0, 1, 2, 4]
    );
    let t = t.borrow();
    assert_eq!(t.events.len(), 4);
    assert_eq!(t.events[1].params, [Some("2".into())]);
    assert_eq!(t.events[2].params, [Some("12".into())]);
    assert!(t.steps.is_empty());
}
#[test]
fn whole_cursor_body_status_routes_eof_and_retains_explicit_close_commit() {
    let p =
        SqlProgram::precompile(include_str!("../../rpg_frontend/examples/sql_body.rpgle")).unwrap();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut s, t) = fixture(
        Idle,
        vec![
            ok("Begin", Active),
            ok("open", Active),
            rows(&[Some("4"), Some("12.50")]),
            rows(&[Some("5"), None]),
            Step(
                "fetch",
                Active,
                Ok(Reply::Rows {
                    columns: 2,
                    rows: vec![],
                }),
            ),
            ok("close", Active),
            ok("Commit", Idle),
        ],
    );
    let mut b = s.bind_program(&p);
    let report = b.execute_body_with_status(&mut f, "state").unwrap();
    assert_eq!(f.text("N").unwrap(), "5");
    assert_eq!(f.text("Done").unwrap(), "*ON");
    assert_eq!(f.text("State").unwrap(), "00000");
    assert_eq!(f.text("Price").unwrap(), "12.50");
    assert_eq!(f.text("Total").unwrap(), "25.00");
    assert_eq!(f.text("NullFlag").unwrap(), "-1");
    assert_eq!(report.completed.len(), 8);
    assert_eq!(
        report.completed[5].completion.sqlstate(),
        Some(SqlState::NO_DATA)
    );
    assert!(b.into_cursors().is_empty());
    assert_eq!(t.borrow().events.len(), 7);
    assert!(t.borrow().steps.is_empty());
}

#[test]
fn body_sql_failure_preserves_structured_state_prefix_and_requires_explicit_cleanup() {
    use l400_rpg_frontend::sql::BodyError;
    let p=SqlProgram::precompile("**free\ndcl-s N int(5);\ndcl-s State char(5) inz('HELLO');\nN=3;\nexec sql begin;\nexec sql insert into synthetic values(:N);\nN=9;exec sql commit;exec sql rollback;").unwrap();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut s, t) = fixture(
        Idle,
        vec![
            ok("Begin", Active),
            Step(
                "execute",
                Failed,
                Err(error("23505", Effect::ServerReported)),
            ),
            ok("Rollback", Idle),
        ],
    );
    let mut b = s.bind_program(&p);
    let fail = b.execute_body_with_status(&mut f, "State").unwrap_err();
    let BodyError::Sql {
        line,
        column,
        error,
    } = fail.cause
    else {
        panic!()
    };
    assert_eq!((line, column), (6, 10));
    assert_eq!(error.state.unwrap().as_str(), "23505");
    assert_eq!(fail.completed.len(), 1);
    assert_eq!(f.text("State").unwrap(), "23505");
    assert_eq!(f.text("N").unwrap(), "3");
    assert_eq!(t.borrow().events.len(), 2);
    b.step(3, &mut f).unwrap();
    assert_eq!(t.borrow().events.len(), 3);
}
#[test]
fn local_body_error_after_sql_keeps_frame_and_does_not_end_transaction() {
    use l400_rpg_frontend::sql::BodyError;
    let p = embedded_program("exec sql begin;N=3;N=99999;exec sql commit;exec sql rollback;");
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut s, t) = fixture(Idle, vec![ok("Begin", Active), ok("Rollback", Idle)]);
    let mut b = s.bind_program(&p);
    let failure = b.execute_body(&mut f).unwrap_err();
    assert!(matches!(failure.cause, BodyError::Rpg(_)));
    assert_eq!(failure.completed.len(), 1);
    assert_eq!(f.text("N").unwrap(), "3");
    assert_eq!(t.borrow().state, Active);
    assert_eq!(t.borrow().events.len(), 1);
    b.step(2, &mut f).unwrap();
    assert_eq!(t.borrow().events.len(), 2);
}
#[test]
fn status_binding_is_opt_in_typed_preflight_and_does_not_invent_unknown_codes() {
    let p = SqlProgram::precompile("**free\ndcl-s State char(5) inz('HELLO');\nexec sql commit;")
        .unwrap();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut s, t) = fixture(Active, vec![ok("Commit", Idle)]);
    s.bind_program(&p).execute_body(&mut f).unwrap();
    assert_eq!(f.text("State").unwrap(), "HELLO");
    assert_eq!(t.borrow().events.len(), 1);
    for decl in [
        "dcl-s State char(4);",
        "dcl-s State int(5);",
        "dcl-s Other char(5);",
    ] {
        let p = SqlProgram::precompile(&format!("**free\n{decl}\nexec sql begin;")).unwrap();
        let mut f = p.host_frame(&BTreeMap::new()).unwrap();
        let (mut s, t) = fixture(Idle, vec![]);
        assert!(
            s.bind_program(&p)
                .execute_body_with_status(&mut f, "State")
                .is_err()
        );
        assert!(t.borrow().events.is_empty());
    }
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut s, t) = fixture(
        Active,
        vec![Step(
            "Commit",
            Unknown,
            Err(Failure::new(
                None,
                Origin::Transport,
                Effect::Unknown,
                "No structured code",
            )),
        )],
    );
    let mut b = s.bind_program(&p);
    let failure = b.execute_body_with_status(&mut f, "State").unwrap_err();
    assert!(matches!(
        failure.cause,
        l400_rpg_frontend::sql::BodyError::Sql {
            error: Failure { state: None, .. },
            ..
        }
    ));
    assert_eq!(f.text("State").unwrap(), "HELLO");
    assert_eq!(b.step(0, &mut f).unwrap_err().effect, Effect::NotSent);
    assert_eq!(t.borrow().events.len(), 1);
}
#[test]
fn declaration_metadata_does_not_overwrite_sqlstate_and_unreached_sql_is_skipped() {
    let p=SqlProgram::precompile("**free\ndcl-s State char(5) inz('HELLO');\ndcl-s Flag ind;\nexec sql declare c cursor for select 1;if Flag;exec sql open c;else;Flag=*on;endif;").unwrap();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut s, t) = fixture(Idle, vec![]);
    let report = s
        .bind_program(&p)
        .execute_body_with_status(&mut f, "State")
        .unwrap();
    assert_eq!(report.completed.len(), 1);
    assert_eq!(f.text("State").unwrap(), "HELLO");
    assert_eq!(f.text("Flag").unwrap(), "*ON");
    assert!(t.borrow().events.is_empty());
}
#[test]
fn sqlstate_output_cannot_alias_into_data_and_schema_error_precedes_body_effects() {
    let p=SqlProgram::precompile("**free\ndcl-s State char(5) inz('HELLO');\ndcl-s N int(5);\nN=4;exec sql select 'hello' into :State;").unwrap();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut s, t) = fixture(Idle, vec![]);
    assert!(
        s.bind_program(&p)
            .execute_body_with_status(&mut f, "State")
            .is_err()
    );
    assert_eq!(f.text("N").unwrap(), "0");
    assert!(t.borrow().events.is_empty());
}

#[test]
fn loop_and_procedure_body_consumes_cursor_until_eof_and_accumulates_exact_totals() {
    let p = SqlProgram::precompile(include_str!(
        "../../rpg_frontend/examples/sql_procedures.rpgle"
    ))
    .unwrap();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut s, t) = fixture(
        Idle,
        vec![
            ok("Begin", Active),
            ok("open", Active),
            rows(&[Some("4"), Some("12.50")]),
            rows(&[Some("5"), None]),
            Step(
                "fetch",
                Active,
                Ok(Reply::Rows {
                    columns: 2,
                    rows: vec![],
                }),
            ),
            ok("close", Active),
            ok("Commit", Idle),
        ],
    );
    let report = s
        .bind_program(&p)
        .execute_body_with_status(&mut f, "State")
        .unwrap();
    assert_eq!(f.text("Total").unwrap(), "25.00");
    assert_eq!(f.text("NullFlag").unwrap(), "-1");
    assert_eq!(f.text("Done").unwrap(), "*ON");
    assert_eq!(
        report.completed.iter().map(|c| c.index).collect::<Vec<_>>(),
        [0, 1, 2, 5, 5, 5, 3, 4]
    );
    assert_eq!(t.borrow().events.len(), 7);
    assert!(t.borrow().steps.is_empty());
}
#[test]
fn shared_body_budget_stops_before_unrequested_sql_and_preserves_transaction() {
    let p = embedded_program(
        "exec sql begin;dow *on;P();enddo;exec sql commit;exec sql rollback;dcl-proc P;N+=1;end-proc;",
    );
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut s, t) = fixture(Idle, vec![ok("Begin", Active), ok("Rollback", Idle)]);
    let mut b = s.bind_program(&p);
    let e = b
        .execute_body_with_limits(
            &mut f,
            l400_rpg_frontend::ExecutionLimits {
                steps: 16,
                call_depth: 2,
            },
        )
        .unwrap_err();
    assert!(
        matches!(e.cause,l400_rpg_frontend::sql::BodyError::Rpg(ref d) if d.message.contains("budget"))
    );
    assert_eq!(e.completed.len(), 1);
    assert_eq!(t.borrow().events.len(), 1);
    assert_eq!(t.borrow().state, Active);
    b.step(2, &mut f).unwrap();
    assert_eq!(t.borrow().events.len(), 2);
}
#[test]
fn sql_error_inside_procedure_retains_location_and_never_confirms_or_retries() {
    let p = embedded_program(
        "exec sql begin;P();exec sql commit;exec sql rollback;dcl-proc P;exec sql select 1 into :N;N=99;end-proc;",
    );
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut s, t) = fixture(
        Idle,
        vec![
            ok("Begin", Active),
            Step(
                "execute",
                Failed,
                Err(error("22012", Effect::ServerReported)),
            ),
            ok("Rollback", Idle),
        ],
    );
    let mut b = s.bind_program(&p);
    let e = b.execute_body(&mut f).unwrap_err();
    assert_eq!(e.completed.len(), 1);
    assert!(
        matches!(e.cause,l400_rpg_frontend::sql::BodyError::Sql{error:Failure{state:Some(code),..},..} if code.as_str()=="22012")
    );
    assert_eq!(f.text("N").unwrap(), "7");
    assert_eq!(t.borrow().events.len(), 2);
    b.step(2, &mut f).unwrap();
    assert_eq!(t.borrow().events.len(), 3);
}

#[test]
fn sql_cursor_calls_typed_computation_with_automatic_locals_without_local_sql_hosts() {
    let p = SqlProgram::precompile(include_str!(
        "../../rpg_frontend/examples/sql_typed_procedures.rpgle"
    ))
    .unwrap();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut s, t) = fixture(
        Idle,
        vec![
            ok("Begin", Active),
            ok("open", Active),
            rows(&[Some("4"), Some("12.50")]),
            rows(&[Some("5"), None]),
            Step(
                "fetch",
                Active,
                Ok(Reply::Rows {
                    columns: 2,
                    rows: vec![],
                }),
            ),
            ok("close", Active),
            ok("Commit", Idle),
        ],
    );
    let report = s
        .bind_program(&p)
        .execute_body_with_status(&mut f, "State")
        .unwrap();
    assert_eq!(f.text("Total").unwrap(), "25.00");
    assert_eq!(f.text("Price").unwrap(), "12.50");
    assert_eq!(f.text("Qty").unwrap(), "2");
    assert!(f.text("Cost").is_err());
    assert_eq!(report.completed.len(), 8);
    assert_eq!(t.borrow().events.len(), 7);
    assert!(t.borrow().steps.is_empty());
}

#[test]
fn local_cursor_hosts_const_status_alias_and_reference_output_form_one_body() {
    let p = SqlProgram::precompile(include_str!(
        "../../rpg_frontend/examples/sql_local_hosts.rpgle"
    ))
    .unwrap();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut s, t) = fixture(
        Idle,
        vec![
            ok("Begin", Active),
            ok("open", Active),
            rows(&[Some("8"), Some("12.50")]),
            rows(&[Some("9"), None]),
            Step(
                "fetch",
                Active,
                Ok(Reply::Rows {
                    columns: 2,
                    rows: vec![],
                }),
            ),
            ok("close", Active),
            ok("Commit", Idle),
        ],
    );
    let report = s
        .bind_program(&p)
        .execute_body_with_status(&mut f, "State")
        .unwrap();
    assert_eq!(f.text("Total").unwrap(), "25.00");
    assert_eq!(f.text("N").unwrap(), "100");
    assert_eq!(f.text("State").unwrap(), "00000");
    assert!(f.text("Price").is_err());
    assert_eq!(t.borrow().events[1].params, [Some("7".into())]);
    assert_eq!(report.completed.len(), 8);
    assert_eq!(t.borrow().events.len(), 7);
    assert!(t.borrow().steps.is_empty());
}
#[test]
fn direct_step_cannot_bind_a_procedure_local_host_to_a_global_homonym() {
    let p=SqlProgram::precompile("**free\ndcl-s N int(5) inz(100);\ndcl-s R int(5);\nR=F(7);dcl-proc F;dcl-pi *n int(5);N int(5) value;end-pi;exec sql select :N+1 into :N;return N;end-proc;").unwrap();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut s, t) = fixture(
        Idle,
        vec![Step(
            "execute",
            Idle,
            Ok(Reply::Rows {
                columns: 1,
                rows: vec![vec![Some("8".into())]],
            }),
        )],
    );
    let mut b = s.bind_program(&p);
    assert_eq!(b.step(0, &mut f).unwrap_err().effect, Effect::NotSent);
    assert!(t.borrow().events.is_empty());
    b.execute_body(&mut f).unwrap();
    assert_eq!(f.text("N").unwrap(), "100");
    assert_eq!(f.text("R").unwrap(), "8");
    assert_eq!(t.borrow().events[0].params, [Some("7".into())]);
}
#[test]
fn physically_aliased_sql_outputs_stop_before_dispatch_without_partial_write() {
    let p=SqlProgram::precompile("**free\ndcl-s N int(5) inz(1);\nexec sql begin;P(N:N);exec sql commit;exec sql rollback;dcl-proc P;dcl-pi *n;A int(5);B int(5);end-pi;exec sql select 1,2 into :A,:B;end-proc;").unwrap();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut s, t) = fixture(Idle, vec![ok("Begin", Active), ok("Rollback", Idle)]);
    let mut b = s.bind_program(&p);
    let e = b.execute_body(&mut f).unwrap_err();
    assert!(matches!(
        e.cause,
        l400_rpg_frontend::sql::BodyError::Sql {
            error: Failure {
                effect: Effect::NotSent,
                ..
            },
            ..
        }
    ));
    assert_eq!(f.text("N").unwrap(), "1");
    assert_eq!(t.borrow().events.len(), 1);
    b.step(2, &mut f).unwrap();
    assert_eq!(t.borrow().events.len(), 2);
}
#[test]
fn fetch_into_global_targets_does_not_rebind_expired_local_open_parameters() {
    let p=SqlProgram::precompile("**free\ndcl-s N int(5) inz(100);\nexec sql begin;Open(7);dcl-proc Open;dcl-pi *n;Start int(5) value;end-pi;exec sql declare C cursor for select n from synthetic where n>=:Start;exec sql open C;end-proc;").unwrap();
    let output=SqlProgram::precompile("**free\ndcl-s N int(5);\nexec sql declare C cursor for select n from synthetic;exec sql fetch C into :N;").unwrap();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut s, t) = fixture(
        Idle,
        vec![
            ok("Begin", Active),
            ok("open", Active),
            rows(&[Some("9")]),
            ok("close", Active),
            ok("Rollback", Idle),
        ],
    );
    let mut b = s.bind_program(&p);
    b.execute_body(&mut f).unwrap();
    let cursors = b.into_cursors();
    let l400_rpg_frontend::sql::InstructionKind::FetchCursor { output, .. } =
        output.instructions()[1].kind()
    else {
        panic!()
    };
    s.fetch_next_into(&cursors["C"], output, &mut f).unwrap();
    assert_eq!(f.text("N").unwrap(), "9");
    assert_eq!(t.borrow().events[1].params, [Some("7".into())]);
    s.close_cursor(&cursors["C"]).unwrap();
    s.transaction(Transaction::Rollback).unwrap();
}
#[test]
fn explicit_status_binding_rejects_dynamic_alias_output_before_sql_is_sent() {
    let p=SqlProgram::precompile("**free\ndcl-s State char(5) inz('HELLO');\nP(State);dcl-proc P;dcl-pi *n;A char(5);end-pi;exec sql select 'data' into :A;end-proc;").unwrap();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut s, t) = fixture(Idle, vec![]);
    let e = s
        .bind_program(&p)
        .execute_body_with_status(&mut f, "State")
        .unwrap_err();
    assert!(matches!(
        e.cause,
        l400_rpg_frontend::sql::BodyError::Sql {
            error: Failure {
                effect: Effect::NotSent,
                ..
            },
            ..
        }
    ));
    assert_eq!(f.text("State").unwrap(), "HELLO");
    assert!(t.borrow().events.is_empty());
}

/// Exact same dispatch engine over an acknowledged Session and a late guard.
struct GuardedPort {
    session: Session<Fixture>,
    rejected: bool,
}
impl l400_sql_session::ProgramPort for GuardedPort {
    fn statement(
        &mut self,
        p: &l400_rpg_frontend::sql::SqlPlan,
        f: &mut l400_rpg_frontend::sql::HostFrame,
    ) -> Result<l400_sql_session::Completion, Failure> {
        self.session.run(p, f)
    }
    fn control(
        &mut self,
        o: Transaction,
    ) -> Result<l400_sql_session::TransactionCompletion, Failure> {
        self.session.transaction(o)
    }
    fn open(
        &mut self,
        p: &l400_rpg_frontend::sql::SqlPlan,
        f: &l400_rpg_frontend::sql::HostFrame,
    ) -> Result<l400_sql_session::Cursor, Failure> {
        self.session.open_cursor(p, f)
    }
    fn fetch(
        &mut self,
        c: &l400_sql_session::Cursor,
        o: &l400_rpg_frontend::sql::RowBinding,
        f: &mut l400_rpg_frontend::sql::HostFrame,
    ) -> Result<l400_sql_session::Completion, Failure> {
        let result = self.session.fetch_next_into(c, o, f);
        self.rejected = true;
        result
    }
    fn close(
        &mut self,
        c: &l400_sql_session::Cursor,
    ) -> Result<l400_sql_session::Completion, Failure> {
        self.session.close_cursor(c)
    }
    fn owns(&mut self, c: &l400_sql_session::Cursor) -> Result<bool, Failure> {
        if self.rejected {
            return Err(error("42501", Effect::Unknown));
        }
        Ok(self.session.owns_cursor(c))
    }
}
#[test]
fn typed_port_late_guard_withholds_frame_without_replaying_or_undoing_fetch() {
    let p = embedded_program(
        "exec sql declare c cursor for select n from fixture;exec sql open c;exec sql fetch c into :N;",
    );
    let mut frame = p.host_frame(&BTreeMap::new()).unwrap();
    let (session, trace) = fixture(Active, vec![ok("open", Active), rows(&[Some("123")])]);
    let mut port = GuardedPort {
        session,
        rejected: false,
    };
    let mut binding = l400_sql_session::ProgramBinding::new(&p);
    binding.step(&mut port, 1, &mut frame).unwrap();
    let old = frame.text("N").unwrap();
    let error = binding.step(&mut port, 2, &mut frame).unwrap_err();
    assert_eq!(error.state.unwrap().as_str(), "42501");
    assert_eq!(error.effect, Effect::Unknown);
    assert_eq!(frame.text("N").unwrap(), old);
    assert_eq!(binding.open_cursors().len(), 1);
    assert_eq!(trace.borrow().events.len(), 2);
    assert!(binding.step(&mut port, 2, &mut frame).is_err());
    assert_eq!(trace.borrow().events.len(), 2);
    drop(binding);
    assert_eq!(trace.borrow().events.len(), 2);
    assert_eq!(port.session.transaction_state(), Active);
}
#[test]
fn typed_port_never_adopts_foreign_or_transaction_ended_cursor_names() {
    let p = embedded_program(
        "exec sql declare c cursor for select n from fixture;exec sql open c;exec sql fetch c into :N;",
    );
    let mut frame = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut a, trace_a) = fixture(Active, vec![ok("open", Active)]);
    let (mut b, trace_b) = fixture(Active, vec![]);
    let mut foreign = l400_sql_session::ProgramBinding::new(&p);
    foreign.step(&mut a, 1, &mut frame).unwrap();
    let error = foreign.step(&mut b, 2, &mut frame).unwrap_err();
    assert_eq!(error.state, Some(SqlState::CURSOR));
    assert_eq!(error.effect, Effect::NotSent);
    assert!(trace_b.borrow().events.is_empty());
    assert_eq!(trace_a.borrow().events.len(), 1);
    let (mut c, trace_c) = fixture(Active, vec![ok("open", Active), ok("Commit", Idle)]);
    let mut ended = l400_sql_session::ProgramBinding::new(&p);
    ended.step(&mut c, 1, &mut frame).unwrap();
    c.transaction(Transaction::Commit).unwrap();
    let error = ended.step(&mut c, 2, &mut frame).unwrap_err();
    assert_eq!(error.state, Some(SqlState::CURSOR));
    assert_eq!(trace_c.borrow().events.len(), 2);
    assert!(ended.open_cursors().is_empty());
}
