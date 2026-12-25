//! Real compiled RPG + record model + Session, with synthetic SQL protocol
//! replies. This suite does NOT execute a database engine or installed runtime.
use TransactionState::{Active, Failed, Idle};
use l400_format_bindings::{Kind, RecordBinding};
use l400_prtf::{PageSize, ReportPlan, Values};
use l400_rpg_frontend::{
    ExecutionLimits,
    io::{InputFile, InputSession},
    sql::{BodyError, HostFrame, HostType, SqlProgram},
};
use l400_rpg_native_example::sql_records::program;
use l400_sql_session::{
    BodyReport, CursorName, Driver, Effect, Failure, Limits, Origin, Reply, Request, Session,
    SqlState, Transaction, TransactionState,
};
use std::{
    cell::RefCell,
    collections::{BTreeMap, VecDeque},
    rc::Rc,
};
const SOURCE: &str = include_str!("../../examples/sql_records.rpgle");
const DDS: &str = include_str!("../../examples/record_input.dds");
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
        "synthetic protocol; no database engine"
    }
    fn placeholder(&self, n: usize, _: HostType) -> Result<String, Failure> {
        Ok(format!("?p{n}"))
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
    fn fetch_cursor(&mut self, _: CursorName, columns: usize, _: Limits) -> Result<Reply, Failure> {
        self.next("fetch", "", vec![], columns)
    }
    fn close_cursor(&mut self, _: CursorName) -> Result<(), Failure> {
        self.next("close", "", vec![], 0).map(|_| ())
    }
}
fn ack(op: &'static str, state: TransactionState) -> Step {
    Step(op, state, Ok(Reply::Command { affected_rows: 0 }))
}
fn row(op: &'static str, cells: &[Option<&str>]) -> Step {
    Step(
        op,
        Active,
        Ok(Reply::Rows {
            columns: cells.len(),
            rows: vec![cells.iter().map(|v| v.map(str::to_owned)).collect()],
        }),
    )
}
fn script(undo: bool) -> Vec<Step> {
    vec![
        ack("Begin", Active),
        row("execute", &[Some("2.25")]),
        ack("open", Active),
        row("fetch", &[Some("C"), Some("3"), Some("4.00")]),
        row("fetch", &[Some("D"), Some("4"), None]),
        Step(
            "fetch",
            Active,
            Ok(Reply::Rows {
                columns: 3,
                rows: vec![],
            }),
        ),
        ack("close", Active),
        Step("execute", Active, Ok(Reply::Command { affected_rows: 1 })),
        ack(if undo { "Rollback" } else { "Commit" }, Idle),
    ]
}
fn sql(steps: Vec<Step>) -> (Session<Protocol>, Rc<RefCell<Trace>>) {
    let t = Rc::new(RefCell::new(Trace {
        state: Idle,
        steps: steps.into(),
        events: vec![],
    }));
    (Session::new(Protocol(t.clone())), t)
}
fn layout() -> RecordBinding {
    RecordBinding::compile(Kind::Printer, DDS, "LINE").unwrap()
}
fn row_buffer(dept: &str, id: &str, amount: &str) -> Vec<u8> {
    layout()
        .encode(&Values::from([
            ("DEPT".into(), dept.into()),
            ("ID".into(), id.into()),
            ("AMOUNT".into(), amount.into()),
        ]))
        .unwrap()
}
fn data() -> Vec<Vec<u8>> {
    vec![
        row_buffer("A", "2", "1.25"),
        row_buffer("B", "1", "10.00"),
        row_buffer("A", "1", "2.50"),
        row_buffer("A", "2", "3.75"),
    ]
}
fn records(p: &SqlProgram, rows: &[Vec<u8>]) -> InputSession {
    let binding = p
        .bind_file("Orders", "Row", &layout(), &["DEPT", "ID"])
        .unwrap();
    p.bind_records(vec![InputFile::from_records(&binding, rows).unwrap()])
        .unwrap()
}
fn frame(p: &SqlProgram, undo: bool) -> HostFrame {
    p.host_frame(&BTreeMap::from([(
        "Undo".into(),
        if undo { "*ON" } else { "*OFF" }.into(),
    )]))
    .unwrap()
}
fn values(f: &HostFrame) -> Vec<String> {
    [
        "Row.DEPT",
        "Row.ID",
        "Row.AMOUNT",
        "Summary.ROWS",
        "Summary.ALLROWS",
        "Summary.SUBTOTAL",
        "Summary.GRAND",
        "State",
        "NullFlag",
        "Undo",
    ]
    .iter()
    .map(|n| f.text(n).unwrap())
    .collect()
}
fn same(a: &InputSession, b: &InputSession, fa: &HostFrame, fb: &HostFrame) {
    assert_eq!(values(fa), values(fb));
    assert_eq!(a.records("Orders").unwrap(), b.records("Orders").unwrap());
    assert_eq!(
        a.file_status("Orders").unwrap(),
        b.file_status("Orders").unwrap()
    );
}
fn report(r: &BodyReport) -> Vec<(usize, usize, usize, String)> {
    r.completed
        .iter()
        .map(|i| (i.index, i.line, i.column, format!("{:?}", i.completion)))
        .collect()
}
fn rendered(p: &SqlProgram, f: &HostFrame) -> String {
    let binding = RecordBinding::compile(Kind::Printer, DDS, "SUMMARY").unwrap();
    let adapter = p.bind_record("Summary", &binding).unwrap();
    let record = binding.decode(&f.encode_record(&adapter).unwrap()).unwrap();
    let report = l400_prtf::render(
        &l400_prtf::parse(DDS).unwrap(),
        &ReportPlan {
            size: PageSize::new(4, 80).unwrap(),
            header: None,
            detail: "SUMMARY".into(),
            total: None,
            sums: vec![],
        },
        &Values::new(),
        &[record],
    )
    .unwrap();
    assert_eq!(report.pages.len(), 1);
    report
        .pages
        .iter()
        .flat_map(|p| p.lines.iter().cloned())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn compiled_and_interpreted_sql_records_share_live_cells_and_exact_report() {
    let p = SqlProgram::precompile_with_records(SOURCE).unwrap();
    let native = program(&p).unwrap();
    let rows = data();
    let before = rows.clone();
    let (mut a, mut b) = (records(&p, &rows), records(&p, &rows));
    let (mut fa, mut fb) = (frame(&p, false), frame(&p, false));
    let (mut sa, ta) = sql(script(false));
    let (mut sb, tb) = sql(script(false));
    let ra = sa
        .bind_program(&p)
        .execute_body_with_records(&mut fa, &mut a, Some("State"), ExecutionLimits::default())
        .unwrap();
    let rb = sb
        .bind_program(&p)
        .execute_native_body_with_records(
            &native,
            &mut fb,
            &mut b,
            Some("State"),
            ExecutionLimits::default(),
        )
        .unwrap();
    same(&a, &b, &fa, &fb);
    assert_eq!(report(&ra), report(&rb));
    assert_eq!(ra.completed.len(), 10);
    assert_eq!(ta.borrow().events, tb.borrow().events);
    assert!(tb.borrow().steps.is_empty());
    assert_eq!(sa.transaction_state(), Idle);
    assert_eq!(sb.transaction_state(), Idle);
    assert_eq!(
        tb.borrow().events[1].2,
        [Some("2".into()), Some("1.75".into())]
    );
    assert_eq!(tb.borrow().events[2].2, [Some("2".into())]);
    assert_eq!(tb.borrow().events[7].2, [Some("22.50".into())]);
    assert_eq!(fb.text("Summary.ROWS").unwrap(), "1");
    assert_eq!(fb.text("Summary.ALLROWS").unwrap(), "5");
    assert_eq!(fb.text("Summary.GRAND").unwrap(), "22.50");
    assert_eq!(fb.text("Summary.SUBTOTAL").unwrap(), "4.00");
    assert_eq!(fb.text("NullFlag").unwrap(), "-1");
    assert_eq!(fb.text("State").unwrap(), "00000");
    assert!(fb.text("Amount").is_err() && fb.text("Wanted").is_err());
    assert_eq!(rendered(&p, &fa), rendered(&p, &fb));
    assert!(rendered(&p, &fb).contains("22.50"));
    assert_eq!(rows, before);
    let output = b.records("Orders").unwrap();
    assert_eq!(output.len(), 5);
    for row in output {
        layout().decode(&row).unwrap();
    }
}

#[test]
fn explicit_sql_rollback_does_not_undo_independent_working_records() {
    let p = SqlProgram::precompile_with_records(SOURCE).unwrap();
    let native = program(&p).unwrap();
    let (mut a, mut b) = (records(&p, &data()), records(&p, &data()));
    let (mut fa, mut fb) = (frame(&p, true), frame(&p, true));
    let (mut sa, ta) = sql(script(true));
    let (mut sb, tb) = sql(script(true));
    sa.bind_program(&p)
        .execute_body_with_records(&mut fa, &mut a, Some("State"), ExecutionLimits::default())
        .unwrap();
    sb.bind_program(&p)
        .execute_native_body_with_records(
            &native,
            &mut fb,
            &mut b,
            Some("State"),
            ExecutionLimits::default(),
        )
        .unwrap();
    same(&a, &b, &fa, &fb);
    assert_eq!(ta.borrow().events, tb.borrow().events);
    assert_eq!(tb.borrow().events.last().unwrap().0, "Rollback");
    assert_eq!(b.records("Orders").unwrap().len(), 5);
    assert_eq!(fb.text("Summary.GRAND").unwrap(), "22.50");
    assert_eq!(sb.transaction_state(), Idle);
    assert!(tb.borrow().steps.is_empty());
}

#[test]
fn sql_errors_keep_original_payload_and_record_prefix_without_implicit_operations() {
    let p = SqlProgram::precompile_with_records(SOURCE).unwrap();
    let native = program(&p).unwrap();
    for (failed_at, expected_records) in [(1, 4), (7, 5), (8, 5)] {
        let failure = Failure::new(
            Some(SqlState::parse("40001").unwrap()),
            Origin::Backend,
            Effect::ServerReported,
            "synthetic SQL failure payload",
        );
        let mut steps = script(false);
        steps[failed_at].1 = Failed;
        steps[failed_at].2 = Err(failure.clone());
        let (mut sa, ta) = sql(steps.clone());
        let (mut sb, tb) = sql(steps);
        let (mut a, mut b) = (records(&p, &data()), records(&p, &data()));
        let (mut fa, mut fb) = (frame(&p, false), frame(&p, false));
        let ea = sa
            .bind_program(&p)
            .execute_body_with_records(&mut fa, &mut a, Some("State"), ExecutionLimits::default())
            .unwrap_err();
        let eb = sb
            .bind_program(&p)
            .execute_native_body_with_records(
                &native,
                &mut fb,
                &mut b,
                Some("State"),
                ExecutionLimits::default(),
            )
            .unwrap_err();
        assert_eq!(ea.cause, eb.cause);
        assert_eq!(ea.completed.len(), eb.completed.len());
        same(&a, &b, &fa, &fb);
        assert_eq!(ta.borrow().events, tb.borrow().events);
        let BodyError::Sql { error, .. } = eb.cause else {
            panic!()
        };
        assert_eq!(error.message, failure.message);
        assert_eq!(error.origin, failure.origin);
        assert_eq!(error.effect, failure.effect);
        assert_eq!(fb.text("State").unwrap(), "40001");
        assert_eq!(b.records("Orders").unwrap().len(), expected_records);
        assert_eq!(tb.borrow().events.len(), failed_at + 1);
        assert_eq!(sb.transaction_state(), Failed);
        if failed_at == 1 {
            assert_eq!(fb.text("Row.AMOUNT").unwrap(), "1.75");
        }
    }
}

#[test]
fn record_capacity_error_keeps_sql_cursor_and_transaction_for_the_caller() {
    let p = SqlProgram::precompile_with_records(SOURCE).unwrap();
    let native = program(&p).unwrap();
    let rows = vec![row_buffer("A", "2", "1.25"); 4096];
    let (mut a, mut b) = (records(&p, &rows), records(&p, &rows));
    let (mut sa, ta) = sql(script(false));
    let (mut sb, tb) = sql(script(false));
    let (mut fa, mut fb) = (frame(&p, false), frame(&p, false));
    let mut ba = sa.bind_program(&p);
    let mut bb = sb.bind_program(&p);
    let ea = ba
        .execute_body_with_records(&mut fa, &mut a, Some("State"), ExecutionLimits::default())
        .unwrap_err();
    let eb = bb
        .execute_native_body_with_records(
            &native,
            &mut fb,
            &mut b,
            Some("State"),
            ExecutionLimits::default(),
        )
        .unwrap_err();
    assert_eq!(ea.cause, eb.cause);
    assert_eq!(ea.completed.len(), 5);
    assert_eq!(eb.completed.len(), 5);
    let BodyError::Rpg(error) = eb.cause else {
        panic!()
    };
    assert!(error.message.contains("4096"));
    same(&a, &b, &fa, &fb);
    assert_eq!(ta.borrow().events, tb.borrow().events);
    assert_eq!(tb.borrow().events.len(), 4);
    assert_eq!(tb.borrow().steps.len(), 5);
    assert_eq!(ba.into_cursors().len(), 1);
    assert_eq!(bb.into_cursors().len(), 1);
    assert_eq!(sb.transaction_state(), Active);
    let buffers = b.records("Orders").unwrap();
    assert_eq!(buffers.len(), 4096);
    assert_eq!(layout().decode(&buffers[0]).unwrap()["AMOUNT"], "2.25");
    assert_eq!(layout().decode(&buffers[1]).unwrap()["AMOUNT"], "1.25");
}

#[test]
fn combined_budget_limits_preserve_identical_sql_and_record_effect_prefixes() {
    let p = SqlProgram::precompile_with_records(SOURCE).unwrap();
    let native = program(&p).unwrap();
    for steps in [1, 2, 3, 5, 8, 12, 24, 48, 80, 128, 256, 1000] {
        for call_depth in [1, 2, 32] {
            let limits = ExecutionLimits { steps, call_depth };
            let (mut a, mut b) = (records(&p, &data()), records(&p, &data()));
            let (mut fa, mut fb) = (frame(&p, false), frame(&p, false));
            let (mut sa, ta) = sql(script(false));
            let (mut sb, tb) = sql(script(false));
            let ra = sa.bind_program(&p).execute_body_with_records(
                &mut fa,
                &mut a,
                Some("State"),
                limits,
            );
            let rb = sb.bind_program(&p).execute_native_body_with_records(
                &native,
                &mut fb,
                &mut b,
                Some("State"),
                limits,
            );
            match (ra, rb) {
                (Ok(a), Ok(b)) => assert_eq!(report(&a), report(&b)),
                (Err(a), Err(b)) => {
                    assert_eq!(a.cause, b.cause, "{limits:?}");
                    assert_eq!(a.completed.len(), b.completed.len());
                }
                m => panic!("{limits:?}: {m:?}"),
            }
            same(&a, &b, &fa, &fb);
            assert_eq!(ta.borrow().events, tb.borrow().events, "{limits:?}");
            assert_eq!(sa.transaction_state(), sb.transaction_state());
        }
    }
}

#[test]
fn combined_execution_requires_exact_record_program_and_explicit_record_binding() {
    let p = SqlProgram::precompile_with_records(SOURCE).unwrap();
    let native = program(&p).unwrap();
    let other =
        SqlProgram::precompile_with_records(&SOURCE.replace("Amount+=0.50", "Amount+=0.75"))
            .unwrap();
    assert!(program(&other).is_err());
    let (mut sa, ta) = sql(vec![]);
    let (mut sb, tb) = sql(vec![]);
    let (mut a, mut b) = (records(&other, &data()), records(&other, &data()));
    let before = a.records("Orders").unwrap();
    let (mut fa, mut fb) = (frame(&p, false), frame(&p, false));
    let ea = sa
        .bind_program(&p)
        .execute_body_with_records(&mut fa, &mut a, Some("State"), ExecutionLimits::default())
        .unwrap_err();
    let eb = sb
        .bind_program(&p)
        .execute_native_body_with_records(
            &native,
            &mut fb,
            &mut b,
            Some("State"),
            ExecutionLimits::default(),
        )
        .unwrap_err();
    assert_eq!(ea.cause, eb.cause);
    assert!(ea.completed.is_empty() && eb.completed.is_empty());
    same(&a, &b, &fa, &fb);
    assert_eq!(b.records("Orders").unwrap(), before);
    assert!(ta.borrow().events.is_empty() && tb.borrow().events.is_empty());
    assert!(sa.bind_program(&p).execute_body(&mut fa).is_err());
    assert!(
        sb.bind_program(&p)
            .execute_native_body(&native, &mut fb)
            .is_err()
    );
    assert!(ta.borrow().events.is_empty() && tb.borrow().events.is_empty());
    let mut r = records(&p, &data());
    let before = r.records("Orders").unwrap();
    assert!(r.execute(&mut fa).is_err());
    assert_eq!(r.records("Orders").unwrap(), before);
    assert_eq!(fa.text("State").unwrap(), "ZZZZZ");
}

#[test]
fn combined_api_preserves_caller_dispatch_error_type_without_boxing_or_replacement() {
    let p = SqlProgram::precompile_with_records(SOURCE).unwrap();
    let native = program(&p).unwrap();
    #[derive(Debug, PartialEq, Eq)]
    struct Payload(Vec<u8>);
    for compiled in [false, true] {
        let mut r = records(&p, &data());
        let mut f = frame(&p, false);
        let before = r.records("Orders").unwrap();
        let mut dispatch = |_: &l400_rpg_frontend::sql::SqlInstruction, _: &mut HostFrame| {
            Err(Payload(vec![1, 2, 3]))
        };
        let result = if compiled {
            native.execute_with_records(&mut f, &mut r, ExecutionLimits::default(), &mut dispatch)
        } else {
            p.execute_with_records(&mut f, &mut r, ExecutionLimits::default(), &mut dispatch)
        };
        let BodyError::Sql { error, .. } = result.unwrap_err() else {
            panic!()
        };
        assert_eq!(error, Payload(vec![1, 2, 3]));
        assert_eq!(r.records("Orders").unwrap(), before);
    }
}
