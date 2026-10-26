//! Finite driver contract, no SQL engine or network.
use l400_sql_session::*;
use l400_rpg_frontend::sql::{HostType, Mode, SqlProgram, Parameter};
use std::{cell::RefCell, rc::Rc, collections::BTreeMap};
struct Mock {
    tx: TransactionState,
    log: Rc<RefCell<Vec<String>>>,
    bad: bool,
    unknown: bool,
}
impl Driver for Mock {
    fn backend(&self) -> &str {
        "synthetic"
    }
    fn placeholder(&self, n: usize, _: HostType) -> Result<String, Failure> {
        Ok(format!("${n}"))
    }
    fn transaction_state(&self) -> TransactionState {
        self.tx
    }
    fn transaction(&mut self, t: Transaction) -> Result<(), Failure> {
        self.log.borrow_mut().push(format!("{t:?}"));
        self.tx = if t == Transaction::Begin {
            TransactionState::Active
        } else {
            TransactionState::Idle
        };
        Ok(())
    }
    fn execute(&mut self, r: Request<'_>) -> Result<Reply, Failure> {
        self.log.borrow_mut().push(format!(
            "{} {:?}",
            r.query,
            r.parameters
                .iter()
                .map(|p| p.text.clone())
                .collect::<Vec<_>>()
        ));
        if self.unknown {
            return Err(Failure::new(
                None,
                Origin::Transport,
                Effect::Unknown,
                "synthetic uncertainty",
            ));
        }
        Ok(if self.bad {
            Reply::Rows {
                columns: 2,
                rows: vec![],
            }
        } else {
            Reply::Rows {
                columns: 1,
                rows: vec![vec![None]],
            }
        })
    }
    fn open_cursor(&mut self, n: CursorName, _: Request<'_>) -> Result<(), Failure> {
        self.log.borrow_mut().push(format!("open:{n}"));
        Ok(())
    }
    fn fetch_cursor(&mut self, n: CursorName, c: usize, _: Limits) -> Result<Reply, Failure> {
        self.log.borrow_mut().push(format!("fetch:{n}"));
        Ok(Reply::Rows {
            columns: c,
            rows: vec![vec![Some("7".into()); c]],
        })
    }
    fn close_cursor(&mut self, n: CursorName) -> Result<(), Failure> {
        self.log.borrow_mut().push(format!("close:{n}"));
        Ok(())
    }
}
fn fixture() -> (Session<Mock>, Rc<RefCell<Vec<String>>>) {
    let log = Rc::default();
    (
        Session::new(Mock {
            tx: TransactionState::Idle,
            log: Rc::clone(&log),
            bad: false,
            unknown: false,
        }),
        log,
    )
}
fn req<'a>(parameters: &'a [Parameter]) -> Request<'a> {
    Request {
        query: "select $1",
        parameters,
        mode: Mode::SelectInto,
        expected_columns: 1,
        limits: Limits::default(),
    }
}
#[test]
fn raw_and_typed_cursors_share_generation_and_survive_explicit_carrier_move() {
    let (mut s, log) = fixture();
    s.transaction(Transaction::Begin).unwrap();
    let raw = s.open_raw(req(&[])).unwrap();
    let p =
        SqlProgram::precompile("**free\ndcl-s N int(5);exec sql select n into :N from synthetic;")
            .unwrap();
    let mut frame = p.host_frame(&BTreeMap::new()).unwrap();
    let plan = p.statements()[0];
    let typed = s.open_cursor(plan, &frame).unwrap();
    assert!(s.fetch_raw(&typed, 1, Limits::default()).is_err());
    assert!(s.fetch_next(&raw, &mut frame).is_err());
    assert!(log.borrow().iter().any(|s| s == "open:l400_sql_cursor_1"));
    assert!(log.borrow().iter().any(|s| s == "open:l400_sql_cursor_2"));
    let mut s = s.map_driver(|d| d);
    s.fetch_raw(&raw, 1, Limits::default()).unwrap();
    s.fetch_next(&typed, &mut frame).unwrap();
    assert_eq!(frame.text("N").unwrap(), "7");
    s.transaction(Transaction::Commit).unwrap();
    let n = log.borrow().len();
    assert!(s.fetch_raw(&raw, 1, Limits::default()).is_err());
    assert!(s.fetch_next(&typed, &mut frame).is_err());
    assert_eq!(log.borrow().len(), n);
    s.transaction(Transaction::Begin).unwrap();
    s.open_raw(req(&[])).unwrap();
    assert_eq!(log.borrow().last().unwrap(), "open:l400_sql_cursor_3");
    drop(s);
    assert_eq!(log.borrow().last().unwrap(), "open:l400_sql_cursor_3");
}
#[test]
fn foreign_handles_limits_and_schema_fail_before_driver_effects() {
    let (mut s, log) = fixture();
    s.transaction(Transaction::Begin).unwrap();
    let c = s.open_raw(req(&[])).unwrap();
    let (mut other, t) = fixture();
    other.transaction(Transaction::Begin).unwrap();
    assert!(other.fetch_raw(&c, 1, Limits::default()).is_err());
    assert_eq!(t.borrow().len(), 1);
    let n = log.borrow().len();
    assert!(s.fetch_raw(&c, 2, Limits::default()).is_err());
    let mut r = req(&[]);
    r.expected_columns = 0;
    assert_eq!(s.execute_raw(r).unwrap_err().effect, Effect::NotSent);
    let params = [Parameter {
        host: "P1".into(),
        kind: HostType::Character(65536),
        text: Some("x".repeat(65537)),
    }];
    assert!(s.execute_raw(req(&params)).is_err());
    assert_eq!(log.borrow().len(), n);
}
#[test]
fn null_parameters_are_bound_and_unknown_results_are_sticky_without_replay() {
    let (mut s, log) = fixture();
    let params = [Parameter {
        host: "P1".into(),
        kind: HostType::Character(8),
        text: None,
    }];
    assert!(
        matches!(s.execute_raw(req(&params)).unwrap(),Reply::Rows{rows,..}if rows==[vec![None]])
    );
    assert!(log.borrow()[0].contains("[None]"));
    let mut s = s.map_driver(|mut d| {
        d.bad = true;
        d
    });
    assert_eq!(s.execute_raw(req(&[])).unwrap_err().effect, Effect::Unknown);
    let n = log.borrow().len();
    assert_eq!(s.execute_raw(req(&[])).unwrap_err().effect, Effect::NotSent);
    assert_eq!(log.borrow().len(), n);
    let (mut s, log) = fixture();
    s = s.map_driver(|mut d| {
        d.unknown = true;
        d
    });
    assert_eq!(s.execute_raw(req(&[])).unwrap_err().effect, Effect::Unknown);
    assert_eq!(s.execute_raw(req(&[])).unwrap_err().effect, Effect::NotSent);
    assert_eq!(log.borrow().len(), 1);
}
