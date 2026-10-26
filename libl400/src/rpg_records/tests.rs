//! Real RPG, Session, JobDriver and wire Server; explicitly synthetic storage,
//! locks/transaction receipts. No installed JobSession, process, sockets or F09.
use super::*;
use crate::embedded_sql::{
    Backend, JobDriver, Server, Transport,
    wire::{self, Fault, Tx},
};
use l400_format_bindings::{Kind, RecordBinding};
use l400_rpg_frontend::io::IoProgram;
use l400_sql_session::Transaction;
use std::sync::{Arc, Mutex};
type Key = (String, String, i32);
#[derive(Clone)]
struct Cursor {
    member: String,
    update: bool,
    next: usize,
    current: Option<(Key, u64)>,
    reverse: bool,
}
struct Memory {
    tx: Tx,
    generation: u64,
    rows: BTreeMap<Key, String>,
    committed: BTreeMap<Key, String>,
    cursors: BTreeMap<String, Cursor>,
    locks: BTreeSet<Key>,
    trace: Vec<String>,
    denied: bool,
    lost: bool,
    bad_row: bool,
    bad_open: bool,
    nullable: bool,
}
fn state() -> Memory {
    let rows = BTreeMap::from([
        (("M1".into(), "A".into(), 1), "9007199254740992.03".into()),
        (("M1".into(), "A".into(), 2), "2.50".into()),
        (("M2".into(), "A".into(), 1), "71.25".into()),
    ]);
    Memory {
        tx: Tx::Idle,
        generation: 0,
        committed: rows.clone(),
        rows,
        cursors: BTreeMap::new(),
        locks: BTreeSet::new(),
        trace: vec![],
        denied: false,
        lost: false,
        bad_row: false,
        bad_open: false,
        nullable: false,
    }
}
struct Physical(Arc<Mutex<Memory>>);
impl Backend for Physical {
    fn transaction_state(&mut self) -> Result<Tx, Fault> {
        Ok(self.0.lock().unwrap().tx)
    }
    fn usable(&self) -> bool {
        self.0.lock().unwrap().tx != Tx::Unknown
    }
    fn execute(&mut self, q: &wire::Query) -> Result<wire::Reply, Fault> {
        assert_eq!(q.sql, "select amount from caller");
        let mut s = self.0.lock().unwrap();
        s.trace.push("SQL".into());
        Ok(wire::Reply::Rows {
            columns: 1,
            rows: vec![vec![Some(s.rows[&("M1".into(), "A".into(), 1)].clone())]],
        })
    }
    fn transaction(&mut self, c: wire::Control) -> Result<(), Fault> {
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
    fn open(&mut self, _: &str, _: &wire::Query) -> Result<usize, Fault> {
        Err(Fault::local("0A000", "not part of finite fixture"))
    }
    fn fetch(&mut self, _: &str, _: usize, _: &wire::Bounds) -> Result<wire::Reply, Fault> {
        Err(Fault::local("0A000", "not part of finite fixture"))
    }
    fn close(&mut self, _: &str) -> Result<(), Fault> {
        Err(Fault::local("0A000", "not part of finite fixture"))
    }
}
struct Channel {
    server: Server,
    physical: Physical,
}
impl Transport for Channel {
    fn exchange(&mut self, r: &wire::Request) -> Result<wire::Envelope, String> {
        if matches!(r.operation, wire::Op::Status) {
            self.physical.0.lock().unwrap().trace.push("STATUS".into());
        }
        Ok(self.server.dispatch(&mut self.physical, r.clone()))
    }
}
fn output(code: &str) -> CommandOutput {
    CommandOutput {
        message: format!("status {code}"),
        tables: vec![ResultTable {
            columns: vec!["STATUS".into()],
            rows: vec![vec![Some(code.into())]],
        }],
    }
}
fn cell(values: &[&str]) -> Vec<Option<String>> {
    values.iter().map(|v| Some((*v).into())).collect()
}
fn metadata(file: &str, member: &str, update: bool, nullable: bool) -> [ResultTable; 2] {
    [
        ResultTable {
            columns: ["OBJECT_ID", "LIBRARY", "FILE", "MEMBER", "MODE"]
                .into_iter()
                .map(String::from)
                .collect(),
            rows: vec![cell(&[
                if file == "VIEW" { "1002" } else { "1001" },
                "QGPL",
                file,
                member,
                if update { "*UPDATE" } else { "*INPUT" },
            ])],
        },
        ResultTable {
            columns: [
                "FORMAT", "ORDINAL", "FIELD", "TYPE", "LENGTH", "DECIMALS", "NULL", "KEY", "TEXT",
                "ORDER",
            ]
            .into_iter()
            .map(String::from)
            .collect(),
            rows: vec![
                cell(&["LINE", "1", "DEPT", "CHAR", "1", "0", "*NO", "1", "", "ASC"]),
                cell(&[
                    "LINE",
                    "2",
                    "ID",
                    "DEC",
                    "5",
                    "0",
                    "*NO",
                    "2",
                    "",
                    if file == "VIEW" { "DESC" } else { "ASC" },
                ]),
                cell(&[
                    "LINE",
                    "3",
                    "AMOUNT",
                    "DEC",
                    "18",
                    "2",
                    if nullable { "*YES" } else { "*NO" },
                    "",
                    "",
                    "",
                ]),
            ],
        },
    ]
}
fn command(s: &mut Memory, raw: &str) -> Result<CommandOutput, Fault> {
    let f = crate::cl::parse_fields(raw).unwrap();
    let op = f["OP"].as_str();
    let id = &f["ID"];
    s.trace.push(format!("RCD:{op}:{id}"));
    if s.denied {
        return Err(Fault::local(
            "42501",
            "synthetic operation authority revoked",
        ));
    }
    if op == "OPEN" {
        assert_eq!(f["DETAIL"], "*YES");
        if s.cursors.contains_key(id) {
            return Err(Fault::local("24000", "cursor exists"));
        }
        let file = f["FILE"].split('/').next_back().unwrap();
        let member = if f["MBR"] == "*FIRST" {
            "PF_MEMBER"
        } else {
            &f["MBR"]
        };
        if !matches!(member, "M1" | "M2") {
            return Err(Fault::local("42704", "member missing"));
        }
        let update = f["MODE"] == "*UPDATE";
        s.cursors.insert(
            id.clone(),
            Cursor {
                member: member.into(),
                update,
                next: 0,
                current: None,
                reverse: file == "VIEW",
            },
        );
        let mut out = output("00");
        if !s.bad_open {
            out.tables
                .extend(metadata(file, member, update, s.nullable));
        }
        return Ok(out);
    }
    let mut c = s
        .cursors
        .remove(id)
        .ok_or_else(|| Fault::local("24000", "no cursor"))?;
    if op == "CLOSE" {
        return Ok(output("00"));
    } // locks remain until explicit transaction end
    let r = (|| {
        if c.update && s.tx != Tx::Active {
            return Err(Fault::local(
                "25000",
                "read/update requires caller transaction",
            ));
        }
        if matches!(op, "CHAIN" | "READ" | "READE") {
            let mut rows = s
                .rows
                .keys()
                .filter(|k| k.0 == c.member)
                .cloned()
                .collect::<Vec<_>>();
            if c.reverse {
                rows.reverse();
            }
            let wanted = if f.contains_key("KEYS") {
                let k: Vec<Option<String>> = serde_json::from_str(&f["KEYS"]).unwrap();
                Some((
                    k[0].clone().unwrap(),
                    k[1].as_deref().unwrap().parse::<i32>().unwrap(),
                ))
            } else {
                None
            };
            let at = if op == "CHAIN" {
                rows.iter().position(|k| Some((k.1.clone(), k.2)) == wanted)
            } else {
                rows.get(c.next)
                    .filter(|k| op != "READE" || Some((k.1.clone(), k.2)) == wanted)
                    .map(|_| c.next)
            };
            let Some(at) = at else {
                c.current = None;
                c.next = usize::MAX;
                return Ok(output(if op == "CHAIN" { "23" } else { "10" }));
            };
            let key = rows[at].clone();
            c.next = at + 1;
            c.current = Some((key.clone(), s.generation));
            if c.update {
                s.locks.insert(key.clone());
            }
            if s.lost {
                s.tx = Tx::Unknown;
                return Err(Fault::unknown("finite unacknowledged read; no retry"));
            }
            let mut out = output("00");
            out.tables.push(ResultTable {
                columns: ["RRN", "DEPT", "ID", "AMOUNT"]
                    .into_iter()
                    .map(String::from)
                    .collect(),
                rows: vec![vec![
                    Some(key.2.to_string()),
                    Some(key.1.clone()),
                    Some(key.2.to_string()),
                    if s.bad_row {
                        None
                    } else {
                        Some(s.rows[&key].clone())
                    },
                ]],
            });
            return Ok(out);
        }
        if !c.update || s.tx != Tx::Active {
            return Err(Fault::local("25000", "write requires active update cursor"));
        }
        let current = if op == "WRITE" {
            None
        } else {
            Some(
                c.current
                    .clone()
                    .filter(|(_, g)| *g == s.generation)
                    .ok_or_else(|| {
                        Fault::local("24000", "current lock belongs to ended transaction")
                    })?
                    .0,
            )
        };
        if op == "DELETE" {
            let key = current.unwrap();
            s.rows.remove(&key);
            c.current = None;
            return Ok(output("00"));
        }
        let values: crate::data::Values = serde_json::from_str(&f["VALUES"]).unwrap();
        let key = (
            c.member.clone(),
            values["DEPT"].clone().unwrap(),
            values["ID"].as_deref().unwrap().parse::<i32>().unwrap(),
        );
        if let Some(old) = current {
            s.rows.remove(&old);
        } else if s.rows.contains_key(&key) {
            return Err(Fault::local("23505", "duplicate key"));
        }
        s.rows.insert(key, values["AMOUNT"].clone().unwrap());
        c.current = None;
        Ok(output("00"))
    })();
    if r.is_err() {
        c.current = None;
    }
    s.cursors.insert(id.clone(), c);
    r
}
impl crate::embedded_sql::commands::CommandTransport for Channel {
    fn command(
        &mut self,
        scope: u64,
        name: &str,
        raw: &str,
    ) -> Result<crate::embedded_sql::commands::CommandReply, Fault> {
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
fn session() -> (Session<JobDriver<Channel>>, Arc<Mutex<Memory>>) {
    let data = Arc::new(Mutex::new(state()));
    let d = JobDriver::new(Channel {
        server: Server::default(),
        physical: Physical(data.clone()),
    })
    .unwrap();
    (Session::new(d), data)
}
fn program(body: &str, usage: &str) -> l400_rpg_frontend::io::port::RecordProgram {
    let p=IoProgram::compile(&format!("**free\ndcl-f Orders keyed usage({usage});dcl-ds Row qualified;DEPT char(1);ID packed(5:0);AMOUNT packed(18:2);end-ds;dcl-s Found ind;{body}")).unwrap();
    let dds = include_str!("../../../rpg_frontend/examples/record_input.dds")
        .replace("    8S 2", "   18S 2");
    let b = RecordBinding::compile(Kind::Printer, &dds, "LINE").unwrap();
    let f = p.bind_file("Orders", "Row", &b, &["DEPT", "ID"]).unwrap();
    p.bind_port(vec![f]).unwrap()
}
fn target(file: &str) -> Target<'_> {
    Target {
        cursor: "RPG1",
        library: "QGPL",
        file,
        member: "M1",
    }
}
#[test]
fn actual_rpg_chain_update_and_sql_share_one_scope_then_explicit_rollback() {
    let p = program(
        "chain ('A':1) Orders Row;if %found(Orders);Row.AMOUNT+=0.17;update Orders Row;endif;",
        "*input:*update",
    );
    let (mut s, data) = session();
    s.transaction(Transaction::Begin).unwrap();
    let mut r = CallerRecords::new(&mut s);
    r.open(&p.files()[0], target("STORE")).unwrap();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    p.execute(
        &mut f,
        &mut r,
        l400_rpg_frontend::ExecutionLimits::default(),
    )
    .unwrap();
    assert_eq!(f.text("Row.AMOUNT").unwrap(), "9007199254740992.20");
    assert_eq!(
        data.lock().unwrap().rows[&("M1".into(), "A".into(), 1)],
        "9007199254740992.20"
    );
    assert_eq!(
        data.lock().unwrap().rows[&("M2".into(), "A".into(), 1)],
        "71.25"
    );
    let q = l400_sql_session::Request {
        query: "select amount from caller",
        parameters: &[],
        mode: l400_rpg_frontend::sql::Mode::SelectInto,
        expected_columns: 1,
        limits: l400_sql_session::Limits::default(),
    };
    let sql = r.session().execute_raw(q).unwrap();
    assert!(
        matches!(sql,l400_sql_session::Reply::Rows{rows,..}if rows[0][0].as_deref()==Some("9007199254740992.20"))
    );
    r.close("ORDERS").unwrap();
    assert!(!data.lock().unwrap().locks.is_empty());
    r.session().transaction(Transaction::Rollback).unwrap();
    assert_eq!(
        data.lock().unwrap().rows[&("M1".into(), "A".into(), 1)],
        "9007199254740992.03"
    );
    assert_eq!(
        data.lock()
            .unwrap()
            .trace
            .iter()
            .filter(|x| *x == "STATUS")
            .count(),
        1
    );
    assert!(r.retained_handles().next().is_none());
}
#[test]
fn lf_access_path_order_and_member_are_not_sorted_or_snapshotted_by_rpg() {
    let p = program("read Orders Row;Found=%eof(Orders);", "*input");
    let (mut s, data) = session();
    let mut r = CallerRecords::new(&mut s);
    r.open(&p.files()[0], target("VIEW")).unwrap();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    p.execute(
        &mut f,
        &mut r,
        l400_rpg_frontend::ExecutionLimits::default(),
    )
    .unwrap();
    assert_eq!(f.text("Row.ID").unwrap(), "2");
    p.execute(
        &mut f,
        &mut r,
        l400_rpg_frontend::ExecutionLimits::default(),
    )
    .unwrap();
    assert_eq!(f.text("Row.ID").unwrap(), "1");
    p.execute(
        &mut f,
        &mut r,
        l400_rpg_frontend::ExecutionLimits::default(),
    )
    .unwrap();
    assert_eq!(f.text("Found").unwrap(), "*ON");
    let n = data.lock().unwrap().trace.len();
    assert!(
        p.execute(
            &mut f,
            &mut r,
            l400_rpg_frontend::ExecutionLimits::default()
        )
        .is_err()
    );
    assert_eq!(data.lock().unwrap().trace.len(), n);
    r.close("ORDERS").unwrap();
}
#[test]
fn commit_does_not_make_an_old_current_record_lock_valid_in_new_transaction() {
    let p = program("chain ('A':1) Orders Row;", "*input:*update");
    let update = program("update Orders Row;", "*input:*update");
    let (mut s, data) = session();
    s.transaction(Transaction::Begin).unwrap();
    let mut r = CallerRecords::new(&mut s);
    r.open(&p.files()[0], target("STORE")).unwrap();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    p.execute(
        &mut f,
        &mut r,
        l400_rpg_frontend::ExecutionLimits::default(),
    )
    .unwrap();
    r.session().transaction(Transaction::Commit).unwrap();
    let before = data.lock().unwrap().trace.len();
    assert!(
        update
            .execute(
                &mut f,
                &mut r,
                l400_rpg_frontend::ExecutionLimits::default()
            )
            .is_err()
    );
    assert_eq!(data.lock().unwrap().trace.len(), before);
    r.session().transaction(Transaction::Begin).unwrap();
    assert!(
        update
            .execute(
                &mut f,
                &mut r,
                l400_rpg_frontend::ExecutionLimits::default()
            )
            .is_err()
    );
    assert_eq!(
        data.lock().unwrap().rows[&("M1".into(), "A".into(), 1)],
        "9007199254740992.03"
    );
    r.close("ORDERS").unwrap();
    r.session().transaction(Transaction::Rollback).unwrap();
}
#[test]
fn uncertain_read_or_malformed_row_prevents_partial_copyout_and_all_further_requests() {
    for malformed in [false, true] {
        let p = program("Row.AMOUNT=8.25;chain ('A':1) Orders Row;", "*input");
        let (mut s, data) = session();
        let mut r = CallerRecords::new(&mut s);
        r.open(&p.files()[0], target("STORE")).unwrap();
        data.lock().unwrap().lost = !malformed;
        data.lock().unwrap().bad_row = malformed;
        let mut f = p.host_frame(&BTreeMap::new()).unwrap();
        assert!(
            p.execute(
                &mut f,
                &mut r,
                l400_rpg_frontend::ExecutionLimits::default()
            )
            .is_err()
        );
        assert_eq!(f.text("Row.AMOUNT").unwrap(), "8.25");
        let n = data.lock().unwrap().trace.len();
        assert!(
            p.execute(
                &mut f,
                &mut r,
                l400_rpg_frontend::ExecutionLimits::default()
            )
            .is_err()
        );
        assert_eq!(data.lock().unwrap().trace.len(), n);
        assert!(!r.session().is_usable());
        assert_eq!(r.retained_handles().collect::<Vec<_>>(), ["RPG1"]);
    }
}
#[test]
fn incompatible_schema_keeps_acknowledged_handle_for_explicit_close_without_data_write() {
    let p = program("read Orders Row;", "*input");
    let (mut s, data) = session();
    data.lock().unwrap().nullable = true;
    let mut r = CallerRecords::new(&mut s);
    assert!(r.open(&p.files()[0], target("STORE")).is_err());
    assert!(r.session().is_usable());
    assert_eq!(r.retained_handles().collect::<Vec<_>>(), ["RPG1"]);
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    assert!(
        p.execute(
            &mut f,
            &mut r,
            l400_rpg_frontend::ExecutionLimits::default()
        )
        .is_err()
    );
    r.close("ORDERS").unwrap();
    assert_eq!(
        data.lock().unwrap().trace,
        ["STATUS", "RCD:OPEN:RPG1", "RCD:CLOSE:RPG1"]
    );
}
#[test]
fn malformed_open_is_not_retried_or_recovered_by_another_session() {
    let p = program("read Orders Row;", "*input");
    let (mut s, data) = session();
    data.lock().unwrap().bad_open = true;
    let mut r = CallerRecords::new(&mut s);
    assert!(r.open(&p.files()[0], target("STORE")).is_err());
    assert!(!r.session().is_usable());
    let n = data.lock().unwrap().trace.len();
    assert!(r.open(&p.files()[0], target("STORE")).is_err());
    assert_eq!(data.lock().unwrap().trace.len(), n);
}

#[test]
fn write_update_delete_and_reade_use_the_existing_caller_handles() {
    let p = program(
        "Row.DEPT='A';Row.ID=3;Row.AMOUNT=4.25;write Orders Row;chain ('A':3) Orders Row;Row.AMOUNT+=1;update Orders Row;chain ('A':3) Orders Row;delete Orders;chain ('A':1) Orders Row;reade ('A':2) Orders Row;",
        "*input:*update:*output:*delete",
    );
    let (mut s, data) = session();
    s.transaction(Transaction::Begin).unwrap();
    let mut r = CallerRecords::new(&mut s);
    r.open(&p.files()[0], target("STORE")).unwrap();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    p.execute(
        &mut f,
        &mut r,
        l400_rpg_frontend::ExecutionLimits::default(),
    )
    .unwrap();
    assert_eq!(f.text("Row.AMOUNT").unwrap(), "2.50");
    assert!(
        !data
            .lock()
            .unwrap()
            .rows
            .contains_key(&("M1".into(), "A".into(), 3))
    );
    r.close("ORDERS").unwrap();
    r.session().transaction(Transaction::Commit).unwrap();
    let t = data.lock().unwrap().trace.clone();
    for op in ["WRITE", "UPDATE", "DELETE", "READE"] {
        assert!(t.contains(&format!("RCD:{op}:RPG1")));
    }
    assert_eq!(t.iter().filter(|v| *v == "STATUS").count(), 1);
}
#[test]
fn operation_authority_failure_propagates_sqlstate_without_fallback() {
    let p = program("chain ('A':1) Orders Row;", "*input");
    let (mut s, data) = session();
    let mut r = CallerRecords::new(&mut s);
    r.open(&p.files()[0], target("STORE")).unwrap();
    data.lock().unwrap().denied = true;
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let e = p
        .execute(
            &mut f,
            &mut r,
            l400_rpg_frontend::ExecutionLimits::default(),
        )
        .unwrap_err();
    assert!(e.message.contains("42501"));
    assert_eq!(f.text("Row.AMOUNT").unwrap(), "0.00");
    assert!(r.session().is_usable());
    let trace = data.lock().unwrap().trace.clone();
    assert_eq!(trace, ["STATUS", "RCD:OPEN:RPG1", "RCD:CHAIN:RPG1"]);
    data.lock().unwrap().denied = false;
    r.close("ORDERS").unwrap();
}
