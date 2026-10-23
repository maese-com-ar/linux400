#![cfg(feature = "cobol-sql-native")]
extern crate l400_rpg_native_example;
use l400_rpg_frontend::{cobol_sql::CobolSqlProgram, sql::HostType};
use l400_sql_session::{
    Driver, Effect, Failure, Origin, Reply, Request, Session, SqlState, StepCompletion,
    cobol::{self, Context},
};
use std::{
    collections::VecDeque,
    sync::{Mutex, Once},
};
unsafe extern "C" {
    fn COBSQLCASE(context: *mut *const Context) -> i32;
    fn COBSQLDML(context: *mut *const Context) -> i32;
    fn cob_init(argc: i32, argv: *mut *mut std::ffi::c_char);
}
static SERIAL: Mutex<()> = Mutex::new(());
static INIT: Once = Once::new();
const SOURCE: &str = include_str!("../../examples/sql_hosts.cob");
#[derive(Default)]
struct Protocol {
    replies: VecDeque<Result<Reply, Failure>>,
    calls: Vec<(String, Vec<Option<String>>)>,
}
impl Driver for Protocol {
    fn backend(&self) -> &str {
        "synthetic-protocol"
    }
    fn placeholder(&self, n: usize, _: HostType) -> Result<String, Failure> {
        Ok(format!("?{n}"))
    }
    fn execute(&mut self, r: Request<'_>) -> Result<Reply, Failure> {
        self.calls.push((
            r.query.into(),
            r.parameters.iter().map(|p| p.text.clone()).collect(),
        ));
        self.replies.pop_front().expect("unexpected SQL dispatch")
    }
}
fn run(source: &str, replies: Vec<Result<Reply, Failure>>) -> (cobol::Report<i32>, Protocol) {
    let _serial = SERIAL.lock().unwrap();
    INIT.call_once(|| unsafe { cob_init(0, std::ptr::null_mut()) });
    let p = CobolSqlProgram::precompile(source, "CSQL").unwrap();
    let mut session = Session::new(Protocol {
        replies: replies.into(),
        ..Default::default()
    });
    let report = cobol::with_cobol(&p, &mut session, |context| {
        let mut raw = context.as_ptr();
        unsafe { COBSQLCASE(&mut raw) }
    });
    (report, session.into_driver())
}
fn rows(value: Option<&str>) -> Result<Reply, Failure> {
    Ok(Reply::Rows {
        columns: 1,
        rows: vec![vec![value.map(str::to_string)]],
    })
}
fn command() -> Result<Reply, Failure> {
    Ok(Reply::Command { affected_rows: 1 })
}
#[test]
fn actual_compiled_cobol_adds_exact_decimal_then_dml_uses_same_session() {
    let (r, d) = run(SOURCE, vec![rows(Some("9007199254740992.03")), command()]);
    assert_eq!(r.returned, 0);
    assert!(r.local_errors.is_empty(), "{:?}", r.local_errors);
    assert_eq!(r.steps.len(), 2);
    assert_eq!(d.calls.len(), 2);
    assert!(d.calls[0].0.contains("customer=?1"));
    assert!(!d.calls[0].0.contains(":CUST-ID"));
    assert_eq!(d.calls[0].1, [Some("C001    ".into())]);
    assert_eq!(
        d.calls[1].1,
        [Some("9007199254740992.05".into()), Some("C001    ".into())]
    );
    let StepCompletion::Statement(c) = r.steps[1].result.as_ref().unwrap() else {
        panic!("expected DML completion")
    };
    assert_eq!(c.affected_rows, 1);
}
#[test]
fn null_preserves_packed_host_and_passes_null_indicator_to_dml() {
    let (r, d) = run(SOURCE, vec![rows(None), command()]);
    assert_eq!(r.returned, 0);
    assert!(r.local_errors.is_empty());
    assert_eq!(d.calls[1].1[0], None);
}
#[test]
fn no_data_sets_sqlstate_and_actual_cobol_skips_dml() {
    let (r, d) = run(
        SOURCE,
        vec![Ok(Reply::Rows {
            columns: 1,
            rows: vec![],
        })],
    );
    assert_eq!(r.returned, 20);
    assert!(r.local_errors.is_empty());
    assert_eq!(d.calls.len(), 1);
    assert_eq!(
        r.steps[0].result.as_ref().unwrap().sqlstate(),
        Some(SqlState::NO_DATA)
    );
}
#[test]
fn backend_failure_metadata_survives_without_implicit_operations() {
    let error = Failure::new(
        Some(SqlState::parse("40001").unwrap()),
        Origin::Backend,
        Effect::ServerReported,
        "synthetic serialization error",
    );
    let (r, d) = run(SOURCE, vec![Err(error.clone())]);
    assert_eq!(r.returned, 30);
    assert_eq!(d.calls.len(), 1);
    assert!(r.local_errors.is_empty());
    let e = r.steps[0].result.as_ref().unwrap_err();
    assert_eq!(e.state, error.state);
    assert_eq!(e.origin, error.origin);
    assert_eq!(e.effect, error.effect);
    assert_eq!(e.message, error.message);
    assert_eq!(e.backend.as_deref(), Some("synthetic-protocol"));
}
#[test]
fn invalid_numeric_result_is_atomic_host_failure_after_one_statement() {
    let (r, d) = run(SOURCE, vec![rows(Some("99999999999999999.00"))]);
    assert_eq!(r.returned, 30);
    assert_eq!(d.calls.len(), 1);
    assert!(r.local_errors.is_empty());
    let e = r.steps[0].result.as_ref().unwrap_err();
    assert_eq!(e.state, Some(SqlState::DATA));
    assert_eq!(e.effect, Effect::Completed);
}
#[test]
fn different_source_contract_is_rejected_before_any_dispatch() {
    let (r, d) = run(&format!("{SOURCE}\n*> different unit\n"), vec![]);
    assert_eq!(r.returned, 30);
    assert!(r.steps.is_empty());
    assert!(d.calls.is_empty());
}
#[test]
fn successful_select_then_dml_failure_retains_statement_order_and_error_state() {
    let failure = Failure::new(
        Some(SqlState::parse("23505").unwrap()),
        Origin::Backend,
        Effect::ServerReported,
        "synthetic uniqueness violation",
    );
    let (r, d) = run(SOURCE, vec![rows(Some("1.20")), Err(failure.clone())]);
    assert_eq!(r.returned, 31);
    assert_eq!(d.calls.len(), 2);
    assert!(r.local_errors.is_empty());
    assert_eq!(d.calls[1].1[0].as_deref(), Some("1.22"));
    assert!(r.steps[0].result.is_ok());
    assert_eq!(
        r.steps[1].result.as_ref().unwrap_err().message,
        failure.message
    );
}
#[test]
fn missing_backend_sqlstate_is_not_replaced_with_invented_success() {
    let failure = Failure::new(
        None,
        Origin::Backend,
        Effect::ServerReported,
        "synthetic missing state",
    );
    let (r, d) = run(SOURCE, vec![Err(failure)]);
    assert_eq!(r.returned, 32);
    assert_eq!(d.calls.len(), 1);
    assert_eq!(r.steps[0].result.as_ref().unwrap_err().state, None);
    assert!(r.local_errors.is_empty());
}

#[test]
fn actual_compiled_insert_delete_keep_parameters_out_of_sql_and_handle_signed_decimal() {
    let _serial = SERIAL.lock().unwrap();
    INIT.call_once(|| unsafe { cob_init(0, std::ptr::null_mut()) });
    let p =
        CobolSqlProgram::precompile(include_str!("../../examples/sql_dml.cob"), "CSDML").unwrap();
    let mut session = Session::new(Protocol {
        replies: vec![command(), command()].into(),
        ..Default::default()
    });
    let r = cobol::with_cobol(&p, &mut session, |c| {
        let mut raw = c.as_ptr();
        unsafe { COBSQLDML(&mut raw) }
    });
    let d = session.into_driver();
    assert_eq!(r.returned, 0);
    assert!(r.local_errors.is_empty());
    assert_eq!(r.steps.len(), 2);
    assert_eq!(d.calls.len(), 2);
    assert_eq!(d.calls[0].1, [Some("O'NEIL  ".into()), None]);
    assert!(!d.calls[0].0.contains("O'NEIL"));
    assert!(d.calls[0].0.contains("'fixed; END-EXEC'"));
    assert_eq!(
        d.calls[1].1,
        [Some("O'NEIL  ".into()), Some("-0.20".into())]
    );
}
