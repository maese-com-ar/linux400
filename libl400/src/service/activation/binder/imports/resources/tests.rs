//! Own linked Rust procedures, actual Session/Exchange and catalog authorities.
//! Only the SQL Driver and finite input channel are synthetic. No database,
//! installed dispatcher, history, Worker/CALL, process controls or human waits.
use super::super::{Binder, Limits, Mode, Parameter, Scalar};
use super::*;
use crate::{
    auth::{self, L400Authority},
    object,
    service::{Response, activation::tests::Fixture},
};
use l400_dspf::{DisplayPlan, Event, Frame, ScreenSize, Values};
use l400_format_bindings::response::exchange::Input;
use l400_rpg_frontend::sql::{HostType, SqlProgram};
use std::{
    cell::RefCell,
    collections::{BTreeMap, VecDeque},
    fs, io,
    path::PathBuf,
    rc::Rc,
    sync::RwLock,
};
const SOURCE: &[u8] = include_bytes!("tests.rs");
const DDS: &str =
    include_str!("../../../../../../../format_bindings/tests/response_native/display.dds");
const BACKEND: &str = "synthetic protocol driver; NO DATABASE";
mod cl_adapter;
#[derive(Default)]
pub(in crate::service::activation::binder) struct Trace {
    pub(in crate::service::activation::binder) events: Vec<String>,
}
pub(in crate::service::activation::binder) struct Synthetic {
    trace: Rc<RefCell<Trace>>,
    state: sql::TransactionState,
    pub(in crate::service::activation::binder) uncertain: bool,
    known_failure: bool,
    pub(in crate::service::activation::binder) hook: Option<Box<dyn FnMut()>>,
}
impl Synthetic {
    pub(in crate::service::activation::binder) fn new() -> (Self, Rc<RefCell<Trace>>) {
        let trace = Rc::new(RefCell::new(Trace::default()));
        (
            Self {
                trace: trace.clone(),
                state: sql::TransactionState::Idle,
                uncertain: false,
                known_failure: false,
                hook: None,
            },
            trace,
        )
    }
    fn record(&self, event: String) {
        self.trace.borrow_mut().events.push(event);
    }
}
impl Driver for Synthetic {
    fn backend(&self) -> &str {
        BACKEND
    }
    fn placeholder(&self, n: usize, _: HostType) -> Result<String, sql::Failure> {
        Ok(format!("${n}"))
    }
    fn execute(&mut self, r: sql::Request<'_>) -> Result<sql::Reply, sql::Failure> {
        self.record(format!("SQL {} {:?}", r.query, r.parameters));
        if let Some(h) = &mut self.hook {
            h();
        }
        if self.uncertain {
            self.state = sql::TransactionState::Unknown;
            return Err(sql::Failure::new(
                None,
                sql::Origin::Transport,
                sql::Effect::Unknown,
                "synthetic acknowledgement lost; not replayed",
            ));
        }
        if self.known_failure {
            self.state = sql::TransactionState::Failed;
            return Err(sql::Failure::new(
                Some(sql::SqlState::DATA),
                sql::Origin::Backend,
                sql::Effect::ServerReported,
                "synthetic known server failure",
            ));
        }
        Ok(sql::Reply::Rows {
            columns: 1,
            rows: vec![vec![Some("37".into())]],
        })
    }
    fn transaction_state(&self) -> sql::TransactionState {
        self.state
    }
    fn transaction(&mut self, t: sql::Transaction) -> Result<(), sql::Failure> {
        self.record(format!("{t:?}"));
        self.state = if t == sql::Transaction::Begin {
            sql::TransactionState::Active
        } else {
            sql::TransactionState::Idle
        };
        Ok(())
    }
    fn open_cursor(&mut self, n: sql::CursorName, r: sql::Request<'_>) -> Result<(), sql::Failure> {
        self.record(format!("OPEN {n} {}", r.query));
        Ok(())
    }
    fn fetch_cursor(
        &mut self,
        n: sql::CursorName,
        _: usize,
        _: sql::Limits,
    ) -> Result<sql::Reply, sql::Failure> {
        self.record(format!("FETCH {n}"));
        Ok(sql::Reply::Rows {
            columns: 1,
            rows: vec![vec![Some("41".into())]],
        })
    }
    fn close_cursor(&mut self, n: sql::CursorName) -> Result<(), sql::Failure> {
        self.record(format!("CLOSE {n}"));
        Ok(())
    }
}
pub(in crate::service::activation::binder) struct State {
    program: SqlProgram,
    frame: HostFrame,
    cursor: Option<sql::Cursor>,
    entries: u32,
}
pub(in crate::service::activation::binder) fn state() -> State {
    let program=SqlProgram::precompile("**free\ndcl-s N int(5) inz(0);\ndcl-s Filter int(5) inz(2);\nexec sql select n into :N from synthetic where n >= :Filter;\n").unwrap();
    let frame = program.host_frame(&BTreeMap::new()).unwrap();
    State {
        program,
        frame,
        cursor: None,
        entries: 0,
    }
}
fn export(name: &str) -> Export {
    Export {
        name: name.into(),
        native_symbol: format!("own_{}_resources_v1", name.to_ascii_lowercase()),
        semantic_version: 1,
        parameters: vec![
            Parameter {
                name: "MODE".into(),
                mode: Mode::Value,
                scalar: Scalar::Int16,
            },
            Parameter {
                name: "AMOUNT".into(),
                mode: Mode::CopyOut,
                scalar: Scalar::Decimal {
                    precision: 18,
                    scale: 2,
                },
            },
        ],
        result: Some(Scalar::Int16),
        context: CONTEXT.into(),
    }
}
fn root(
    _: &mut State,
    args: &mut Arguments<'_>,
    c: &mut Context<'_, '_, State>,
) -> Result<Option<String>, String> {
    let mode = args.get(0)?.to_string();
    let mut response = None;
    c.invoke("LEAF", &[&mode], |r| response = Some(r))?;
    let r = response.ok_or("No accepted service reply")?;
    for (i, v) in r.values {
        args.set(i as usize, v)?;
    }
    Ok(r.result)
}
pub(in crate::service::activation::binder) fn leaf<G>(
    s: &mut State,
    args: &mut Arguments<'_>,
    c: &mut Context<'_, '_, G>,
) -> Result<Option<String>, String> {
    s.entries += 1;
    let mode = args.get(0)?.parse::<i16>().unwrap();
    let mut amount = "0.00".to_string();
    let result = match mode {
        0 => {
            c.sql(s.program.statements()[0], &mut s.frame)
                .map_err(|e| e.to_string())?;
            amount = format!("{}.00", s.frame.text("N").unwrap());
            s.entries.to_string()
        }
        1 | 2 => {
            c.transaction(if mode == 1 {
                sql::Transaction::Commit
            } else {
                sql::Transaction::Rollback
            })
            .map_err(|e| e.to_string())?;
            "1".into()
        }
        3 | 8 | 9 => {
            let mut data = records();
            if mode == 9 {
                c.sql(s.program.statements()[0], &mut s.frame)
                    .map_err(|e| e.to_string())?;
                data.values.insert(
                    "AMOUNT".into(),
                    format!("{}.00", s.frame.text("N").unwrap()),
                );
            }
            let complete = c
                .display(
                    if mode == 8 { "UNDECLARED" } else { "SCREEN" },
                    &mut data,
                    |_| Ok(vec![]),
                )
                .map_err(|e| e.to_string())?;
            amount = data.values["AMOUNT"].clone();
            match complete {
                display::Completion::Function { .. } => "1",
                display::Completion::Cancelled => "3",
                display::Completion::Enter(_) => "4",
                display::Completion::EndOfInput => "5",
                display::Completion::Exited => "6",
            }
            .into()
        }
        4 => {
            let _caught = c.sql(s.program.statements()[0], &mut s.frame);
            "99".into()
        }
        5 => {
            s.cursor = Some(
                c.open_cursor(s.program.statements()[0], &s.frame)
                    .map_err(|e| e.to_string())?,
            );
            "1".into()
        }
        6 => {
            let cursor = s.cursor.as_ref().ok_or("Missing resident cursor")?;
            let output=SqlProgram::precompile("**free\ndcl-s N int(5);exec sql declare C cursor for select n from synthetic;exec sql fetch C into :N;").unwrap();
            let l400_rpg_frontend::sql::InstructionKind::FetchCursor {
                output: binding, ..
            } = output.instructions()[1].kind()
            else {
                unreachable!()
            };
            if !c.owns_cursor(cursor).map_err(|e| e.to_string())? {
                return Err("Foreign/ended cursor".into());
            }
            c.fetch_into(cursor, binding, &mut s.frame)
                .map_err(|e| e.to_string())?;
            amount = format!("{}.00", s.frame.text("N").unwrap());
            c.close_cursor(cursor).map_err(|e| e.to_string())?;
            s.cursor = None;
            "1".into()
        }
        _ => return Err("Unsupported fixture operation".into()),
    };
    args.set(1, amount)?;
    Ok(Some(result))
}
fn install(f: &Fixture, name: &str, bytes: &[u8], id: &str) {
    let source = f.root.path().join("APP/COUNTER");
    let path = f.root.path().join("APP").join(name);
    fs::write(&path, bytes).unwrap();
    for a in xattr::list(&source).unwrap() {
        xattr::set(&path, &a, &xattr::get(&source, &a).unwrap().unwrap()).unwrap();
    }
    xattr::set(path, object::L400_ID_ATTR, id.as_bytes()).unwrap();
}
fn registration(
    name: &str,
    imports: Vec<Import>,
    requirements: Requirements,
    entry: Entry<State>,
) -> Registry<State> {
    let e = export(name);
    registry(
        descriptor(
            name.into(),
            "reviewed-own-rust-source".into(),
            vec![e.clone()],
        ),
        profile(imports),
        requirements,
        SOURCE.into(),
        vec![LinkedExport { contract: e, entry }],
        || Ok(state()),
    )
    .unwrap()
}
fn binder(f: &Fixture, requirements: Requirements) -> (Binder<State>, Descriptor) {
    let leaf = registration("LEAF", vec![], requirements, leaf);
    let i = Import {
        alias: "LEAF".into(),
        service: "APP/LEAF".into(),
        object_id: "own-leaf".into(),
        artifact_sha256: crate::spool::digest(&leaf.artifact().unwrap()),
        export: leaf.descriptor().exports[0].clone(),
    };
    let root = registration(
        "ROOT",
        vec![i],
        Requirements {
            cl: false,
            sql: true,
            display: None,
        },
        root,
    );
    let d = root.descriptor().clone();
    for (n, id, r) in [("ROOT", "own-root", &root), ("LEAF", "own-leaf", &leaf)] {
        install(f, n, &r.artifact().unwrap(), id);
    }
    (Binder::new(2, 8, vec![root, leaf]).unwrap(), d)
}
fn sql_requirements() -> Requirements {
    Requirements {
        cl: false,
        sql: true,
        display: None,
    }
}
fn limits() -> Limits {
    Limits {
        work: 30,
        calls: 8,
        depth: 4,
    }
}
fn run(g: &Graph<'_, State>, scope: &mut Scope<'_, Synthetic>, e: &Export, mode: &str) -> Reply {
    let mut out = [165; 256];
    let n = g
        .invoke_with_resources(scope, e, &[mode], limits(), &mut out)
        .unwrap();
    assert!(out[n..].iter().all(|x| *x == 165));
    serde_json::from_slice(&out[..n]).unwrap()
}
fn denied(g: &Graph<'_, State>, scope: &mut Scope<'_, Synthetic>, e: &Export, mode: &str) {
    let mut out = [165; 256];
    assert!(
        g.invoke_with_resources(scope, e, &[mode], limits(), &mut out)
            .is_err()
    );
    assert_eq!(out, [165; 256]);
}
pub(in crate::service::activation::binder) fn event_count(t: &Rc<RefCell<Trace>>) -> usize {
    t.borrow().events.len()
}
#[test]
fn caller_and_nested_callee_share_explicit_transaction_without_return_cleanup() {
    let f = Fixture::new();
    let (b, d) = binder(&f, sql_requirements());
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let lock = RwLock::new(());
    let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &d).unwrap();
    let (driver, trace) = Synthetic::new();
    let mut session = Session::new(driver);
    session.transaction(sql::Transaction::Begin).unwrap();
    let mut scope = Scope::new(&b, &o, &j, &mut session, None).unwrap();
    let first = run(&g, &mut scope, &d.exports[0], "0");
    assert_eq!(first.values, vec![(1, "37.00".into())]);
    assert_eq!(first.result.as_deref(), Some("1"));
    assert_eq!(
        scope.session().transaction_state(),
        sql::TransactionState::Active
    );
    assert_eq!(
        run(&g, &mut scope, &d.exports[0], "0").result.as_deref(),
        Some("2")
    );
    assert_eq!(event_count(&trace), 3); // BEGIN and two real Session dispatches
    run(&g, &mut scope, &d.exports[0], "1");
    assert_eq!(
        scope.session().transaction_state(),
        sql::TransactionState::Idle
    );
    assert_eq!(
        scope
            .session()
            .transaction(sql::Transaction::Rollback)
            .unwrap_err()
            .state,
        Some(sql::SqlState::NO_TRANSACTION)
    );
    scope
        .session()
        .transaction(sql::Transaction::Begin)
        .unwrap();
    run(&g, &mut scope, &d.exports[0], "2");
    assert_eq!(
        scope.session().transaction_state(),
        sql::TransactionState::Idle
    );
    assert_eq!(
        trace
            .borrow()
            .events
            .iter()
            .filter(|x| x.as_str() == "Commit")
            .count(),
        1
    );
    assert_eq!(trace.borrow().events.last().unwrap(), "Rollback");
}
#[test]
fn cursor_and_transaction_remain_caller_owned_across_returns_and_loan_drop() {
    let f = Fixture::new();
    let (b, d) = binder(&f, sql_requirements());
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let lock = RwLock::new(());
    let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &d).unwrap();
    let (driver, trace) = Synthetic::new();
    let mut session = Session::new(driver);
    session.transaction(sql::Transaction::Begin).unwrap();
    {
        let mut scope = Scope::new(&b, &o, &j, &mut session, None).unwrap();
        run(&g, &mut scope, &d.exports[0], "5");
    }
    assert_eq!(event_count(&trace), 2);
    assert_eq!(session.transaction_state(), sql::TransactionState::Active);
    {
        let mut scope = Scope::new(&b, &o, &j, &mut session, None).unwrap();
        assert_eq!(
            run(&g, &mut scope, &d.exports[0], "6").values,
            vec![(1, "41.00".into())]
        );
    }
    assert_eq!(event_count(&trace), 4);
    assert_eq!(session.transaction_state(), sql::TransactionState::Active);
    session.transaction(sql::Transaction::Rollback).unwrap();
}
#[test]
fn resource_loan_cannot_cross_jobs_managers_or_closed_job_generations() {
    let f = Fixture::new();
    let (b, d) = binder(&f, sql_requirements());
    let a = f.owner(0);
    let ja = b.open(&a).unwrap();
    let other = f.owner(1);
    let jb = b.open(&other).unwrap();
    let lock = RwLock::new(());
    let ga = Graph::link(&b, &a, &ja, &lock, "APP/ROOT", &d).unwrap();
    let gb = Graph::link(&b, &other, &jb, &lock, "APP/ROOT", &d).unwrap();
    let (driver, trace) = Synthetic::new();
    let mut session = Session::new(driver);
    let mut scope = Scope::new(&b, &a, &ja, &mut session, None).unwrap();
    denied(&gb, &mut scope, &d.exports[0], "0");
    assert_eq!(event_count(&trace), 0);
    assert_eq!(
        run(&ga, &mut scope, &d.exports[0], "0").result.as_deref(),
        Some("1")
    );
    let (driver, other_trace) = Synthetic::new();
    let mut separate = Session::new(driver);
    let mut loan = Scope::new(&b, &other, &jb, &mut separate, None).unwrap();
    assert_eq!(
        run(&gb, &mut loan, &d.exports[0], "0").result.as_deref(),
        Some("1")
    );
    assert_eq!(event_count(&other_trace), 1);
    b.close(&a, &ja).unwrap();
    let reopened = b.open(&a).unwrap();
    let fresh = Graph::link(&b, &a, &reopened, &lock, "APP/ROOT", &d).unwrap();
    denied(&fresh, &mut scope, &d.exports[0], "0");
    assert_eq!(event_count(&trace), 1);
    let second = Binder::new(
        2,
        8,
        vec![registration("LEAF", vec![], sql_requirements(), leaf)],
    )
    .unwrap();
    assert!(Scope::new(&second, &a, &reopened, &mut separate, None).is_err());
}
#[test]
fn caught_uncertain_sql_cannot_publish_success_or_replay() {
    let f = Fixture::new();
    let (b, d) = binder(&f, sql_requirements());
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let lock = RwLock::new(());
    let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &d).unwrap();
    let (mut driver, trace) = Synthetic::new();
    driver.uncertain = true;
    let mut session = Session::new(driver);
    let mut scope = Scope::new(&b, &o, &j, &mut session, None).unwrap();
    denied(&g, &mut scope, &d.exports[0], "4");
    assert!(!scope.session().is_usable());
    assert_eq!(
        scope.session().transaction_state(),
        sql::TransactionState::Unknown
    );
    denied(&g, &mut scope, &d.exports[0], "0");
    assert_eq!(event_count(&trace), 1);
}
fn deny(path: PathBuf, profile: String) {
    auth::set_object_authorities(
        &path,
        &[
            (profile, L400Authority::Exclude),
            ("*PUBLIC".into(), L400Authority::Exclude),
        ]
        .into(),
    )
    .unwrap();
}
#[test]
fn late_a3_withholds_copy_out_but_does_not_compensate_sql_effects() {
    let f = Fixture::new();
    let (b, d) = binder(&f, sql_requirements());
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let lock = RwLock::new(());
    let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &d).unwrap();
    let (mut driver, trace) = Synthetic::new();
    let path = f.root.path().join("APP/LEAF");
    let profile = o.identity.profile.clone();
    driver.hook = Some(Box::new(move || deny(path.clone(), profile.clone())));
    let mut session = Session::new(driver);
    session.transaction(sql::Transaction::Begin).unwrap();
    let mut scope = Scope::new(&b, &o, &j, &mut session, None).unwrap();
    denied(&g, &mut scope, &d.exports[0], "0");
    assert_eq!(event_count(&trace), 2);
    assert_eq!(
        scope.session().transaction_state(),
        sql::TransactionState::Active
    );
    assert!(scope.session().is_usable());
}
pub(in crate::service::activation::binder) struct Catalog<'a> {
    f: &'a Fixture,
    manager: crate::service::spool::Manager,
    lock: RwLock<()>,
    index: usize,
    pub(in crate::service::activation::binder) calls: usize,
}
impl display::CatalogSession for Catalog<'_> {
    fn display_snapshot(&mut self, reference: &str) -> io::Result<Response> {
        self.calls += 1;
        let s = self.f.session(self.index);
        let mut r = match self.manager.execute(
            s,
            "L400DSPDSP",
            &format!("DSPF({})", crate::cl::quote_value(reference)),
            &self.lock,
            None,
        ) {
            Ok(r) => r,
            Err(e) => Response::status("CPF0001", e),
        };
        r.session = Some(s.info());
        Ok(r)
    }
}
pub(in crate::service::activation::binder) fn catalog(f: &Fixture, index: usize) -> Catalog<'_> {
    f.rights("APP", L400Authority::Change);
    let source = f.root.path().join("APP/QDDSSRC");
    fs::create_dir(&source).unwrap();
    crate::context::with_context(&f.session(0).context, || {
        crate::catalog_object(&source, "*FILE", Some("SRC"), None).unwrap()
    });
    fs::write(source.join("DISPLAY"), DDS).unwrap();
    let manager = crate::service::spool::Manager::new(f.root.path());
    manager
        .execute(
            f.session(0),
            "CRTDSPF",
            "FILE(APP/DISPLAY) SRCFILE(APP/QDDSSRC) SRCMBR(DISPLAY)",
            &RwLock::new(()),
            None,
        )
        .unwrap();
    f.rights("APP", L400Authority::Use);
    Catalog {
        f,
        manager,
        lock: RwLock::new(()),
        index,
        calls: 0,
    }
}
#[derive(Default)]
pub(in crate::service::activation::binder) struct Screen {
    pub(in crate::service::activation::binder) events: VecDeque<Input>,
    pub(in crate::service::activation::binder) frames: Vec<Frame>,
    pub(in crate::service::activation::binder) reads: usize,
    pub(in crate::service::activation::binder) hook: Option<Box<dyn FnMut()>>,
}
impl display::DisplayTransport for Screen {
    fn present(&mut self, f: &Frame, _: Option<&str>) -> Result<(), String> {
        self.frames.push(f.clone());
        Ok(())
    }
    fn read(&mut self) -> Result<Input, String> {
        self.reads += 1;
        if let Some(h) = &mut self.hook {
            h();
        }
        Ok(self.events.pop_front().unwrap_or(Input::EndOfInput))
    }
}
pub(in crate::service::activation::binder) fn prepared(
    c: &mut Catalog<'_>,
) -> display::CatalogedExchange {
    display::CatalogedExchange::prepare(
        c,
        "APP/DISPLAY",
        DisplayPlan {
            size: ScreenSize::new(24, 80).unwrap(),
            format: "FORM".into(),
            subfile: None,
        },
        8,
    )
    .unwrap()
}
pub(in crate::service::activation::binder) fn records() -> display::ProgramData {
    display::ProgramData {
        values: Values::from([
            ("TITLE".into(), "Loan".into()),
            ("AMOUNT".into(), "1.00".into()),
        ]),
        rows: vec![],
    }
}
#[test]
fn real_catalog_exchange_preserves_cf_ca_cancel_and_single_use() {
    for (key, result, amount) in [
        (Some(17), "1", "2.34"),
        (Some(12), "1", "1.00"),
        (None, "3", "1.00"),
    ] {
        let f = Fixture::new();
        let mut cat = catalog(&f, 0);
        let exchange = prepared(&mut cat);
        let mut screen = Screen {
            events: [
                Input::Event(Event::Replace("2.34".into())),
                key.map_or(Input::Cancel, |k| Input::Event(Event::Function(k))),
            ]
            .into(),
            ..Default::default()
        };
        {
            let mut display =
                DisplayLoan::new("SCREEN".into(), exchange, &mut cat, &mut screen).unwrap();
            let requirements = Requirements {
                cl: false,
                sql: true,
                display: Some(display.contract().clone()),
            };
            let (b, d) = binder(&f, requirements);
            let o = f.owner(0);
            let j = b.open(&o).unwrap();
            let lock = RwLock::new(());
            let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &d).unwrap();
            let (driver, trace) = Synthetic::new();
            let mut session = Session::new(driver);
            let mut scope = Scope::new(&b, &o, &j, &mut session, Some(&mut display)).unwrap();
            let r = run(&g, &mut scope, &d.exports[0], "3");
            assert_eq!(r.result.as_deref(), Some(result));
            assert_eq!(r.values, vec![(1, amount.into())]);
            assert_eq!(event_count(&trace), 0);
            denied(&g, &mut scope, &d.exports[0], "3");
        }
        assert_eq!(screen.reads, 2);
        assert_eq!(screen.frames.len(), 2);
        assert!(cat.calls >= 5);
    }
}
#[test]
fn display_owner_capabilities_and_pinned_definition_reject_before_use() {
    let f = Fixture::new();
    let mut cat = catalog(&f, 0);
    let exchange = prepared(&mut cat);
    let mut screen = Screen::default();
    let mut display = DisplayLoan::new("SCREEN".into(), exchange, &mut cat, &mut screen).unwrap();
    let mut requirements = Requirements {
        cl: false,
        sql: false,
        display: Some(display.contract().clone()),
    };
    requirements.display.as_mut().unwrap().manifest_sha256 = "0".repeat(64);
    let (b, d) = binder(&f, requirements);
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let lock = RwLock::new(());
    let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &d).unwrap();
    let (driver, trace) = Synthetic::new();
    let mut session = Session::new(driver);
    let other = f.owner(1);
    let other_job = b.open(&other).unwrap();
    assert!(Scope::new(&b, &other, &other_job, &mut session, Some(&mut display)).is_err());
    let mut scope = Scope::new(&b, &o, &j, &mut session, Some(&mut display)).unwrap();
    denied(&g, &mut scope, &d.exports[0], "0");
    denied(&g, &mut scope, &d.exports[0], "3");
    denied(&g, &mut scope, &d.exports[0], "8");
    assert_eq!(event_count(&trace), 0);
    drop(scope);
    drop(display);
    assert_eq!(screen.reads, 0);
    assert!(screen.frames.is_empty());
}
#[test]
fn late_service_revocation_after_display_input_withholds_reply_without_replay() {
    let f = Fixture::new();
    let mut cat = catalog(&f, 0);
    let exchange = prepared(&mut cat);
    let path = f.root.path().join("APP/LEAF");
    let profile = f.owner(0).identity.profile.clone();
    let mut screen = Screen {
        events: [Input::Event(Event::Function(17))].into(),
        hook: Some(Box::new(move || deny(path.clone(), profile.clone()))),
        ..Default::default()
    };
    {
        let mut display =
            DisplayLoan::new("SCREEN".into(), exchange, &mut cat, &mut screen).unwrap();
        let (b, d) = binder(
            &f,
            Requirements {
                cl: false,
                sql: true,
                display: Some(display.contract().clone()),
            },
        );
        let o = f.owner(0);
        let j = b.open(&o).unwrap();
        let lock = RwLock::new(());
        let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &d).unwrap();
        let (driver, _) = Synthetic::new();
        let mut session = Session::new(driver);
        let mut scope = Scope::new(&b, &o, &j, &mut session, Some(&mut display)).unwrap();
        denied(&g, &mut scope, &d.exports[0], "3");
        denied(&g, &mut scope, &d.exports[0], "3");
    }
    assert_eq!(screen.reads, 1);
    assert_eq!(screen.frames.len(), 1);
}
#[test]
fn explicit_version_boundary_and_capabilities_are_part_of_exact_artifact() {
    let e = export("LEAF");
    let r = registration("LEAF", vec![], sql_requirements(), leaf);
    let mut old = r.descriptor().clone();
    old.descriptor_version = 2;
    assert!(old.validate().is_err());
    let old_profile = super::super::Profile {
        profile_version: 1,
        context: super::super::CONTEXT.into(),
        imports: vec![],
    };
    assert!(
        registry(
            descriptor("X".into(), "own".into(), vec![e.clone()]),
            old_profile,
            sql_requirements(),
            SOURCE.into(),
            vec![LinkedExport {
                contract: e,
                entry: leaf
            }],
            || Ok(state())
        )
        .is_err()
    );
    let mut changed = sql_requirements();
    changed.sql = false;
    assert!(changed.validate().is_err());
    let f = Fixture::new();
    let (b, d) = binder(&f, sql_requirements());
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let lock = RwLock::new(());
    let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &d).unwrap();
    let mut out = [165; 256];
    assert!(g.invoke(&d.exports[0], &["0"], limits(), &mut out).is_err());
    assert_eq!(out, [165; 256]);
}
#[test]
fn known_sql_failure_retains_state_and_allows_explicit_callee_rollback() {
    let f = Fixture::new();
    let (b, d) = binder(&f, sql_requirements());
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let lock = RwLock::new(());
    let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &d).unwrap();
    let (mut driver, trace) = Synthetic::new();
    driver.known_failure = true;
    let mut session = Session::new(driver);
    session.transaction(sql::Transaction::Begin).unwrap();
    let mut scope = Scope::new(&b, &o, &j, &mut session, None).unwrap();
    assert_eq!(
        run(&g, &mut scope, &d.exports[0], "4").result.as_deref(),
        Some("99")
    );
    assert!(scope.session().is_usable());
    assert_eq!(
        scope.session().transaction_state(),
        sql::TransactionState::Failed
    );
    assert_eq!(event_count(&trace), 2);
    denied(&g, &mut scope, &d.exports[0], "1");
    assert_eq!(event_count(&trace), 2);
    run(&g, &mut scope, &d.exports[0], "2");
    assert_eq!(trace.borrow().events.last().unwrap(), "Rollback");
}
#[test]
fn actual_nested_sql_result_is_presented_and_edited_by_the_same_display_exchange() {
    let f = Fixture::new();
    let mut cat = catalog(&f, 0);
    let exchange = prepared(&mut cat);
    let mut screen = Screen {
        events: [
            Input::Event(Event::Replace("38.25".into())),
            Input::Event(Event::Function(17)),
        ]
        .into(),
        ..Default::default()
    };
    {
        let mut display =
            DisplayLoan::new("SCREEN".into(), exchange, &mut cat, &mut screen).unwrap();
        let (b, d) = binder(
            &f,
            Requirements {
                cl: false,
                sql: true,
                display: Some(display.contract().clone()),
            },
        );
        let o = f.owner(0);
        let j = b.open(&o).unwrap();
        let lock = RwLock::new(());
        let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &d).unwrap();
        let (driver, trace) = Synthetic::new();
        let mut session = Session::new(driver);
        session.transaction(sql::Transaction::Begin).unwrap();
        let mut scope = Scope::new(&b, &o, &j, &mut session, Some(&mut display)).unwrap();
        assert_eq!(
            run(&g, &mut scope, &d.exports[0], "9").values,
            vec![(1, "38.25".into())]
        );
        assert_eq!(event_count(&trace), 2);
        assert_eq!(
            scope.session().transaction_state(),
            sql::TransactionState::Active
        );
    }
    assert_eq!(screen.reads, 2);
    let frame = screen.frames[0].lines.join("\n");
    assert!(frame.contains("37.00"));
}
#[test]
fn sql_and_display_share_budget_without_refund_or_automatic_rollback() {
    let f = Fixture::new();
    let mut cat = catalog(&f, 0);
    let exchange = prepared(&mut cat);
    let mut screen = Screen::default();
    {
        let mut display =
            DisplayLoan::new("SCREEN".into(), exchange, &mut cat, &mut screen).unwrap();
        let (b, d) = binder(
            &f,
            Requirements {
                cl: false,
                sql: true,
                display: Some(display.contract().clone()),
            },
        );
        let o = f.owner(0);
        let j = b.open(&o).unwrap();
        let lock = RwLock::new(());
        let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &d).unwrap();
        let (driver, trace) = Synthetic::new();
        let mut session = Session::new(driver);
        session.transaction(sql::Transaction::Begin).unwrap();
        let mut scope = Scope::new(&b, &o, &j, &mut session, Some(&mut display)).unwrap();
        let mut out = [165; 256];
        let mut bounded = limits();
        bounded.work = 3; // root entry + callee entry + SQL; no work left for display
        assert!(
            g.invoke_with_resources(&mut scope, &d.exports[0], &["9"], bounded, &mut out)
                .is_err()
        );
        assert_eq!(out, [165; 256]);
        assert_eq!(event_count(&trace), 2);
        assert_eq!(
            scope.session().transaction_state(),
            sql::TransactionState::Active
        );
    }
    assert_eq!(screen.reads, 0);
    assert!(screen.frames.is_empty());
}
