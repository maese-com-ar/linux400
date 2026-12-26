//! Real generated/compiled RPG bodies and Session, with scripted SQL protocol
//! replies. No database, network, installed runtime or F09 code is executed.
use TransactionState::{Active, Failed, Idle};
use l400_rpg_frontend::{
    ExecutionLimits,
    native::NativeSqlProgram,
    sql::{BodyError, HostFrame, HostType, InstructionKind, SqlProgram},
};
use l400_rpg_native_example as compiled;
use l400_sql_session::{
    BodyReport, CursorName, Driver, Effect, Failure, Limits, Origin, Reply, Request, Session,
    SqlState, Transaction, TransactionState,
};
use std::{
    cell::RefCell,
    collections::{BTreeMap, VecDeque},
    rc::Rc,
};

#[derive(Clone)]
struct Step(&'static str, TransactionState, Result<Reply, Failure>);
#[derive(Debug, PartialEq, Eq)]
struct Event(String, String, Vec<Option<String>>, usize);
struct Trace {
    state: TransactionState,
    steps: VecDeque<Step>,
    events: Vec<Event>,
}
struct Protocol(Rc<RefCell<Trace>>);
impl Protocol {
    fn next(
        &mut self,
        op: &str,
        query: &str,
        params: Vec<Option<String>>,
        columns: usize,
    ) -> Result<Reply, Failure> {
        let mut t = self.0.borrow_mut();
        let Step(expected, state, reply) = t.steps.pop_front().expect("unexpected SQL operation");
        assert_eq!(expected, op);
        t.events
            .push(Event(op.into(), query.into(), params, columns));
        t.state = state;
        reply
    }
}
impl Driver for Protocol {
    fn backend(&self) -> &str {
        "synthetic protocol, NO SQL ENGINE"
    }
    fn placeholder(&self, n: usize, _: HostType) -> Result<String, Failure> {
        Ok(format!("?slot{n}"))
    }
    fn transaction_state(&self) -> TransactionState {
        self.0.borrow().state
    }
    fn transaction(&mut self, op: Transaction) -> Result<(), Failure> {
        self.next(&format!("{op:?}"), "", vec![], 0).map(|_| ())
    }
    fn execute(&mut self, r: Request<'_>) -> Result<Reply, Failure> {
        self.next(
            "execute",
            r.query,
            r.parameters.iter().map(|p| p.text.clone()).collect(),
            r.expected_columns,
        )
    }
    fn open_cursor(&mut self, _: CursorName, r: Request<'_>) -> Result<(), Failure> {
        self.next(
            "open",
            r.query,
            r.parameters.iter().map(|p| p.text.clone()).collect(),
            r.expected_columns,
        )
        .map(|_| ())
    }
    fn fetch_cursor(&mut self, _: CursorName, n: usize, _: Limits) -> Result<Reply, Failure> {
        self.next("fetch", "", vec![], n)
    }
    fn close_cursor(&mut self, _: CursorName) -> Result<(), Failure> {
        self.next("close", "", vec![], 0).map(|_| ())
    }
}
fn fixture(steps: Vec<Step>) -> (Session<Protocol>, Rc<RefCell<Trace>>) {
    let trace = Rc::new(RefCell::new(Trace {
        state: Idle,
        steps: steps.into(),
        events: vec![],
    }));
    (Session::new(Protocol(trace.clone())), trace)
}
fn ack(op: &'static str, state: TransactionState) -> Step {
    Step(op, state, Ok(Reply::Command { affected_rows: 0 }))
}
fn row(op: &'static str, values: &[Option<&str>]) -> Step {
    Step(
        op,
        Active,
        Ok(Reply::Rows {
            columns: values.len(),
            rows: vec![values.iter().map(|s| s.map(str::to_owned)).collect()],
        }),
    )
}
fn cursor_steps() -> Vec<Step> {
    vec![
        ack("Begin", Active),
        ack("open", Active),
        row("fetch", &[Some("8"), Some("12.50")]),
        row("fetch", &[Some("9"), None]),
        Step(
            "fetch",
            Active,
            Ok(Reply::Rows {
                columns: 2,
                rows: vec![],
            }),
        ),
        ack("close", Active),
        ack("Commit", Idle),
    ]
}
fn report(r: &BodyReport) -> Vec<(usize, usize, usize, Option<SqlState>)> {
    r.completed
        .iter()
        .map(|i| (i.index, i.line, i.column, i.completion.sqlstate()))
        .collect()
}
fn values(f: &HostFrame, names: &[&str]) -> Vec<String> {
    names.iter().map(|n| f.text(n).unwrap()).collect()
}

#[test]
fn native_cursor_locals_const_and_reference_totals_match_session_interpreter() {
    for (source, build) in [
        (
            include_str!("../../examples/sql_local_hosts.rpgle"),
            compiled::sql_local_hosts::program
                as fn(&SqlProgram) -> Result<NativeSqlProgram, l400_rpg_frontend::Diagnostic>,
        ),
        (
            include_str!("../../examples/sql_body.rpgle"),
            compiled::sql_body::program,
        ),
        (
            include_str!("../../examples/sql_procedures.rpgle"),
            compiled::sql_procedures::program,
        ),
    ] {
        let p = SqlProgram::precompile(source).unwrap();
        let native = build(&p).unwrap();
        let mut a = p.host_frame(&BTreeMap::new()).unwrap();
        let mut b = native.host_frame(&BTreeMap::new()).unwrap();
        let (mut sa, ta) = fixture(cursor_steps());
        let (mut sb, tb) = fixture(cursor_steps());
        let ra = sa
            .bind_program(&p)
            .execute_body_with_status(&mut a, "State")
            .unwrap();
        let rb = sb
            .bind_program(&p)
            .execute_native_body_with_status(&native, &mut b, "State")
            .unwrap();
        assert_eq!(report(&ra), report(&rb));
        assert_eq!(
            values(&a, &["N", "Total", "State"]),
            values(&b, &["N", "Total", "State"])
        );
        assert_eq!(b.text("Total").unwrap(), "25.00");
        assert_eq!(b.text("State").unwrap(), "00000");
        if source.contains("Process(7") {
            assert_eq!(b.text("N").unwrap(), "100");
            assert_eq!(tb.borrow().events[1].2, [Some("7".into())]);
            assert!(b.text("Price").is_err());
        }
        assert_eq!(ta.borrow().events, tb.borrow().events);
        assert!(ta.borrow().steps.is_empty() && tb.borrow().steps.is_empty());
        assert_eq!(sb.transaction_state(), Idle);
    }
}

#[test]
fn native_sql_in_expression_has_live_output_before_later_operand() {
    let p = SqlProgram::precompile(include_str!("../fixtures/sql_expression.rpgle")).unwrap();
    let native = compiled::sql_expression::program(&p).unwrap();
    let (mut s, t) = fixture(vec![
        ack("Begin", Active),
        row("execute", &[Some("9")]),
        ack("Commit", Idle),
    ]);
    let mut f = native.host_frame(&BTreeMap::new()).unwrap();
    let report = s
        .bind_program(&p)
        .execute_native_body_with_status(&native, &mut f, "State")
        .unwrap();
    assert_eq!(values(&f, &["N", "R", "State"]), ["10", "20", "00000"]);
    assert_eq!(report.completed.len(), 3);
    assert_eq!(t.borrow().events[1].2, [Some("1".into())]);
    assert!(t.borrow().steps.is_empty());
}

#[test]
fn native_dml_binds_updated_reference_and_keeps_affected_rows() {
    let p = SqlProgram::precompile(include_str!("../fixtures/sql_effects.rpgle")).unwrap();
    let native = compiled::sql_effects::program(&p).unwrap();
    let (mut s, t) = fixture(vec![
        ack("Begin", Active),
        row("execute", &[Some("9")]),
        Step("execute", Active, Ok(Reply::Command { affected_rows: 3 })),
        ack("Commit", Idle),
    ]);
    let mut f = native.host_frame(&BTreeMap::new()).unwrap();
    let r = s
        .bind_program(&p)
        .execute_native_body_with_status(&native, &mut f, "State")
        .unwrap();
    assert_eq!(values(&f, &["N", "State"]), ["99", "00000"]);
    assert_eq!(r.completed.len(), 4);
    let l400_sql_session::StepCompletion::Statement(dml) = &r.completed[2].completion else {
        panic!()
    };
    assert_eq!(dml.affected_rows, 3);
    assert_eq!(t.borrow().events[2].2, [Some("11".into())]);
    assert!(
        t.borrow().events[2]
            .1
            .to_ascii_uppercase()
            .contains("UPDATE SYNTHETIC")
    );
    assert!(t.borrow().steps.is_empty());
}

#[test]
fn native_sql_error_retains_original_failure_status_and_reference_prefix() {
    let p = SqlProgram::precompile(include_str!("../fixtures/sql_effects.rpgle")).unwrap();
    let native = compiled::sql_effects::program(&p).unwrap();
    let failure = Failure::new(
        Some(SqlState::parse("40001").unwrap()),
        Origin::Backend,
        Effect::ServerReported,
        "synthetic failure payload",
    );
    let script = vec![
        ack("Begin", Active),
        Step("execute", Failed, Err(failure.clone())),
        ack("Rollback", Idle),
    ];
    let (mut sa, ta) = fixture(script.clone());
    let (mut sb, tb) = fixture(script);
    let mut a = p.host_frame(&BTreeMap::new()).unwrap();
    let mut b = native.host_frame(&BTreeMap::new()).unwrap();
    let mut ba = sa.bind_program(&p);
    let mut bb = sb.bind_program(&p);
    let ea = ba.execute_body_with_status(&mut a, "State").unwrap_err();
    let eb = bb
        .execute_native_body_with_status(&native, &mut b, "State")
        .unwrap_err();
    assert_eq!(ea.cause, eb.cause);
    assert_eq!(ea.completed.len(), 1);
    assert_eq!(eb.completed.len(), 1);
    let BodyError::Sql { error, .. } = eb.cause else {
        panic!()
    };
    assert_eq!(error.message, failure.message);
    assert_eq!(error.effect, failure.effect);
    assert_eq!(error.origin, failure.origin);
    assert_eq!(values(&a, &["N", "State"]), values(&b, &["N", "State"]));
    assert_eq!(b.text("N").unwrap(), "8");
    assert_eq!(b.text("State").unwrap(), "40001");
    assert_eq!(tb.borrow().events.len(), 2);
    assert_eq!(tb.borrow().state, Failed);
    ba.step(2, &mut a).unwrap();
    bb.step(2, &mut b).unwrap();
    assert_eq!(ta.borrow().events, tb.borrow().events);
    assert!(tb.borrow().steps.is_empty());
}

#[test]
fn native_rpg_error_after_sql_keeps_row_prefix_without_implicit_rollback() {
    let p = SqlProgram::precompile(include_str!("../fixtures/sql_expression.rpgle")).unwrap();
    let native = compiled::sql_expression::program(&p).unwrap();
    let script = vec![
        ack("Begin", Active),
        row("execute", &[Some("32767")]),
        ack("Rollback", Idle),
    ];
    let (mut sa, ta) = fixture(script.clone());
    let (mut sb, tb) = fixture(script);
    let mut a = p.host_frame(&BTreeMap::new()).unwrap();
    let mut b = native.host_frame(&BTreeMap::new()).unwrap();
    let mut ba = sa.bind_program(&p);
    let mut bb = sb.bind_program(&p);
    let ea = ba.execute_body_with_status(&mut a, "State").unwrap_err();
    let eb = bb
        .execute_native_body_with_status(&native, &mut b, "State")
        .unwrap_err();
    assert_eq!(ea.cause, eb.cause);
    assert!(matches!(eb.cause, BodyError::Rpg(_)));
    assert_eq!(eb.completed.len(), 2);
    assert_eq!(
        values(&a, &["N", "R", "State"]),
        values(&b, &["N", "R", "State"])
    );
    assert_eq!(values(&b, &["N", "R"]), ["32767", "0"]);
    assert_eq!(tb.borrow().state, Active);
    assert_eq!(tb.borrow().events.len(), 2);
    ba.step(2, &mut a).unwrap();
    bb.step(2, &mut b).unwrap();
    assert_eq!(ta.borrow().events, tb.borrow().events);
}

#[test]
fn native_sql_alias_outputs_reject_before_driver_and_preserve_frame() {
    let p = SqlProgram::precompile(include_str!("../fixtures/sql_alias_outputs.rpgle")).unwrap();
    let native = compiled::sql_alias_outputs::program(&p).unwrap();
    let (mut s, t) = fixture(vec![ack("Begin", Active), ack("Rollback", Idle)]);
    let mut f = native.host_frame(&BTreeMap::new()).unwrap();
    let mut b = s.bind_program(&p);
    let e = b.execute_native_body(&native, &mut f).unwrap_err();
    let BodyError::Sql { error, .. } = e.cause else {
        panic!()
    };
    assert_eq!(error.effect, Effect::NotSent);
    assert_eq!(f.text("N").unwrap(), "1");
    assert_eq!(t.borrow().events.len(), 1);
    b.step(2, &mut f).unwrap();
    assert!(t.borrow().steps.is_empty());
}

#[test]
fn native_module_and_session_require_identical_typed_program_before_effects() {
    let source = include_str!("../fixtures/sql_effects.rpgle");
    let p = SqlProgram::precompile(source).unwrap();
    let native = compiled::sql_effects::program(&p).unwrap();
    let other = SqlProgram::precompile(&source.replace("A+=2;", "A+=3;")).unwrap();
    assert!(compiled::sql_effects::program(&other).is_err());
    let (mut s, t) = fixture(vec![]);
    let mut f = other.host_frame(&BTreeMap::new()).unwrap();
    let mut b = s.bind_program(&other);
    let e = b.execute_native_body(&native, &mut f).unwrap_err();
    assert!(matches!(e.cause, BodyError::Rpg(_)));
    assert!(e.completed.is_empty());
    assert!(t.borrow().events.is_empty());
    assert_eq!(f.text("N").unwrap(), "7");
}

#[test]
fn native_callback_scope_expires_and_original_error_payload_is_not_boxed() {
    let p = SqlProgram::precompile(include_str!("../fixtures/sql_effects.rpgle")).unwrap();
    let native = compiled::sql_effects::program(&p).unwrap();
    let mut f = native.host_frame(&BTreeMap::new()).unwrap();
    let mut saved = None;
    #[derive(Debug, PartialEq, Eq)]
    struct Payload(Vec<u8>);
    let e = native
        .execute_with(&mut f, |i, active| {
            if let InstructionKind::Statement(plan) = i.kind() {
                assert_eq!(
                    plan.bind(active).unwrap().parameters[0].text,
                    Some("8".into())
                );
                plan.apply_row(active, &[Some("9".into())]).unwrap();
                saved = Some(active.clone());
                return Err(Payload(vec![1, 2, 3]));
            }
            Ok(())
        })
        .unwrap_err();
    let BodyError::Sql { error, .. } = e else {
        panic!()
    };
    assert_eq!(error, Payload(vec![1, 2, 3]));
    assert_eq!(f.text("N").unwrap(), "9");
    assert!(p.statements()[0].bind(saved.as_ref().unwrap()).is_err());
}

#[test]
fn native_sql_limits_match_interpreter_effect_prefix_and_error_sites() {
    let p = SqlProgram::precompile(include_str!("../../examples/sql_local_hosts.rpgle")).unwrap();
    let native = compiled::sql_local_hosts::program(&p).unwrap();
    for steps in [1, 2, 3, 5, 8, 12, 24, 64, 1000] {
        for call_depth in [1, 2, 32] {
            let limits = ExecutionLimits { steps, call_depth };
            let (mut sa, ta) = fixture(cursor_steps());
            let (mut sb, tb) = fixture(cursor_steps());
            let mut a = p.host_frame(&BTreeMap::new()).unwrap();
            let mut b = native.host_frame(&BTreeMap::new()).unwrap();
            let ra = sa
                .bind_program(&p)
                .execute_body_with_status_and_limits(&mut a, "State", limits);
            let rb = sb
                .bind_program(&p)
                .execute_native_body_with_status_and_limits(&native, &mut b, "State", limits);
            match (ra, rb) {
                (Ok(a), Ok(b)) => assert_eq!(report(&a), report(&b)),
                (Err(a), Err(b)) => {
                    assert_eq!(a.cause, b.cause, "{limits:?}");
                    assert_eq!(a.completed.len(), b.completed.len());
                }
                m => panic!("{limits:?}: {m:?}"),
            }
            assert_eq!(
                values(&a, &["N", "Total", "State"]),
                values(&b, &["N", "Total", "State"]),
                "{limits:?}"
            );
            assert_eq!(ta.borrow().events, tb.borrow().events, "{limits:?}");
        }
    }
}

#[test]
fn native_invalid_callback_context_cannot_replace_real_global_prefix() {
    let p = SqlProgram::precompile(include_str!("../fixtures/sql_effects.rpgle")).unwrap();
    let native = compiled::sql_effects::program(&p).unwrap();
    let mut f = native.host_frame(&BTreeMap::new()).unwrap();
    let other = SqlProgram::precompile("**free\ndcl-s Other int(5);exec sql select 1 into :Other;")
        .unwrap();
    let e = native
        .execute_with(&mut f, |i, active| {
            if matches!(i.kind(), InstructionKind::Statement(_)) {
                *active = other.host_frame(&BTreeMap::new()).unwrap();
            }
            Ok::<_, ()>(())
        })
        .unwrap_err();
    assert!(matches!(e, BodyError::Rpg(_)));
    assert_eq!(f.text("N").unwrap(), "8");
    assert!(f.text("Other").is_err());
}
