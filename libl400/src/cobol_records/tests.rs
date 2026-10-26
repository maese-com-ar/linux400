//! Real Session/JobDriver/Server and own native COBOL. Only storage, locking,
//! authority changes and transaction receipts below are synthetic and finite.
use super::*;
use crate::{
    embedded_sql::{
        Backend, JobDriver, Server, Transport,
        wire::{self, Tx},
    },
    service::ResultTable,
};
#[cfg(feature = "native-cobol-record-tests")]
use l400_rpg_frontend::cobol_records::with_io;
use l400_sql_session::{Transaction, TransactionState};
use std::{
    collections::BTreeSet,
    sync::{Arc, Mutex},
};
#[derive(Clone)]
struct Cursor {
    member: String,
    next: usize,
    current: Option<(i32, u64)>,
    update: bool,
    reverse: bool,
}
struct State {
    tx: Tx,
    generation: u64,
    rows: BTreeMap<(String, i32), Option<String>>,
    committed: BTreeMap<(String, i32), Option<String>>,
    cursors: BTreeMap<String, Cursor>,
    locks: BTreeSet<(String, i32)>,
    trace: Vec<String>,
    fail: Option<wire::Fault>,
    bad_type: bool,
    bad_schema: bool,
    uncertain_write: bool,
}
fn initial() -> State {
    let rows = BTreeMap::from([
        (("M1".into(), 1), Some("9007199254740992.03".into())),
        (("M1".into(), 2), None),
        (("M2".into(), 1), Some("4.25".into())),
    ]);
    State {
        tx: Tx::Idle,
        generation: 0,
        committed: rows.clone(),
        rows,
        cursors: BTreeMap::new(),
        locks: BTreeSet::new(),
        trace: vec![],
        fail: None,
        bad_type: false,
        bad_schema: false,
        uncertain_write: false,
    }
}
fn cells(v: &[&str]) -> Vec<Option<String>> {
    v.iter().map(|v| Some((*v).into())).collect()
}
fn out(status: &str) -> CommandOutput {
    CommandOutput {
        message: String::new(),
        tables: vec![ResultTable {
            columns: vec!["STATUS".into()],
            rows: vec![cells(&[status])],
        }],
    }
}
fn command(s: &mut State, raw: &str) -> Result<CommandOutput, wire::Fault> {
    let p = cl::parse_fields(raw).unwrap();
    let op = &p["OP"];
    let id = &p["ID"];
    s.trace.push(format!("{op}:{id}"));
    if let Some(e) = s.fail.take() {
        if e.effect == "Unknown" {
            s.tx = Tx::Unknown;
        }
        return Err(e);
    }
    if op == "OPEN" {
        assert!(matches!(p["FILE"].as_str(), "LIB/PF" | "LIB/VIEW"));
        let member = if p["MBR"] == "*FIRST" {
            "M1"
        } else {
            &p["MBR"]
        };
        assert!(matches!(member, "M1" | "M2"));
        if s.cursors.contains_key(id) {
            return Err(wire::Fault::local("24000", "Existing cursor"));
        }
        s.cursors.insert(
            id.clone(),
            Cursor {
                member: member.into(),
                next: 0,
                current: None,
                update: p["MODE"] == "*UPDATE",
                reverse: p["FILE"] == "LIB/VIEW",
            },
        );
        let mut r = out("00");
        r.tables.push(ResultTable {
            columns: ["OBJECT_ID", "LIBRARY", "FILE", "MEMBER", "MODE"]
                .map(str::to_string)
                .to_vec(),
            rows: vec![cells(&[
                "71",
                "LIB",
                p["FILE"].split('/').next_back().unwrap(),
                member,
                &p["MODE"],
            ])],
        });
        r.tables.push(ResultTable {
            columns: [
                "FORMAT", "ORDINAL", "FIELD", "TYPE", "LENGTH", "DECIMALS", "NULL", "KEY", "TEXT",
                "ORDER",
            ]
            .map(str::to_string)
            .to_vec(),
            rows: vec![
                cells(&[
                    "LINE",
                    "1",
                    "ORDNO",
                    "DEC",
                    if s.bad_schema { "4" } else { "5" },
                    "0",
                    "*NO",
                    "1",
                    "",
                    "ASC",
                ]),
                cells(&["LINE", "2", "AMOUNT", "DEC", "18", "2", "*YES", "", "", ""]),
            ],
        });
        return Ok(r);
    }
    let mut c = s
        .cursors
        .remove(id)
        .ok_or_else(|| wire::Fault::local("24000", "No cursor"))?;
    if op == "CLOSE" {
        return Ok(out("00"));
    }
    let result = (|| {
        if c.update && s.tx != Tx::Active {
            return Err(wire::Fault::local("25000", "Caller transaction required"));
        }
        let mut ids = s
            .rows
            .keys()
            .filter(|(m, _)| m == &c.member)
            .map(|(_, id)| *id)
            .collect::<Vec<_>>();
        if c.reverse {
            ids.reverse();
        }
        if matches!(op.as_str(), "READ" | "CHAIN") {
            let id = if op == "CHAIN" {
                let key: Vec<String> = serde_json::from_str(&p["KEYS"]).unwrap();
                assert_eq!(key.len(), 1);
                let n = key[0].parse::<i32>().unwrap();
                ids.iter().position(|i| *i == n)
            } else {
                (c.next < ids.len()).then_some(c.next)
            };
            let Some(n) = id else {
                c.current = None;
                return Ok(out(if op == "READ" { "10" } else { "23" }));
            };
            let id = ids[n];
            c.next = n + 1;
            c.current = Some((id, s.generation));
            let key = (c.member.clone(), id);
            if c.update {
                s.locks.insert(key.clone());
            }
            let mut r = out("00");
            r.tables.push(ResultTable {
                columns: ["RRN", "ORDNO", "AMOUNT"].map(str::to_string).to_vec(),
                rows: vec![vec![
                    Some((id + 100).to_string()),
                    Some(id.to_string()),
                    if s.bad_type {
                        Some("1.005".into())
                    } else {
                        s.rows[&key].clone()
                    },
                ]],
            });
            return Ok(r);
        }
        assert!(matches!(op.as_str(), "WRITE" | "UPDATE"));
        assert!(c.update && s.tx == Tx::Active);
        let v: BTreeMap<String, Option<String>> = serde_json::from_str(&p["VALUES"]).unwrap();
        assert_eq!(v.len(), 2);
        let id = v["ORDNO"].as_deref().unwrap().parse::<i32>().unwrap();
        let key = (c.member.clone(), id);
        if op == "WRITE" && s.rows.contains_key(&key) {
            c.current = None;
            return Err(wire::Fault::local("23505", "Duplicate record"));
        }
        if op == "UPDATE" && c.current != Some((id, s.generation)) {
            return Err(wire::Fault::local(
                "24000",
                "Stale current/transaction generation",
            ));
        }
        c.current = None;
        s.locks.insert(key.clone());
        s.rows.insert(key, v["AMOUNT"].clone());
        if s.uncertain_write {
            s.tx = Tx::Unknown;
            return Err(wire::Fault::unknown(
                "synthetic applied write with uncertain receipt",
            ));
        }
        Ok(out("00"))
    })();
    s.cursors.insert(id.clone(), c);
    result
}
struct Physical(Arc<Mutex<State>>);
impl Backend for Physical {
    fn transaction_state(&mut self) -> Result<Tx, wire::Fault> {
        Ok(self.0.lock().unwrap().tx)
    }
    fn usable(&self) -> bool {
        self.0.lock().unwrap().tx != Tx::Unknown
    }
    fn record(&mut self, raw: &str) -> Result<wire::Reply, wire::Fault> {
        wire::record_reply(command(&mut self.0.lock().unwrap(), raw)?)
    }
    fn execute(&mut self, q: &wire::Query) -> Result<wire::Reply, wire::Fault> {
        let mut s = self.0.lock().unwrap();
        assert_eq!(q.sql, "select 7");
        s.trace.push("SQL".into());
        Ok(wire::Reply::Rows {
            columns: 1,
            rows: vec![vec![Some("7".into())]],
        })
    }
    fn transaction(&mut self, c: wire::Control) -> Result<(), wire::Fault> {
        let mut s = self.0.lock().unwrap();
        s.trace.push(format!("{c:?}"));
        s.generation += 1;
        match c {
            wire::Control::Begin => s.tx = Tx::Active,
            wire::Control::Commit => {
                s.committed = s.rows.clone();
                s.tx = Tx::Idle;
                s.locks.clear();
            }
            wire::Control::Rollback => {
                s.rows = s.committed.clone();
                s.tx = Tx::Idle;
                s.locks.clear();
            }
        }
        Ok(())
    }
    fn open(&mut self, _: &str, _: &wire::Query) -> Result<usize, wire::Fault> {
        Err(wire::Fault::local("0A000", "No SQL cursor in this fixture"))
    }
    fn fetch(&mut self, _: &str, _: usize, _: &wire::Bounds) -> Result<wire::Reply, wire::Fault> {
        unreachable!()
    }
    fn close(&mut self, _: &str) -> Result<(), wire::Fault> {
        unreachable!()
    }
}
struct Channel {
    server: Server,
    physical: Physical,
}
impl Transport for Channel {
    fn exchange(&mut self, r: &wire::Request) -> Result<wire::Envelope, String> {
        Ok(self.server.dispatch(&mut self.physical, r.clone()))
    }
}
impl crate::embedded_sql::commands::CommandTransport for Channel {
    fn command(
        &mut self,
        scope: u64,
        name: &str,
        raw: &str,
    ) -> Result<crate::embedded_sql::commands::CommandReply, wire::Fault> {
        assert_eq!(name, "L400RCD");
        self.server.check_scope(scope)?;
        let mut s = self.physical.0.lock().unwrap();
        let result = command(&mut s, raw);
        let tx = s.tx;
        let usable = tx != Tx::Unknown;
        drop(s);
        let cursors = self.server.observe_command(scope, tx, None)?;
        Ok(crate::embedded_sql::commands::CommandReply {
            scope,
            transaction: tx,
            usable,
            cursors,
            result,
        })
    }
}
fn session() -> (Session<JobDriver<Channel>>, Arc<Mutex<State>>) {
    let state = Arc::new(Mutex::new(initial()));
    let driver = JobDriver::new(Channel {
        server: Server::default(),
        physical: Physical(state.clone()),
    })
    .unwrap();
    (Session::new(driver), state)
}
fn program(name: &str) -> Program {
    let (source, config) = match name {
        "scan" => (
            include_str!("../../../cob400_compiler/tests/record_programs/scanrec.cob"),
            include_bytes!("../../../cob400_compiler/tests/record_programs/scanrec.json")
                .as_slice(),
        ),
        _ => (
            include_str!("../../../cob400_compiler/tests/record_programs/editrec.cob"),
            include_bytes!("../../../cob400_compiler/tests/record_programs/editrec.json")
                .as_slice(),
        ),
    };
    Program::compile(
        source,
        l400_rpg_frontend::cobol_records::Config::decode(config).unwrap(),
    )
    .unwrap()
}
fn row(id: &str, amount: Option<&str>) -> BTreeMap<String, Option<String>> {
    BTreeMap::from([
        ("ORDNO".into(), Some(id.into())),
        ("AMOUNT".into(), amount.map(str::to_string)),
    ])
}
#[test]
fn caller_file_lifecycle_members_eof_and_no_implicit_transaction() {
    let p = program("scan");
    let (mut s, state) = session();
    let mut c = Caller::new(&p, &mut s);
    assert_eq!(c.command(4, &BTreeMap::new()).err().unwrap().status, *b"42");
    assert_eq!(c.command(1, &BTreeMap::new()).unwrap().status, *b"00");
    assert_eq!(c.command(1, &BTreeMap::new()).err().unwrap().status, *b"41");
    assert_eq!(
        c.command(6, &row("3", Some("1.00"))).err().unwrap().status,
        *b"48"
    );
    assert_eq!(
        c.command(4, &BTreeMap::new()).unwrap().record.unwrap()["ORDNO"].as_deref(),
        Some("2")
    );
    assert_eq!(
        c.command(4, &BTreeMap::new()).unwrap().record.unwrap()["ORDNO"].as_deref(),
        Some("1")
    );
    assert_eq!(c.command(4, &BTreeMap::new()).unwrap().status, *b"10");
    let before = state.lock().unwrap().trace.len();
    assert_eq!(c.command(4, &BTreeMap::new()).err().unwrap().status, *b"46");
    assert_eq!(state.lock().unwrap().trace.len(), before);
    c.command(3, &BTreeMap::new()).unwrap();
    assert_eq!(s.transaction_state(), TransactionState::Idle);
    assert!(state.lock().unwrap().cursors.is_empty());
}
#[test]
fn caller_update_keeps_locks_until_explicit_commit_and_rollback() {
    let p = program("edit");
    let (mut s, state) = session();
    assert_eq!(
        Caller::new(&p, &mut s)
            .command(2, &BTreeMap::new())
            .err()
            .unwrap()
            .status,
        *b"49"
    );
    s.transaction(Transaction::Begin).unwrap();
    {
        let mut c = Caller::new(&p, &mut s);
        c.command(2, &BTreeMap::new()).unwrap();
        assert_eq!(c.command(5, &row("999", None)).unwrap().status, *b"23");
        c.command(6, &row("3", None)).unwrap();
        assert_eq!(c.command(6, &row("3", None)).err().unwrap().status, *b"22");
        c.command(5, &row("3", None)).unwrap();
        c.command(7, &row("3", Some("8.50"))).unwrap();
        c.command(3, &BTreeMap::new()).unwrap();
    }
    assert_eq!(s.transaction_state(), TransactionState::Active);
    assert!(state.lock().unwrap().locks.contains(&("M1".into(), 3)));
    s.transaction(Transaction::Rollback).unwrap();
    assert!(!state.lock().unwrap().rows.contains_key(&("M1".into(), 3)));
    assert!(state.lock().unwrap().locks.is_empty());
    s.transaction(Transaction::Begin).unwrap();
    {
        let mut c = Caller::new(&p, &mut s);
        c.command(2, &BTreeMap::new()).unwrap();
        c.command(6, &row("3", Some("1.25"))).unwrap();
        c.command(3, &BTreeMap::new()).unwrap();
    }
    s.transaction(Transaction::Commit).unwrap();
    assert_eq!(
        state.lock().unwrap().committed[&("M1".into(), 3)].as_deref(),
        Some("1.25")
    );
}
#[test]
fn acknowledged_schema_failure_preserves_handle_and_quarantines_caller() {
    let p = program("scan");
    let (mut s, state) = session();
    state.lock().unwrap().bad_schema = true;
    let mut c = Caller::new(&p, &mut s);
    let error = c.command(1, &BTreeMap::new()).err().unwrap();
    assert!(error.fatal);
    assert_eq!(error.status, *b"39");
    assert!(c.retained_handle().is_some());
    drop(c);
    assert!(!s.is_usable());
    assert_eq!(state.lock().unwrap().trace.len(), 1);
    assert_eq!(state.lock().unwrap().cursors.len(), 1);
}
#[test]
fn uncertainty_and_cancellation_are_not_replayed_or_reconnected() {
    for fault in [
        wire::Fault::unknown("lost receipt"),
        wire::Fault::local("57014", "synthetic cancellation"),
    ] {
        let p = program("scan");
        let (mut s, state) = session();
        state.lock().unwrap().fail = Some(fault);
        let mut c = Caller::new(&p, &mut s);
        let error = c.command(1, &BTreeMap::new()).err().unwrap();
        assert!(error.fatal);
        let n = state.lock().unwrap().trace.len();
        drop(c);
        assert_eq!(n, 1);
        if !s.is_usable() {
            assert!(
                s.execute_command(Command {
                    name: "L400RCD",
                    raw: "OP(OPEN)"
                })
                .is_err()
            );
            assert_eq!(state.lock().unwrap().trace.len(), n);
        }
    }
}
#[test]
fn rewrite_rejects_changed_key_and_stale_transaction() {
    let p = program("edit");
    let (mut s, state) = session();
    s.transaction(Transaction::Begin).unwrap();
    let mut c = Caller::new(&p, &mut s);
    c.command(2, &BTreeMap::new()).unwrap();
    c.command(5, &row("1", None)).unwrap();
    let before = state.lock().unwrap().trace.len();
    assert_eq!(
        c.command(7, &row("2", Some("1.00"))).err().unwrap().status,
        *b"21"
    );
    assert_eq!(state.lock().unwrap().trace.len(), before);
    drop(c);
    s.transaction(Transaction::Commit).unwrap();
    s.transaction(Transaction::Begin).unwrap();
    let config = p.config().clone();
    let mut changed = config;
    changed.cursor = "SECOND".into();
    let source = include_str!("../../../cob400_compiler/tests/record_programs/editrec.cob");
    let p2 = Program::compile(source, changed).unwrap();
    let mut c = Caller::new(&p2, &mut s);
    c.command(2, &BTreeMap::new()).unwrap();
    assert_eq!(
        c.command(7, &row("1", Some("1.00"))).err().unwrap().status,
        *b"43"
    );
    assert_eq!(
        state.lock().unwrap().rows[&("M1".into(), 1)].as_deref(),
        Some("9007199254740992.03")
    );
}
#[test]
fn member_selection_and_jobs_are_isolated() {
    let p = program("edit");
    let mut config = p.config().clone();
    config.member = "M2".into();
    let source = include_str!("../../../cob400_compiler/tests/record_programs/editrec.cob");
    let second = Program::compile(source, config).unwrap();
    let (mut a, sa) = session();
    let (mut b, sb) = session();
    a.transaction(Transaction::Begin).unwrap();
    b.transaction(Transaction::Begin).unwrap();
    {
        let mut ca = Caller::new(&p, &mut a);
        let mut cb = Caller::new(&second, &mut b);
        ca.command(2, &BTreeMap::new()).unwrap();
        cb.command(2, &BTreeMap::new()).unwrap();
        ca.command(5, &row("1", None)).unwrap();
        cb.command(5, &row("1", None)).unwrap();
        ca.command(7, &row("1", Some("5.00"))).unwrap();
        cb.command(7, &row("1", None)).unwrap();
    }
    assert_eq!(
        sa.lock().unwrap().rows[&("M1".into(), 1)].as_deref(),
        Some("5.00")
    );
    assert_eq!(sb.lock().unwrap().rows[&("M2".into(), 1)], None);
    assert_eq!(
        sa.lock().unwrap().rows[&("M2".into(), 1)].as_deref(),
        Some("4.25")
    );
}
#[test]
fn sql_before_and_after_records_uses_the_same_retained_caller() {
    let p = program("edit");
    let (mut s, state) = session();
    s.transaction(Transaction::Begin).unwrap();
    let sql = |s: &mut Session<JobDriver<Channel>>| {
        s.execute_raw(l400_sql_session::Request {
            query: "select 7",
            parameters: &[],
            mode: l400_rpg_frontend::sql::Mode::SelectInto,
            expected_columns: 1,
            limits: l400_sql_session::Limits::default(),
        })
        .unwrap()
    };
    assert!(matches!(sql(&mut s), l400_sql_session::Reply::Rows { .. }));
    {
        let mut c = Caller::new(&p, &mut s);
        c.command(2, &BTreeMap::new()).unwrap();
        c.command(6, &row("7", Some("7.00"))).unwrap();
        c.command(3, &BTreeMap::new()).unwrap();
    }
    assert!(matches!(sql(&mut s), l400_sql_session::Reply::Rows { .. }));
    assert_eq!(s.transaction_state(), TransactionState::Active);
    assert!(state.lock().unwrap().locks.contains(&("M1".into(), 7)));
    let trace = state.lock().unwrap().trace.clone();
    assert_eq!(
        trace,
        [
            "Begin",
            "SQL",
            "OPEN:COBEDIT",
            "WRITE:COBEDIT",
            "CLOSE:COBEDIT",
            "SQL"
        ]
    );
    s.transaction(Transaction::Rollback).unwrap();
    assert!(!state.lock().unwrap().rows.contains_key(&("M1".into(), 7)));
}
#[cfg(feature = "native-cobol-record-tests")]
mod native {
    use super::*;
    use crate::service::activation::binder::cobol::{Runtime, RuntimeOps};
    use l400_rpg_frontend::cobol_records::Context;
    unsafe extern "C" {
        fn cob_is_initialized() -> i32;
        fn cob_init(argc: i32, argv: *mut *mut std::ffi::c_char);
        fn cob_tidy() -> i32;
        fn SCANREC(ctx: *const *mut Context) -> i32;
        fn EDITREC(ctx: *const *mut Context) -> i32;
    }
    fn invoke(
        p: &Program,
        c: &mut dyn Io,
        entry: unsafe extern "C" fn(*const *mut Context) -> i32,
    ) -> l400_rpg_frontend::cobol_records::Report<i32> {
        with_io(p, c, |ctx| {
            let pointer = ctx as *mut Context;
            unsafe { entry(&pointer) }
        })
    }
    #[test]
    fn two_real_gnucobol_programs_share_caller_records_and_transaction() {
        // SAFETY: own reviewed modules only, one thread; existing libcob lifecycle.
        let mut runtime = unsafe {
            Runtime::initialize(RuntimeOps {
                initialized: cob_is_initialized,
                init: cob_init,
                tidy: cob_tidy,
            })
        }
        .unwrap();
        let wrong = program("edit");
        let (mut wrong_session, wrong_state) = session();
        let mut wrong_caller = Caller::new(&wrong, &mut wrong_session);
        let mismatch = invoke(&wrong, &mut wrong_caller, SCANREC);
        assert!(!mismatch.succeeded());
        assert_eq!(mismatch.program_return, None);
        assert_eq!(mismatch.steps, 0);
        assert!(wrong_state.lock().unwrap().trace.is_empty());
        let p = program("scan");
        let (mut session, state) = session();
        let mut caller = Caller::new(&p, &mut session);
        let result = invoke(&p, &mut caller, SCANREC);
        assert!(
            result.succeeded(),
            "return={:?}, faults={:?}",
            result.program_return,
            result.faults
        );
        assert_eq!(result.faults.len(), 1);
        assert_eq!(result.faults[0].status, *b"46");
        assert!(caller.retained_handle().is_none());
        drop(caller);
        assert!(
            state
                .lock()
                .unwrap()
                .trace
                .iter()
                .all(|s| !s.contains("Begin"))
        );
        let p = program("edit");
        session.transaction(Transaction::Begin).unwrap();
        let mut caller = Caller::new(&p, &mut session);
        let result = invoke(&p, &mut caller, EDITREC);
        assert!(
            result.succeeded(),
            "return={:?}, faults={:?}",
            result.program_return,
            result.faults
        );
        assert_eq!(result.faults.len(), 1);
        assert_eq!(result.faults[0].status, *b"22");
        assert!(caller.retained_handle().is_none());
        drop(caller);
        assert_eq!(session.transaction_state(), TransactionState::Active);
        assert_eq!(
            state.lock().unwrap().rows[&("M1".into(), 3)].as_deref(),
            Some("8.50")
        );
        assert!(!state.lock().unwrap().locks.is_empty());
        session.transaction(Transaction::Rollback).unwrap();
        assert!(!state.lock().unwrap().rows.contains_key(&("M1".into(), 3)));
        assert!(state.lock().unwrap().locks.is_empty());
        runtime.close().unwrap();
    }
    #[test]
    fn native_type_error_and_cancellation_return_without_partial_copyout_or_replay() {
        let mut runtime = unsafe {
            Runtime::initialize(RuntimeOps {
                initialized: cob_is_initialized,
                init: cob_init,
                tidy: cob_tidy,
            })
        }
        .unwrap();
        for bad_type in [true, false] {
            let p = program("scan");
            let (mut s, state) = session();
            if bad_type {
                state.lock().unwrap().bad_type = true;
            } else {
                state.lock().unwrap().fail = Some(wire::Fault::local("57014", "cancelled"));
            }
            let mut c = Caller::new(&p, &mut s);
            let report = invoke(&p, &mut c, SCANREC);
            assert_eq!(
                report.program_return,
                Some(1),
                "faults={:?}; trace={:?}",
                report.faults,
                state.lock().unwrap().trace
            );
            assert!(report.faults.iter().any(|e| e.fatal));
            assert_eq!(
                state.lock().unwrap().trace.len(),
                if bad_type { 2 } else { 1 }
            );
        }
        // Unknown receipt after one synthetic write: effects remain, never replayed.
        let p = program("edit");
        let (mut s, state) = session();
        s.transaction(Transaction::Begin).unwrap();
        state.lock().unwrap().uncertain_write = true;
        let mut c = Caller::new(&p, &mut s);
        let report = invoke(&p, &mut c, EDITREC);
        assert_eq!(
            report.program_return,
            Some(1),
            "faults={:?}; trace={:?}",
            report.faults,
            state.lock().unwrap().trace
        );
        assert!(report.faults[0].fatal);
        drop(c);
        assert!(!s.is_usable());
        assert_eq!(
            state
                .lock()
                .unwrap()
                .trace
                .iter()
                .filter(|x| x.starts_with("WRITE:"))
                .count(),
            1
        );
        assert!(state.lock().unwrap().rows.contains_key(&("M1".into(), 3)));
        assert_eq!(s.transaction_state(), TransactionState::Unknown);
        runtime.close().unwrap();
    }
}
