#![cfg(feature = "cobol-sql-native")]
extern crate l400_rpg_native_example;
use l400_rpg_frontend::{cobol_sql::CobolSqlProgram, sql::HostType};
use l400_sql_session::{
    CursorName, Driver, Effect, Failure, Limits, Origin, Reply, Request, Session, SqlState,
    StepCompletion, Transaction, TransactionState,
    cobol::{self, Context},
};
use std::{
    collections::VecDeque,
    sync::{Mutex, Once},
};
unsafe extern "C" {
    fn COBSQLCUR(context: *mut *const Context) -> i32;
    fn COBSQLTX(context: *mut *const Context) -> i32;
    fn COBSQLHAND(context: *mut *const Context) -> i32;
    fn cob_init(argc: i32, argv: *mut *mut std::ffi::c_char);
}
static SERIAL: Mutex<()> = Mutex::new(());
static INIT: Once = Once::new();
const CURSOR: &str = include_str!("../../examples/sql_cursor.cob");
struct Protocol {
    state: TransactionState,
    trace: Vec<&'static str>,
    opens: Vec<(String, Vec<Option<String>>)>,
    fetch_columns: Vec<usize>,
    rows: VecDeque<Result<Reply, Failure>>,
    failure: Option<(&'static str, Failure)>,
}
impl Default for Protocol {
    fn default() -> Self {
        Self {
            state: TransactionState::Idle,
            trace: vec![],
            opens: vec![],
            fetch_columns: vec![],
            rows: VecDeque::new(),
            failure: None,
        }
    }
}
impl Protocol {
    fn reached(&mut self, op: &'static str) -> Result<(), Failure> {
        self.trace.push(op);
        if self.failure.as_ref().is_some_and(|(at, _)| *at == op) {
            self.state = TransactionState::Failed;
            return Err(self.failure.as_ref().unwrap().1.clone());
        }
        Ok(())
    }
}
impl Driver for Protocol {
    fn backend(&self) -> &str {
        "synthetic-resource-protocol"
    }
    fn placeholder(&self, i: usize, _: HostType) -> Result<String, Failure> {
        Ok(format!("?{i}"))
    }
    fn execute(&mut self, _: Request<'_>) -> Result<Reply, Failure> {
        panic!("resource commands must not use direct statement execution")
    }
    fn transaction_state(&self) -> TransactionState {
        self.state
    }
    fn transaction(&mut self, t: Transaction) -> Result<(), Failure> {
        self.reached(match t {
            Transaction::Begin => "begin",
            Transaction::Commit => "commit",
            Transaction::Rollback => "rollback",
        })?;
        self.state = if t == Transaction::Begin {
            TransactionState::Active
        } else {
            TransactionState::Idle
        };
        Ok(())
    }
    fn open_cursor(&mut self, _: CursorName, r: Request<'_>) -> Result<(), Failure> {
        self.reached("open")?;
        self.opens.push((
            r.query.into(),
            r.parameters.iter().map(|p| p.text.clone()).collect(),
        ));
        Ok(())
    }
    fn fetch_cursor(&mut self, _: CursorName, columns: usize, _: Limits) -> Result<Reply, Failure> {
        self.reached("fetch")?;
        self.fetch_columns.push(columns);
        let result = self.rows.pop_front().expect("unexpected FETCH");
        if result.is_err() {
            self.state = TransactionState::Failed;
        }
        result
    }
    fn close_cursor(&mut self, _: CursorName) -> Result<(), Failure> {
        self.reached("close")
    }
}
fn call(
    p: &CobolSqlProgram,
    s: &mut Session<Protocol>,
    entry: unsafe extern "C" fn(*mut *const Context) -> i32,
) -> cobol::Report<i32> {
    let _serial = SERIAL.lock().unwrap();
    INIT.call_once(|| unsafe { cob_init(0, std::ptr::null_mut()) });
    cobol::with_cobol(p, s, |c| {
        let mut raw = c.as_ptr();
        unsafe { entry(&mut raw) }
    })
}
fn row(value: Option<&str>, label: &str) -> Result<Reply, Failure> {
    Ok(Reply::Rows {
        columns: 2,
        rows: vec![vec![value.map(str::to_string), Some(label.into())]],
    })
}
fn eof() -> Result<Reply, Failure> {
    Ok(Reply::Rows {
        columns: 2,
        rows: vec![],
    })
}
fn rows() -> VecDeque<Result<Reply, Failure>> {
    vec![
        row(Some("0.10"), "FIRST"),
        row(None, "SECOND"),
        row(Some("9007199254740992.03"), "THIRD"),
        eof(),
    ]
    .into()
}
fn error() -> Failure {
    Failure::new(
        Some(SqlState::parse("40001").unwrap()),
        Origin::Backend,
        Effect::ServerReported,
        "synthetic resource failure",
    )
}
#[test]
fn compiled_cobol_fetch_loop_null_eof_exact_total_close_and_commit() {
    let p = CobolSqlProgram::precompile(CURSOR, "CCUR").unwrap();
    let mut s = Session::new(Protocol {
        rows: rows(),
        ..Default::default()
    });
    let r = call(&p, &mut s, COBSQLCUR);
    assert_eq!(r.returned, 3);
    assert!(r.local_errors.is_empty());
    assert!(r.open_cursors.is_empty());
    assert_eq!(r.steps.len(), 8);
    assert_eq!(r.steps[0].index, 1);
    assert!(
        !r.steps
            .iter()
            .any(|s| matches!(s.result, Ok(StepCompletion::Declared { .. })))
    );
    assert_eq!(
        r.steps[5].result.as_ref().unwrap().sqlstate(),
        Some(SqlState::NO_DATA)
    );
    assert_eq!(s.transaction_state(), TransactionState::Idle);
    let d = s.into_driver();
    assert_eq!(
        d.trace,
        [
            "begin", "open", "fetch", "fetch", "fetch", "fetch", "close", "commit"
        ]
    );
    assert_eq!(d.fetch_columns, [2, 2, 2, 2]);
    assert_eq!(d.opens[0].1, [Some("C001    ".into())]);
    assert!(d.opens[0].0.contains("customer=?1"));
    assert!(!d.opens[0].0.contains("CHANGED"));
}
#[test]
fn empty_cursor_sets_no_data_preserves_hosts_and_exits_real_cobol_loop() {
    let p = CobolSqlProgram::precompile(CURSOR, "CCUR").unwrap();
    let mut s = Session::new(Protocol {
        rows: vec![eof()].into(),
        ..Default::default()
    });
    let r = call(&p, &mut s, COBSQLCUR);
    assert_eq!(r.returned, 0);
    assert!(r.local_errors.is_empty());
    assert!(r.open_cursors.is_empty());
    assert_eq!(
        s.into_driver().trace,
        ["begin", "open", "fetch", "close", "commit"]
    );
}
#[test]
fn fetch_conversion_failure_keeps_all_hosts_and_returns_open_cursor_without_cleanup() {
    let p = CobolSqlProgram::precompile(CURSOR, "CCUR").unwrap();
    let mut s = Session::new(Protocol {
        rows: vec![row(Some("4.50"), "TOO-LONG-LABEL")].into(),
        ..Default::default()
    });
    let r = call(&p, &mut s, COBSQLCUR);
    assert_eq!(r.returned, 42);
    assert!(r.local_errors.is_empty());
    assert_eq!(r.open_cursors.len(), 1);
    let failure = r.steps.last().unwrap().result.as_ref().unwrap_err();
    assert_eq!(failure.state, Some(SqlState::DATA));
    assert_eq!(failure.effect, Effect::Completed);
    assert_eq!(s.transaction_state(), TransactionState::Active);
    let cursor = r.open_cursors.get("ORDERS").unwrap();
    s.close_cursor(cursor).unwrap();
    s.transaction(Transaction::Rollback).unwrap();
    assert_eq!(
        s.into_driver().trace,
        ["begin", "open", "fetch", "close", "rollback"]
    );
}
#[test]
fn failed_transaction_is_reported_originally_and_only_caller_requests_rollback() {
    let p = CobolSqlProgram::precompile(CURSOR, "CCUR").unwrap();
    let mut s = Session::new(Protocol {
        rows: vec![Err(error())].into(),
        ..Default::default()
    });
    let r = call(&p, &mut s, COBSQLCUR);
    assert_eq!(r.returned, 42);
    assert!(r.local_errors.is_empty());
    assert_eq!(r.open_cursors.len(), 1);
    assert_eq!(s.transaction_state(), TransactionState::Failed);
    let failure = r.steps.last().unwrap().result.as_ref().unwrap_err();
    assert_eq!(failure.state, error().state);
    assert_eq!(failure.effect, error().effect);
    assert_eq!(failure.origin, error().origin);
    assert_eq!(failure.message, error().message);
    assert_eq!(
        failure.backend.as_deref(),
        Some("synthetic-resource-protocol")
    );
    assert_eq!(
        s.transaction(Transaction::Commit).unwrap_err().state,
        Some(SqlState::FAILED_TRANSACTION)
    );
    s.transaction(Transaction::Rollback).unwrap();
    assert_eq!(
        s.into_driver().trace,
        ["begin", "open", "fetch", "rollback"]
    );
}
#[test]
fn explicit_controls_reject_invalid_states_and_invalidate_without_hold_handles() {
    let p = CobolSqlProgram::precompile(include_str!("../../examples/sql_transactions.cob"), "CTX")
        .unwrap();
    let mut s = Session::new(Protocol {
        rows: vec![Ok(Reply::Rows {
            columns: 1,
            rows: vec![vec![Some("1.25".into())]],
        })]
        .into(),
        ..Default::default()
    });
    let r = call(&p, &mut s, COBSQLTX);
    assert_eq!(r.returned, 0);
    assert!(r.local_errors.is_empty());
    assert!(r.open_cursors.is_empty());
    assert_eq!(s.transaction_state(), TransactionState::Idle);
    let failures = r
        .steps
        .iter()
        .filter_map(|s| {
            s.result
                .as_ref()
                .err()
                .map(|e| e.state.unwrap().to_string())
        })
        .collect::<Vec<_>>();
    assert_eq!(
        failures,
        ["25P01", "25001", "24000", "24000", "24000", "25P01"]
    );
    assert!(
        r.steps
            .iter()
            .filter_map(|s| s.result.as_ref().err())
            .all(|e| e.effect == Effect::NotSent)
    );
    assert_eq!(
        s.into_driver().trace,
        [
            "begin", "open", "fetch", "rollback", "begin", "open", "commit"
        ]
    );
}
#[test]
fn caller_receives_live_handle_and_no_implicit_end_operations() {
    let p =
        CobolSqlProgram::precompile(include_str!("../fixtures/sql_cursor_handoff.cob"), "CHAND")
            .unwrap();
    let mut s = Session::new(Protocol::default());
    let r = call(&p, &mut s, COBSQLHAND);
    assert_eq!(r.returned, 0);
    assert!(r.local_errors.is_empty());
    assert_eq!(r.open_cursors.len(), 1);
    assert_eq!(s.transaction_state(), TransactionState::Active);
    assert_eq!(r.steps.len(), 2);
    let cursor = r.open_cursors["ORDERS"].clone();
    drop(r);
    s.close_cursor(&cursor).unwrap();
    s.transaction(Transaction::Rollback).unwrap();
    assert_eq!(
        s.into_driver().trace,
        ["begin", "open", "close", "rollback"]
    );
}
#[test]
fn open_failure_does_not_create_a_handle_or_add_rollback() {
    let p = CobolSqlProgram::precompile(CURSOR, "CCUR").unwrap();
    let mut s = Session::new(Protocol {
        failure: Some(("open", error())),
        ..Default::default()
    });
    let r = call(&p, &mut s, COBSQLCUR);
    assert_eq!(r.returned, 41);
    assert!(r.open_cursors.is_empty());
    assert!(r.local_errors.is_empty());
    assert_eq!(
        r.steps.last().unwrap().result.as_ref().unwrap_err().message,
        error().message
    );
    assert_eq!(s.into_driver().trace, ["begin", "open"]);
}
#[test]
fn close_failure_preserves_handle_and_does_not_commit() {
    let p = CobolSqlProgram::precompile(CURSOR, "CCUR").unwrap();
    let mut s = Session::new(Protocol {
        rows: vec![eof()].into(),
        failure: Some(("close", error())),
        ..Default::default()
    });
    let r = call(&p, &mut s, COBSQLCUR);
    assert_eq!(r.returned, 43);
    assert_eq!(r.open_cursors.len(), 1);
    assert!(r.local_errors.is_empty());
    assert_eq!(s.into_driver().trace, ["begin", "open", "fetch", "close"]);
}
#[test]
fn commit_failure_is_not_replayed_or_followed_by_automatic_rollback() {
    let p = CobolSqlProgram::precompile(CURSOR, "CCUR").unwrap();
    let mut s = Session::new(Protocol {
        rows: vec![eof()].into(),
        failure: Some(("commit", error())),
        ..Default::default()
    });
    let r = call(&p, &mut s, COBSQLCUR);
    assert_eq!(r.returned, 44);
    assert!(r.open_cursors.is_empty());
    assert!(r.local_errors.is_empty());
    assert_eq!(s.transaction_state(), TransactionState::Failed);
    assert_eq!(
        s.into_driver().trace,
        ["begin", "open", "fetch", "close", "commit"]
    );
}
#[test]
fn unsupported_driver_state_returns_explicit_sqlstate_before_resource_dispatch() {
    let p = CobolSqlProgram::precompile(CURSOR, "CCUR").unwrap();
    let mut s = Session::new(Protocol {
        state: TransactionState::Unknown,
        ..Default::default()
    });
    let r = call(&p, &mut s, COBSQLCUR);
    assert_eq!(r.returned, 40);
    assert!(r.open_cursors.is_empty());
    assert!(r.local_errors.is_empty());
    assert_eq!(
        r.steps[0].result.as_ref().unwrap_err().state,
        Some(SqlState::UNSUPPORTED)
    );
    assert!(s.into_driver().trace.is_empty());
}
