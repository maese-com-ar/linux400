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
enum Position {
    Start,
    Bound(Vec<Option<String>>),
    At(Vec<Option<String>>, i32),
    Exhausted,
}
#[derive(Clone)]
struct Cursor {
    member: String,
    update: bool,
    position: Position,
    current: Option<(Key, u64)>,
    reverse: bool,
}
struct Memory {
    tx: Tx,
    generation: u64,
    rows: BTreeMap<Key, String>,
    committed: BTreeMap<Key, String>,
    null_rows: BTreeSet<Key>,
    committed_nulls: BTreeSet<Key>,
    null_depts: BTreeSet<Key>,
    null_ids: BTreeSet<Key>,
    committed_null_depts: BTreeSet<Key>,
    committed_null_ids: BTreeSet<Key>,
    nullable_keys: bool,
    key_requests: Vec<Vec<Option<String>>>,
    invalid_record: bool,
    cursors: BTreeMap<String, Cursor>,
    locks: BTreeSet<Key>,
    trace: Vec<String>,
    denied: bool,
    lost: bool,
    bad_row: bool,
    bad_open: bool,
    nullable: bool,
    lost_sql: bool,
    sql_cursors: BTreeMap<String, std::collections::VecDeque<Vec<Option<String>>>>,
    null_delta: bool,
    cancel_fetch: bool,
    lost_fetch: bool,
    invalid_numeric: bool,
    key_lengths: Vec<usize>,
    hook: Option<Box<dyn FnOnce() + Send>>,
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
        null_rows: BTreeSet::new(),
        committed_nulls: BTreeSet::new(),
        null_depts: BTreeSet::new(),
        null_ids: BTreeSet::new(),
        committed_null_depts: BTreeSet::new(),
        committed_null_ids: BTreeSet::new(),
        nullable_keys: false,
        key_requests: vec![],
        invalid_record: false,
        cursors: BTreeMap::new(),
        locks: BTreeSet::new(),
        trace: vec![],
        denied: false,
        lost: false,
        bad_row: false,
        bad_open: false,
        nullable: false,
        lost_sql: false,
        sql_cursors: BTreeMap::new(),
        null_delta: false,
        cancel_fetch: false,
        lost_fetch: false,
        invalid_numeric: false,
        key_lengths: vec![],
        hook: None,
    }
}
struct Physical(Arc<Mutex<Memory>>);
impl Backend for Physical {
    fn record(&mut self, raw: &str) -> Result<wire::Reply, Fault> {
        let mut m = self.0.lock().unwrap();
        wire::record_reply(command(&mut m, raw)?)
    }
    fn transaction_state(&mut self) -> Result<Tx, Fault> {
        Ok(self.0.lock().unwrap().tx)
    }
    fn usable(&self) -> bool {
        self.0.lock().unwrap().tx != Tx::Unknown
    }
    fn execute(&mut self, q: &wire::Query) -> Result<wire::Reply, Fault> {
        let mut s = self.0.lock().unwrap();
        s.trace.push("SQL".into());
        if let Some(hook) = s.hook.take() {
            hook();
        }
        if s.lost_sql {
            s.tx = Tx::Unknown;
            return Err(Fault::unknown("synthetic lost SQL receipt; no resend"));
        }
        let amount = if q.sql == "select amount from caller" {
            s.rows[&("M1".into(), "A".into(), 1)].clone()
        } else {
            assert_eq!(
                q.sql,
                "select cast(($1::text)::numeric as decimal(18,2)) + cast(($2::text)::numeric as decimal(18,2))"
            );
            assert_eq!(q.parameters.len(), 2);
            let parse = |x: &str| {
                let negative = x.starts_with('-');
                let (a, b) = x.trim_start_matches('-').split_once('.').unwrap();
                let value = a.parse::<i128>().unwrap() * 100 + b.parse::<i128>().unwrap();
                if negative { -value } else { value }
            };
            let sum = parse(q.parameters[0].as_deref().unwrap())
                + parse(q.parameters[1].as_deref().unwrap());
            format!(
                "{}{}.{:02}",
                if sum < 0 { "-" } else { "" },
                sum.abs() / 100,
                sum.abs() % 100
            )
        };
        Ok(wire::Reply::Rows {
            columns: 1,
            rows: vec![vec![Some(amount)]],
        })
    }

    fn transaction(&mut self, c: wire::Control) -> Result<(), Fault> {
        let mut s = self.0.lock().unwrap();
        s.trace.push(format!("{c:?}"));
        s.generation += 1;
        s.sql_cursors.clear();
        match c {
            wire::Control::Begin => s.tx = Tx::Active,
            wire::Control::Commit => {
                s.committed = s.rows.clone();
                s.committed_nulls = s.null_rows.clone();
                s.committed_null_depts = s.null_depts.clone();
                s.committed_null_ids = s.null_ids.clone();
                s.tx = Tx::Idle;
                s.locks.clear();
            }
            wire::Control::Rollback => {
                s.rows = s.committed.clone();
                s.null_rows = s.committed_nulls.clone();
                s.null_depts = s.committed_null_depts.clone();
                s.null_ids = s.committed_null_ids.clone();
                s.tx = Tx::Idle;
                s.locks.clear();
            }
        }
        Ok(())
    }
    fn open(&mut self, name: &str, query: &wire::Query) -> Result<usize, Fault> {
        let mut m = self.0.lock().unwrap();
        m.trace.push(format!("SQL OPEN {name}"));
        let rows = match query.sql.as_str() {
            "select amount from cursor_fixture" => vec![
                vec![Some(m.rows[&("M2".into(), "A".into(), 1)].clone())],
                vec![None],
            ],
            "select delta from cursor_delta where id=($1::text)::numeric" => {
                assert_eq!(query.parameters, [Some("1".into())]);
                vec![vec![if m.null_delta {
                    None
                } else if m.invalid_numeric {
                    Some("NaN".into())
                } else {
                    Some("0.75".into())
                }]]
            }
            _ => {
                return Err(Fault::local(
                    "0A000",
                    format!("Unsupported synthetic cursor query: {}", query.sql),
                ));
            }
        };
        m.sql_cursors.insert(name.into(), rows.into());
        Ok(1)
    }
    fn fetch(
        &mut self,
        name: &str,
        columns: usize,
        _: &wire::Bounds,
    ) -> Result<wire::Reply, Fault> {
        let mut m = self.0.lock().unwrap();
        m.trace.push(format!("SQL FETCH {name}"));
        if m.lost_fetch {
            m.tx = Tx::Unknown;
            return Err(Fault::unknown(
                "Synthetic uncertain FETCH receipt; no replay",
            ));
        }
        if m.cancel_fetch {
            m.tx = Tx::Failed;
            return Err(Fault {
                state: Some("57014".into()),
                origin: "Backend".into(),
                effect: "ServerReported".into(),
                message: "Synthetic finite cancellation event; no signal".into(),
            });
        }
        let rows = m
            .sql_cursors
            .get_mut(name)
            .ok_or_else(|| Fault::local("24000", "Synthetic cursor absent"))?
            .pop_front()
            .into_iter()
            .collect();
        Ok(wire::Reply::Rows { columns, rows })
    }
    fn close(&mut self, name: &str) -> Result<(), Fault> {
        let mut m = self.0.lock().unwrap();
        m.trace.push(format!("SQL CLOSE {name}"));
        m.sql_cursors
            .remove(name)
            .ok_or_else(|| Fault::local("24000", "Synthetic cursor absent"))?;
        Ok(())
    }
}
pub(crate) struct Channel {
    server: Server,
    physical: Physical,
}
impl Transport for Channel {
    fn exchange(&mut self, r: &wire::Request) -> Result<wire::Envelope, String> {
        if matches!(r.operation, wire::Op::Status) {
            self.physical.0.lock().unwrap().trace.push("STATUS".into());
        }
        let request =
            wire::decode(&wire::encode(r).map_err(|e| e.message)?).map_err(|e| e.message)?;
        let response = self.server.dispatch(&mut self.physical, request);
        wire::decode(&wire::encode(&response).map_err(|e| e.message)?).map_err(|e| e.message)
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
fn metadata(
    file: &str,
    member: &str,
    update: bool,
    nullable: bool,
    nullable_keys: bool,
) -> [ResultTable; 2] {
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
                cell(&[
                    "LINE",
                    "1",
                    "DEPT",
                    "CHAR",
                    "1",
                    "0",
                    if nullable_keys { "*YES" } else { "*NO" },
                    "1",
                    "",
                    "ASC",
                ]),
                cell(&[
                    "LINE",
                    "2",
                    "ID",
                    "DEC",
                    "5",
                    "0",
                    if nullable_keys { "*YES" } else { "*NO" },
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
fn compare_nullable<T: Ord>(a: Option<T>, b: Option<T>) -> std::cmp::Ordering {
    match (a, b) {
        (None, None) => std::cmp::Ordering::Equal,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (Some(_), None) => std::cmp::Ordering::Less,
        (Some(a), Some(b)) => a.cmp(&b),
    }
}
fn row_keys(s: &Memory, k: &Key) -> Vec<Option<String>> {
    vec![
        (!s.null_depts.contains(k)).then(|| k.1.clone()),
        (!s.null_ids.contains(k)).then(|| k.2.to_string()),
    ]
}
fn compare_search(
    s: &Memory,
    k: &Key,
    keys: &[Option<String>],
    descending_id: bool,
) -> std::cmp::Ordering {
    let dept = (!s.null_depts.contains(k)).then_some(k.1.as_str());
    let first = compare_nullable(dept, keys[0].as_deref());
    if !first.is_eq() || keys.len() == 1 {
        return first;
    }
    let id = (!s.null_ids.contains(k)).then_some(k.2);
    let wanted = keys[1].as_deref().map(|n| n.parse::<i32>().unwrap());
    let result = compare_nullable(id, wanted);
    if descending_id {
        result.reverse()
    } else {
        result
    }
}
fn ordered_rows(s: &Memory, c: &Cursor) -> Vec<Key> {
    let mut rows = s
        .rows
        .keys()
        .filter(|k| k.0 == c.member)
        .cloned()
        .collect::<Vec<_>>();
    rows.sort_by(|a, b| {
        compare_search(s, a, &row_keys(s, b), c.reverse).then_with(|| a.2.cmp(&b.2))
    });
    rows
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
                position: Position::Start,
                current: None,
                reverse: file == "VIEW",
            },
        );
        let mut out = output("00");
        if !s.bad_open {
            out.tables
                .extend(metadata(file, member, update, s.nullable, s.nullable_keys));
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
        if op == "SETLL" {
            let keys: Vec<Option<String>> = serde_json::from_str(&f["KEYS"]).unwrap();
            assert!(!keys.is_empty() && keys.len() <= 2);
            s.key_lengths.push(keys.len());
            s.key_requests.push(keys.clone());
            let ordered = ordered_rows(s, &c);
            let n = ordered.partition_point(|k| compare_search(s, k, &keys, c.reverse).is_lt());
            c.position = Position::Bound(keys.clone());
            c.current = None;
            let found = n < ordered.len();
            let equal = ordered
                .get(n)
                .is_some_and(|k| compare_search(s, k, &keys, c.reverse).is_eq());
            let mut out = output("00");
            out.tables.push(ResultTable {
                columns: vec!["FOUND".into(), "EQUAL".into()],
                rows: vec![vec![
                    Some(if found { "1" } else { "0" }.into()),
                    Some(if equal { "1" } else { "0" }.into()),
                ]],
            });
            return Ok(out);
        }

        if c.update && s.tx != Tx::Active {
            return Err(Fault::local(
                "25000",
                "read/update requires caller transaction",
            ));
        }
        if matches!(op, "CHAIN" | "READ" | "READE") {
            let rows = ordered_rows(s, &c);
            let wanted = if f.contains_key("KEYS") {
                let k: Vec<Option<String>> = serde_json::from_str(&f["KEYS"]).unwrap();
                assert!(!k.is_empty() && k.len() <= 2);
                s.key_lengths.push(k.len());
                s.key_requests.push(k.clone());
                Some(k)
            } else {
                None
            };
            let matches = |k: &Key| {
                wanted
                    .as_ref()
                    .is_some_and(|keys| compare_search(s, k, keys, c.reverse).is_eq())
            };
            let at = if op == "CHAIN" {
                rows.iter().position(matches)
            } else {
                let next = match &c.position {
                    Position::Start => 0,
                    Position::Bound(keys) => {
                        rows.partition_point(|k| compare_search(s, k, keys, c.reverse).is_lt())
                    }
                    Position::At(keys, rrn) => rows.partition_point(|k| {
                        compare_search(s, k, keys, c.reverse)
                            .then_with(|| k.2.cmp(rrn))
                            .is_le()
                    }),
                    Position::Exhausted => rows.len(),
                };
                rows.get(next)
                    .filter(|k| op != "READE" || matches(k))
                    .map(|_| next)
            };
            let Some(at) = at else {
                c.current = None;
                c.position = Position::Exhausted;
                return Ok(output(if op == "CHAIN" { "23" } else { "10" }));
            };
            let key = rows[at].clone();
            c.position = Position::At(row_keys(s, &key), key.2);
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
                    (!s.null_depts.contains(&key)).then(|| key.1.clone()),
                    (!s.null_ids.contains(&key)).then(|| key.2.to_string()),
                    if s.bad_row || s.null_rows.contains(&key) {
                        None
                    } else {
                        Some(if s.invalid_record {
                            "NaN".into()
                        } else {
                            s.rows[&key].clone()
                        })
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
            s.null_rows.remove(&key);
            s.null_depts.remove(&key);
            s.null_ids.remove(&key);
            c.current = None;
            return Ok(output("00"));
        }
        let values: crate::data::Values = serde_json::from_str(&f["VALUES"]).unwrap();
        let key = (
            c.member.clone(),
            values["DEPT"].clone().unwrap_or_else(|| {
                current
                    .as_ref()
                    .expect("NULL key fixture update retains row identity")
                    .1
                    .clone()
            }),
            values["ID"]
                .as_deref()
                .map(|v| v.parse::<i32>().unwrap())
                .unwrap_or_else(|| {
                    current
                        .as_ref()
                        .expect("NULL key fixture update retains row identity")
                        .2
                }),
        );
        if let Some(old) = current {
            s.rows.remove(&old);
            s.null_rows.remove(&old);
            s.null_depts.remove(&old);
            s.null_ids.remove(&old);
        } else if s.rows.contains_key(&key) {
            return Err(Fault::local("23505", "duplicate key"));
        }
        if values["AMOUNT"].is_none() {
            s.null_rows.insert(key.clone());
        }
        if values["DEPT"].is_none() {
            s.null_depts.insert(key.clone());
        }
        if values["ID"].is_none() {
            s.null_ids.insert(key.clone());
        }
        s.rows
            .insert(key, values["AMOUNT"].clone().unwrap_or_default());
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
fn empty_or_excess_record_key_prefix_is_rejected_without_dispatch_or_poison() {
    use l400_rpg_frontend::io::port::Port;
    let p = program("chain 'A' Orders Row;", "*input");
    let (mut s, data) = session();
    let mut port = CallerRecords::new(&mut s);
    port.open(&p.files()[0], target("STORE")).unwrap();
    let before = data.lock().unwrap().trace.len();
    for keys in [vec![], vec!["A".into(), "1".into(), "2".into()]] {
        for operation in [Operation::Chain, Operation::Setll, Operation::Reade] {
            let e = port
                .execute(Request {
                    file: "ORDERS",
                    operation,
                    keys: &keys,
                    record: None,
                })
                .err()
                .unwrap();
            assert!(e.message.contains("prefix"));
            assert_eq!(data.lock().unwrap().trace.len(), before);
        }
    }
    assert!(port.session().is_usable());
    let mut frame = p.host_frame(&BTreeMap::new()).unwrap();
    p.execute(
        &mut frame,
        &mut port,
        l400_rpg_frontend::ExecutionLimits::default(),
    )
    .unwrap();
    assert_eq!(frame.text("Row.ID").unwrap(), "1");
    assert_eq!(data.lock().unwrap().key_lengths, [1]);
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
fn cursor_position_survives_sequential_deletes_without_skipping_and_rollback_is_explicit() {
    let usage = "*input:*update:*delete";
    let delete = program("read Orders Row;delete Orders;", usage);
    let read = program("read Orders Row;Found=%eof(Orders);", usage);
    let (mut s, data) = session();
    let before = {
        let mut m = data.lock().unwrap();
        m.rows.insert(("M1".into(), "A".into(), 3), "3.75".into());
        m.committed = m.rows.clone();
        m.rows.clone()
    };
    s.transaction(Transaction::Begin).unwrap();
    let mut port = CallerRecords::new(&mut s);
    port.open(&delete.files()[0], target("STORE")).unwrap();
    let mut frame = delete.host_frame(&BTreeMap::new()).unwrap();
    for expected in ["1", "2", "3"] {
        delete
            .execute(
                &mut frame,
                &mut port,
                l400_rpg_frontend::ExecutionLimits::default(),
            )
            .unwrap();
        assert_eq!(frame.text("Row.ID").unwrap(), expected);
    }
    read.execute(
        &mut frame,
        &mut port,
        l400_rpg_frontend::ExecutionLimits::default(),
    )
    .unwrap();
    assert_eq!(frame.text("Found").unwrap(), "*ON");
    {
        let m = data.lock().unwrap();
        assert!(m.rows.keys().all(|k| k.0 == "M2"));
        assert_eq!(m.rows[&("M2".into(), "A".into(), 1)], "71.25");
        assert_eq!(m.locks.len(), 3);
        assert!(!m.trace.iter().any(|op| op == "Commit" || op == "Rollback"));
    }
    port.session().transaction(Transaction::Rollback).unwrap();
    port.close("ORDERS").unwrap();
    let m = data.lock().unwrap();
    assert_eq!(m.rows, before);
    assert!(m.locks.is_empty());
    assert_eq!(m.trace.iter().filter(|op| *op == "Begin").count(), 1);
    assert_eq!(m.trace.iter().filter(|op| *op == "Rollback").count(), 1);
    assert_eq!(
        m.trace.iter().filter(|op| *op == "RCD:DELETE:RPG1").count(),
        3
    );
    assert!(!m.trace.iter().any(|op| op.contains("CHAIN")));
}

#[test]
fn cursor_position_does_not_repeat_a_read_after_an_insertion_before_it() {
    let usage = "*input:*update:*output";
    let read = program("read Orders Row;", usage);
    let write = program(
        "Row.DEPT='A';Row.ID=0;Row.AMOUNT=0.25;write Orders Row;",
        usage,
    );
    let (mut s, data) = session();
    s.transaction(Transaction::Begin).unwrap();
    let mut port = CallerRecords::new(&mut s);
    port.open(&read.files()[0], target("STORE")).unwrap();
    let mut frame = read.host_frame(&BTreeMap::new()).unwrap();
    read.execute(
        &mut frame,
        &mut port,
        l400_rpg_frontend::ExecutionLimits::default(),
    )
    .unwrap();
    assert_eq!(frame.text("Row.ID").unwrap(), "1");
    write
        .execute(
            &mut frame,
            &mut port,
            l400_rpg_frontend::ExecutionLimits::default(),
        )
        .unwrap();
    read.execute(
        &mut frame,
        &mut port,
        l400_rpg_frontend::ExecutionLimits::default(),
    )
    .unwrap();
    assert_eq!(frame.text("Row.ID").unwrap(), "2");
    assert!(
        data.lock()
            .unwrap()
            .rows
            .contains_key(&("M1".into(), "A".into(), 0))
    );
    port.session().transaction(Transaction::Rollback).unwrap();
    port.close("ORDERS").unwrap();
    assert!(
        !data
            .lock()
            .unwrap()
            .rows
            .contains_key(&("M1".into(), "A".into(), 0))
    );
}

#[test]
fn cursor_position_keeps_lf_order_after_a_synthetic_external_deletion() {
    let read = program("read Orders Row;", "*input");
    let (mut s, data) = session();
    data.lock()
        .unwrap()
        .rows
        .insert(("M1".into(), "A".into(), 3), "3.75".into());
    let mut port = CallerRecords::new(&mut s);
    port.open(&read.files()[0], target("VIEW")).unwrap();
    let mut frame = read.host_frame(&BTreeMap::new()).unwrap();
    read.execute(
        &mut frame,
        &mut port,
        l400_rpg_frontend::ExecutionLimits::default(),
    )
    .unwrap();
    assert_eq!(frame.text("Row.ID").unwrap(), "3");
    // Explicit synthetic store mutation; no LF mutation permission or real engine.
    data.lock()
        .unwrap()
        .rows
        .remove(&("M1".into(), "A".into(), 3));
    for expected in ["2", "1"] {
        read.execute(
            &mut frame,
            &mut port,
            l400_rpg_frontend::ExecutionLimits::default(),
        )
        .unwrap();
        assert_eq!(frame.text("Row.ID").unwrap(), expected);
    }
    port.close("ORDERS").unwrap();
    let m = data.lock().unwrap();
    assert!(m.locks.is_empty());
    assert!(!m.trace.iter().any(|op| op.contains("DELETE")));
    assert_eq!(m.rows[&("M2".into(), "A".into(), 1)], "71.25");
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

/// Only cross-module fixture sharing; no production storage provider.
pub(crate) struct Storage(Arc<Mutex<Memory>>);
impl Storage {
    pub(crate) fn amount(&self) -> String {
        self.0.lock().unwrap().rows[&("M1".into(), "A".into(), 1)].clone()
    }
    pub(crate) fn trace(&self) -> Vec<String> {
        self.0.lock().unwrap().trace.clone()
    }
    pub(crate) fn locked(&self) -> bool {
        !self.0.lock().unwrap().locks.is_empty()
    }
    pub(crate) fn malformed_record(&self) {
        self.0.lock().unwrap().bad_row = true;
    }
    pub(crate) fn lose_sql(&self) {
        self.0.lock().unwrap().lost_sql = true;
    }
    pub(crate) fn hook(&self, f: Box<dyn FnOnce() + Send>) {
        self.0.lock().unwrap().hook = Some(f);
    }
}
pub(crate) fn caller_fixture() -> (Session<JobDriver<Channel>>, Storage) {
    let (s, m) = session();
    (s, Storage(m))
}
#[test]
fn concrete_generated_application_uses_the_same_caller_and_explicit_transaction_modes() {
    use crate::service::own_services::order_adjustment::Application;
    for mode in ["0", "1", "2"] {
        let app = Application::create().unwrap();
        let (mut s, m) = caller_fixture();
        s.transaction(Transaction::Begin).unwrap();
        let values = [
            ("MODE", mode),
            ("DEPT", "A"),
            ("IDENT", "1"),
            ("DELTA", if mode == "2" { "-0.17" } else { "0.17" }),
        ]
        .into_iter()
        .map(|(k, v)| (k.into(), v.into()))
        .collect();
        assert_eq!(
            app.execute(&mut s, &values).unwrap(),
            (
                (if mode == "2" {
                    "9007199254740991.86"
                } else {
                    "9007199254740992.20"
                })
                .into(),
                true
            )
        );
        assert_eq!(
            s.transaction_state(),
            if mode == "0" {
                TransactionState::Active
            } else {
                TransactionState::Idle
            }
        );
        assert_eq!(
            m.amount(),
            if mode == "2" {
                "9007199254740992.03"
            } else {
                "9007199254740992.20"
            }
        );
        assert_eq!(m.locked(), mode == "0");
        assert_eq!(m.trace().iter().filter(|x| *x == "STATUS").count(), 1);
        if mode == "0" {
            s.transaction(Transaction::Rollback).unwrap();
            assert_eq!(m.amount(), "9007199254740992.03");
        }
    }
}
#[test]
fn concrete_application_rejects_bad_modes_idle_and_unknown_without_replay() {
    use crate::service::own_services::order_adjustment::Application;
    let app = Application::create().unwrap();
    let (mut s, m) = caller_fixture();
    let mut values = BTreeMap::from([
        ("MODE".into(), "0".into()),
        ("DEPT".into(), "A".into()),
        ("IDENT".into(), "1".into()),
        ("DELTA".into(), "0.17".into()),
    ]);
    assert!(app.execute(&mut s, &values).is_err());
    assert_eq!(m.trace(), ["STATUS"]);
    s.transaction(Transaction::Begin).unwrap();
    values.insert("MODE".into(), "3".into());
    assert!(app.execute(&mut s, &values).is_err());
    assert_eq!(m.trace(), ["STATUS", "Begin"]);
    values.insert("MODE".into(), "0".into());
    m.lose_sql();
    assert!(app.execute(&mut s, &values).is_err());
    assert!(!s.is_usable());
    let n = m.trace().len();
    assert!(app.execute(&mut s, &values).is_err());
    assert_eq!(m.trace().len(), n);
    assert_eq!(m.amount(), "9007199254740992.03");
    assert!(
        !m.trace()
            .iter()
            .any(|x| x.contains("UPDATE") || x.contains("CLOSE") || x == "Rollback")
    );
}

#[cfg(feature = "native-rpg-record-program-tests")]
mod generic_programs {
    use super::*;
    mod scan {
        include!(concat!(env!("OUT_DIR"), "/generic-scan.rs"));
    }
    mod adjust {
        include!(concat!(env!("OUT_DIR"), "/generic-adjust.rs"));
    }
    mod cursor_total {
        include!(concat!(env!("OUT_DIR"), "/generic-cursor_total.rs"));
    }
    mod cursor_apply {
        include!(concat!(env!("OUT_DIR"), "/generic-cursor_apply.rs"));
    }
    mod nullable_scan {
        include!(concat!(env!("OUT_DIR"), "/generic-nullable_scan.rs"));
    }
    mod nullable_write {
        include!(concat!(env!("OUT_DIR"), "/generic-nullable_write.rs"));
    }
    mod prefix_scan {
        include!(concat!(env!("OUT_DIR"), "/generic-prefix_scan.rs"));
    }
    mod prefix_adjust {
        include!(concat!(env!("OUT_DIR"), "/generic-prefix_adjust.rs"));
    }
    mod null_key_scan {
        include!(concat!(env!("OUT_DIR"), "/generic-null_key_scan.rs"));
    }
    mod null_key_adjust {
        include!(concat!(env!("OUT_DIR"), "/generic-null_key_adjust.rs"));
    }
    fn wire_session() -> (
        Session<JobDriver<crate::embedded_sql::RecordChannel<Channel>>>,
        Storage,
    ) {
        let data = Arc::new(Mutex::new(state()));
        let channel = Channel {
            server: Server::default(),
            physical: Physical(data.clone()),
        };
        let driver = JobDriver::new(crate::embedded_sql::RecordChannel::new(channel)).unwrap();
        (Session::new(driver), Storage(data))
    }
    fn seed_groups(data: &Storage) {
        let mut m = data.0.lock().unwrap();
        m.rows.extend([
            (("M1".into(), "B".into(), 1), "3.00".into()),
            (("M2".into(), "A".into(), 2), "22.00".into()),
            (("M2".into(), "B".into(), 1), "33.00".into()),
        ]);
        m.committed = m.rows.clone();
    }
    fn seed_nullable_keys(data: &Storage) {
        let mut m = data.0.lock().unwrap();
        m.rows.clear();
        m.nullable_keys = true;
        for member in ["M1", "M2"] {
            for (dept, id, amount) in [
                ("A", 1, "10.00"),
                ("A", 2, "20.00"),
                ("A", 3, "30.00"),
                ("X", 4, "40.00"),
                ("X", 5, "50.00"),
                ("B", 6, "60.00"),
            ] {
                let identity = (member.to_string(), dept.to_string(), id);
                if id == 4 || id == 5 {
                    m.null_depts.insert(identity.clone());
                }
                if id == 2 || id == 3 || id == 5 {
                    m.null_ids.insert(identity.clone());
                }
                m.rows.insert(identity, amount.to_string());
            }
        }
        m.committed = m.rows.clone();
        m.committed_null_depts = m.null_depts.clone();
        m.committed_null_ids = m.null_ids.clone();
    }
    fn interpreted(
        b: &l400_rpg_frontend::record_program::Build,
        s: &mut Session<JobDriver<crate::embedded_sql::RecordChannel<Channel>>>,
        args: &BTreeMap<String, String>,
    ) -> Result<Vec<String>, Diagnostic> {
        let mut port = CallerRecords::new(s);
        for (f, c) in b.files().iter().zip(&b.config().files) {
            let (library, file) = c.target.split_once('/').unwrap();
            port.open(
                f,
                Target {
                    cursor: &c.cursor,
                    library,
                    file,
                    member: &c.member,
                },
            )?;
        }
        let files = b.files().iter().map(|f| f.binding().clone()).collect();
        let mut frame;
        if b.config().sql {
            let p = b.sql_metadata()?.bind_record_port(files)?;
            frame = p.host_frame(args)?;
            p.execute(
                &mut frame,
                &mut port,
                l400_rpg_frontend::ExecutionLimits::default(),
            )
            .map_err(|e| invalid(e.to_string()))?;
        } else {
            let p = b.io_metadata()?.bind_port(files)?;
            frame = p.host_frame(args)?;
            p.execute(
                &mut frame,
                &mut port,
                l400_rpg_frontend::ExecutionLimits::default(),
            )?;
        }
        let result = b
            .config()
            .results
            .iter()
            .map(|n| frame.text(n).map(|v| format!("{n}={v}")))
            .collect::<Result<Vec<_>, _>>()?;
        for f in b.files() {
            port.close(f.binding().file())?;
        }
        Ok(result)
    }
    #[test]
    fn nullable_prefix_groups_match_in_interpreter_and_native_with_mixed_order_and_local_ds() {
        let b = null_key_scan::record_build().unwrap();
        let n = null_key_scan::record_native(&b).unwrap();
        for native in [false, true] {
            let (mut s, data) = wire_session();
            seed_nullable_keys(&data);
            for (group, flag, expected) in [
                (
                    "A",
                    "0",
                    [
                        "COUNT=3",
                        "TOTAL=60.00",
                        "EQUAL=*ON",
                        "FIRSTID=999",
                        "FIRSTNULL=-1",
                        "NULLCOUNT=2",
                    ],
                ),
                (
                    "Z",
                    "-1",
                    [
                        "COUNT=2",
                        "TOTAL=90.00",
                        "EQUAL=*ON",
                        "FIRSTID=999",
                        "FIRSTNULL=-1",
                        "NULLCOUNT=1",
                    ],
                ),
                (
                    "B",
                    "0",
                    [
                        "COUNT=1",
                        "TOTAL=60.00",
                        "EQUAL=*ON",
                        "FIRSTID=6",
                        "FIRSTNULL=0",
                        "NULLCOUNT=0",
                    ],
                ),
            ] {
                let args = b.arguments([group.into(), flag.into()]).unwrap();
                let result = if native {
                    crate::rpg_program::run(&b, &n, &mut s, &args).map_err(invalid)
                } else {
                    interpreted(&b, &mut s, &args)
                };
                assert_eq!(result.unwrap(), expected);
            }
            assert!(!data.locked());
            assert_eq!(s.transaction_state(), TransactionState::Idle);
            let m = data.0.lock().unwrap();
            assert!(m.key_requests.iter().any(|k| k == &[None]));
            assert!(!m.key_requests.iter().any(|k| k == &[Some("Z".into())]));
            assert_eq!(m.trace.iter().filter(|x| *x == "STATUS").count(), 1);
        }
    }
    #[test]
    fn nullable_chain_updates_first_null_duplicate_on_same_caller_and_explicit_transaction() {
        let b = null_key_adjust::record_build().unwrap();
        let n = null_key_adjust::record_native(&b).unwrap();
        for native in [false, true] {
            for mode in ["0", "1", "2"] {
                let (mut s, data) = wire_session();
                seed_nullable_keys(&data);
                s.transaction(Transaction::Begin).unwrap();
                let args = b
                    .arguments([
                        "A".into(),
                        "777".into(),
                        "0".into(),
                        "-1".into(),
                        "0.75".into(),
                        mode.into(),
                    ])
                    .unwrap();
                let result = if native {
                    crate::rpg_program::run(&b, &n, &mut s, &args).map_err(invalid)
                } else {
                    interpreted(&b, &mut s, &args)
                };
                assert_eq!(
                    result.unwrap(),
                    ["NEXT=20.75", "ACTUALID=777", "ACTUALNULL=-1", "FOUND=*ON"]
                );
                let m = data.0.lock().unwrap();
                assert_eq!(m.key_requests, [vec![Some("A".into()), None]]);
                let first = ("M2".into(), "A".into(), 2);
                assert_eq!(m.rows[&first], if mode == "2" { "20.00" } else { "20.75" });
                assert_eq!(m.rows[&("M2".into(), "A".into(), 3)], "30.00");
                assert_eq!(m.rows[&("M1".into(), "A".into(), 2)], "20.00");
                assert!(m.null_ids.contains(&first));
                if mode == "0" {
                    assert_eq!(m.locks, BTreeSet::from([first]));
                } else {
                    assert!(m.locks.is_empty());
                }
                drop(m);
                if mode == "0" {
                    assert_eq!(s.transaction_state(), TransactionState::Active);
                    s.transaction(Transaction::Rollback).unwrap();
                } else {
                    assert_eq!(s.transaction_state(), TransactionState::Idle);
                }
            }
        }
    }
    #[test]
    fn nullable_full_setll_and_reade_preserve_null_order_duplicate_ties_and_eof() {
        let build = null_key_scan::record_build().unwrap();
        for file in ["STORE", "VIEW"] {
            let (mut s, data) = wire_session();
            seed_nullable_keys(&data);
            let mut port = CallerRecords::new(&mut s);
            port.open(
                &build.files()[0],
                Target {
                    cursor: "KEYS",
                    library: "QGPL",
                    file,
                    member: "M1",
                },
            )
            .unwrap();
            let empty = BTreeSet::new();
            let prefix = vec!["A".into()];
            port.execute_nullable_keys(NullableKeyRequest {
                request: Request {
                    file: "INVENTORY",
                    operation: Operation::Setll,
                    keys: &prefix,
                    record: None,
                },
                nulls: &empty,
                key_nulls: &BTreeSet::new(),
            })
            .unwrap();
            let first = port
                .execute_nullable(NullableRequest {
                    request: Request {
                        file: "INVENTORY",
                        operation: Operation::Read,
                        keys: &[],
                        record: None,
                    },
                    nulls: &empty,
                })
                .unwrap();
            assert_eq!(first.nulls.contains("ID"), file == "VIEW");
            let keys = vec!["A".into(), "ignored NULL slot".into()];
            let mask = BTreeSet::from([1]);
            let ack = port
                .execute_nullable_keys(NullableKeyRequest {
                    request: Request {
                        file: "INVENTORY",
                        operation: Operation::Setll,
                        keys: &keys,
                        record: None,
                    },
                    nulls: &empty,
                    key_nulls: &mask,
                })
                .unwrap();
            assert!(ack.reply.status.equal && ack.reply.record.is_none());
            for amount in ["20.00", "30.00"] {
                let row = port
                    .execute_nullable_keys(NullableKeyRequest {
                        request: Request {
                            file: "INVENTORY",
                            operation: Operation::Reade,
                            keys: &keys,
                            record: None,
                        },
                        nulls: &empty,
                        key_nulls: &mask,
                    })
                    .unwrap();
                assert!(row.nulls.contains("ID"));
                assert_eq!(
                    build.files()[0]
                        .binding()
                        .record()
                        .binding()
                        .decode(row.reply.record.as_ref().unwrap())
                        .unwrap()["AMOUNT"],
                    amount
                );
            }
            let eof = port
                .execute_nullable_keys(NullableKeyRequest {
                    request: Request {
                        file: "INVENTORY",
                        operation: Operation::Reade,
                        keys: &keys,
                        record: None,
                    },
                    nulls: &empty,
                    key_nulls: &mask,
                })
                .unwrap();
            assert!(eof.reply.status.eof && eof.reply.record.is_none() && eof.nulls.is_empty());
            let count = data.trace().len();
            assert!(
                port.execute_nullable(NullableRequest {
                    request: Request {
                        file: "INVENTORY",
                        operation: Operation::Read,
                        keys: &[],
                        record: None
                    },
                    nulls: &empty
                })
                .is_err()
            );
            assert_eq!(data.trace().len(), count);
        }
    }
    #[test]
    fn all_null_and_nonnull_keys_remain_distinct_and_invalid_flags_are_atomic() {
        let b = null_key_adjust::record_build().unwrap();
        let n = null_key_adjust::record_native(&b).unwrap();
        for native in [false, true] {
            let (mut s, data) = wire_session();
            seed_nullable_keys(&data);
            s.transaction(Transaction::Begin).unwrap();
            let args = b
                .arguments([
                    "Z".into(),
                    "888".into(),
                    "-1".into(),
                    "-1".into(),
                    "0.75".into(),
                    "0".into(),
                ])
                .unwrap();
            let result = if native {
                crate::rpg_program::run(&b, &n, &mut s, &args).map_err(invalid)
            } else {
                interpreted(&b, &mut s, &args)
            };
            assert_eq!(
                result.unwrap(),
                ["NEXT=50.75", "ACTUALID=888", "ACTUALNULL=-1", "FOUND=*ON"]
            );
            assert_eq!(data.0.lock().unwrap().key_requests, [vec![None, None]]);
            s.transaction(Transaction::Rollback).unwrap();
            assert_eq!(
                data.0.lock().unwrap().rows[&("M2".into(), "X".into(), 5)],
                "50.00"
            );
            s.transaction(Transaction::Begin).unwrap();
            let args = b
                .arguments([
                    "A".into(),
                    "1".into(),
                    "0".into(),
                    "0".into(),
                    "0.75".into(),
                    "0".into(),
                ])
                .unwrap();
            let result = if native {
                crate::rpg_program::run(&b, &n, &mut s, &args).map_err(invalid)
            } else {
                interpreted(&b, &mut s, &args)
            };
            assert_eq!(
                result.unwrap(),
                ["NEXT=10.75", "ACTUALID=1", "ACTUALNULL=0", "FOUND=*ON"]
            );
            s.transaction(Transaction::Rollback).unwrap();
            s.transaction(Transaction::Begin).unwrap();
            let before = data.0.lock().unwrap().rows.clone();
            let count = data.0.lock().unwrap().key_requests.len();
            let args = b
                .arguments([
                    "A".into(),
                    "1".into(),
                    "1".into(),
                    "0".into(),
                    "0.75".into(),
                    "0".into(),
                ])
                .unwrap();
            let failed = if native {
                crate::rpg_program::run(&b, &n, &mut s, &args).map_err(invalid)
            } else {
                interpreted(&b, &mut s, &args)
            };
            assert!(failed.err().unwrap().message.contains("-1 or0"));
            let m = data.0.lock().unwrap();
            assert_eq!(m.rows, before);
            assert_eq!(m.key_requests.len(), count);
            assert!(m.locks.is_empty());
        }
    }
    #[test]
    fn unknown_nullable_read_is_not_replayed_and_bad_key_masks_never_dispatch() {
        let b = null_key_adjust::record_build().unwrap();
        let n = null_key_adjust::record_native(&b).unwrap();
        for malformed in [false, true] {
            let (mut s, data) = wire_session();
            seed_nullable_keys(&data);
            s.transaction(Transaction::Begin).unwrap();
            {
                let mut m = data.0.lock().unwrap();
                m.lost = !malformed;
                m.bad_row = malformed;
            }
            let args = b
                .arguments([
                    "A".into(),
                    "777".into(),
                    "0".into(),
                    "-1".into(),
                    "0.75".into(),
                    "0".into(),
                ])
                .unwrap();
            assert!(crate::rpg_program::run(&b, &n, &mut s, &args).is_err());
            let count = data.trace().len();
            assert!(!s.is_usable());
            assert!(crate::rpg_program::run(&b, &n, &mut s, &args).is_err());
            assert_eq!(data.trace().len(), count);
            assert!(
                !data
                    .trace()
                    .iter()
                    .any(|x| x == "SQL" || x.contains("UPDATE"))
            );
        }
        let (mut s, data) = wire_session();
        seed_nullable_keys(&data);
        s.transaction(Transaction::Begin).unwrap();
        let mut port = CallerRecords::new(&mut s);
        port.open(
            &b.files()[0],
            Target {
                cursor: "NULLADJ",
                library: "QGPL",
                file: "STORE",
                member: "M2",
            },
        )
        .unwrap();
        let before = data.trace().len();
        let empty = BTreeSet::new();
        let keys = vec!["A".into(), "ignored".into()];
        assert!(
            port.execute_nullable(NullableRequest {
                request: Request {
                    file: "BALANCES",
                    operation: Operation::Chain,
                    keys: &keys,
                    record: None
                },
                nulls: &empty
            })
            .is_err()
        );
        let bad = BTreeSet::from([2]);
        assert!(
            port.execute_nullable_keys(NullableKeyRequest {
                request: Request {
                    file: "BALANCES",
                    operation: Operation::Chain,
                    keys: &keys,
                    record: None
                },
                nulls: &empty,
                key_nulls: &bad
            })
            .is_err()
        );
        assert_eq!(data.trace().len(), before);
        let mask = BTreeSet::from([1]);
        let r = port
            .execute_nullable_keys(NullableKeyRequest {
                request: Request {
                    file: "BALANCES",
                    operation: Operation::Chain,
                    keys: &keys,
                    record: None,
                },
                nulls: &empty,
                key_nulls: &mask,
            })
            .unwrap();
        assert!(r.nulls.contains("ID"));
        assert_eq!(
            data.0.lock().unwrap().key_requests,
            [vec![Some("A".into()), None]]
        );
    }
    #[test]
    fn native_prefix_setll_reade_respects_lf_order_member_and_group_boundaries() {
        let (mut s, data) = wire_session();
        seed_groups(&data);
        let build = prefix_scan::record_build().unwrap();
        let native = prefix_scan::record_native(&build).unwrap();
        for (group, expected) in [
            ("A", ["COUNT=2", "TOTAL=9007199254740994.53", "EQUAL=*ON"]),
            ("B", ["COUNT=1", "TOTAL=3.00", "EQUAL=*ON"]),
            ("Z", ["COUNT=0", "TOTAL=0.00", "EQUAL=*OFF"]),
        ] {
            let args = build.arguments([group.into()]).unwrap();
            assert_eq!(
                crate::rpg_program::run(&build, &native, &mut s, &args).unwrap(),
                expected
            );
        }
        assert_eq!(s.transaction_state(), TransactionState::Idle);
        assert!(!data.locked());
        let m = data.0.lock().unwrap();
        assert!(!m.key_lengths.is_empty());
        assert!(m.key_lengths.iter().all(|&n| n == 1));
        assert_eq!(m.trace.iter().filter(|s| *s == "STATUS").count(), 1);
    }
    #[test]
    fn native_prefix_chain_updates_only_first_row_with_caller_sql_locks_and_explicit_tx() {
        for mode in ["0", "1", "2"] {
            let (mut s, data) = wire_session();
            seed_groups(&data);
            s.transaction(Transaction::Begin).unwrap();
            let build = prefix_adjust::record_build().unwrap();
            let native = prefix_adjust::record_native(&build).unwrap();
            let args = build
                .arguments(["A".into(), "0.75".into(), mode.into()])
                .unwrap();
            assert_eq!(
                crate::rpg_program::run(&build, &native, &mut s, &args).unwrap(),
                ["NEXT=72.00", "SELECTED=1", "FOUND=*ON"]
            );
            let m = data.0.lock().unwrap();
            assert_eq!(
                m.rows[&("M2".into(), "A".into(), 1)],
                if mode == "2" { "71.25" } else { "72.00" }
            );
            assert_eq!(m.rows[&("M2".into(), "A".into(), 2)], "22.00");
            assert_eq!(m.rows[&("M2".into(), "B".into(), 1)], "33.00");
            assert_eq!(m.key_lengths, [1]);
            if mode == "0" {
                assert_eq!(m.locks, BTreeSet::from([("M2".into(), "A".into(), 1)]));
                assert_eq!(s.transaction_state(), TransactionState::Active);
            } else {
                assert!(m.locks.is_empty());
                assert_eq!(s.transaction_state(), TransactionState::Idle);
            }
            drop(m);
            if mode == "0" {
                s.transaction(Transaction::Rollback).unwrap();
                assert_eq!(
                    data.0.lock().unwrap().rows[&("M2".into(), "A".into(), 1)],
                    "71.25"
                );
            }
        }
    }
    #[test]
    fn native_prefix_missing_group_and_uncertain_read_have_no_update_or_replay() {
        let build = prefix_adjust::record_build().unwrap();
        let native = prefix_adjust::record_native(&build).unwrap();
        let (mut s, data) = wire_session();
        seed_groups(&data);
        s.transaction(Transaction::Begin).unwrap();
        let args = build
            .arguments(["Z".into(), "0.75".into(), "0".into()])
            .unwrap();
        assert_eq!(
            crate::rpg_program::run(&build, &native, &mut s, &args).unwrap(),
            ["NEXT=0.00", "SELECTED=0", "FOUND=*OFF"]
        );
        assert!(!data.locked());
        assert!(
            !data
                .trace()
                .iter()
                .any(|x| x == "SQL" || x.contains("UPDATE"))
        );
        s.transaction(Transaction::Rollback).unwrap();
        let (mut s, data) = wire_session();
        s.transaction(Transaction::Begin).unwrap();
        data.0.lock().unwrap().lost = true;
        let args = build
            .arguments(["A".into(), "0.75".into(), "0".into()])
            .unwrap();
        assert!(crate::rpg_program::run(&build, &native, &mut s, &args).is_err());
        let count = data.trace().len();
        assert!(!s.is_usable());
        assert!(crate::rpg_program::run(&build, &native, &mut s, &args).is_err());
        assert_eq!(data.trace().len(), count);
        assert_eq!(data.0.lock().unwrap().key_lengths, [1]);
        assert!(
            !data
                .trace()
                .iter()
                .any(|x| x == "SQL" || x.contains("UPDATE"))
        );
    }
    #[test]
    fn two_generic_native_programs_reborrow_caller_with_distinct_profiles_targets_and_members() {
        let (mut session, data) = wire_session();
        let scan = scan::record_build().unwrap();
        let n = scan::record_native(&scan).unwrap();
        let values = scan.arguments(["2".into()]).unwrap();
        let output = crate::rpg_program::run(&scan, &n, &mut session, &values).unwrap();
        assert_eq!(
            output,
            ["COUNT=2", "TOTAL=9007199254740994.53", "EQUAL=*ON"]
        );
        assert_eq!(session.transaction_state(), TransactionState::Idle);
        assert!(!data.locked());
        let adjust = adjust::record_build().unwrap();
        let native = adjust::record_native(&adjust).unwrap();
        let values = adjust
            .arguments(["1".into(), "0.75".into(), "0".into()])
            .unwrap();
        let before = data.trace().len();
        assert!(crate::rpg_program::run(&adjust, &native, &mut session, &values).is_err());
        assert_eq!(data.trace().len(), before);
        session.transaction(Transaction::Begin).unwrap();
        let output = crate::rpg_program::run(&adjust, &native, &mut session, &values).unwrap();
        assert_eq!(output, ["NEXT=72.00", "EQUAL=*ON"]);
        assert!(data.locked());
        assert_eq!(session.transaction_state(), TransactionState::Active);
        assert_eq!(
            data.0.lock().unwrap().rows[&("M2".into(), "A".into(), 1)],
            "72.00"
        );
        assert_eq!(data.amount(), "9007199254740992.03");
        session.transaction(Transaction::Rollback).unwrap();
        assert_eq!(
            data.0.lock().unwrap().rows[&("M2".into(), "A".into(), 1)],
            "71.25"
        );
        assert_eq!(data.trace().iter().filter(|s| *s == "STATUS").count(), 1);
    }
    #[test]
    fn setll_does_not_consume_copy_a_record_or_take_a_current_update_lock() {
        let (mut session, data) = wire_session();
        session.transaction(Transaction::Begin).unwrap();
        let program=IoProgram::compile("**free\ndcl-f F keyed usage(*input:*update);dcl-ds R qualified;DEPT char(1);ID packed(5:0);AMOUNT packed(18:2);end-ds;setll ('A':1) F;update F R;").unwrap();
        let dds = include_str!("../../../rpg_frontend/examples/record_input.dds")
            .replace("    8S 2", "   18S 2");
        let b = RecordBinding::compile(Kind::Printer, &dds, "LINE").unwrap();
        let f = program.bind_file("F", "R", &b, &["DEPT", "ID"]).unwrap();
        let bound = program.bind_port(vec![f]).unwrap();
        let mut port = CallerRecords::new(&mut session);
        port.open(&bound.files()[0], target("STORE")).unwrap();
        let mut frame = bound.host_frame(&BTreeMap::new()).unwrap();
        assert!(
            bound
                .execute(
                    &mut frame,
                    &mut port,
                    l400_rpg_frontend::ExecutionLimits::default()
                )
                .is_err()
        );
        assert_eq!(frame.text("R.AMOUNT").unwrap(), "0.00");
        assert!(!data.locked());
        assert_eq!(data.amount(), "9007199254740992.03");
        port.close("F").unwrap();
        port.session().transaction(Transaction::Rollback).unwrap();
    }
    #[test]
    fn setll_equal_not_found_and_end_reposition_are_observable_without_replaying_reads() {
        let (mut session, data) = wire_session();
        let build = scan::record_build().unwrap();
        let n = scan::record_native(&build).unwrap();
        for (start, expected) in [
            (
                "1",
                vec!["COUNT=1", "TOTAL=9007199254740992.03", "EQUAL=*ON"],
            ),
            (
                "3",
                vec!["COUNT=2", "TOTAL=9007199254740994.53", "EQUAL=*OFF"],
            ),
            ("0", vec!["COUNT=0", "TOTAL=0.00", "EQUAL=*OFF"]),
        ] {
            let args = build.arguments([start.into()]).unwrap();
            assert_eq!(
                crate::rpg_program::run(&build, &n, &mut session, &args).unwrap(),
                expected
            );
        }
        assert_eq!(data.trace().iter().filter(|s| *s == "STATUS").count(), 1);
        assert!(!data.locked());
    }
    #[test]
    fn generic_sql_can_explicitly_commit_or_rollback_and_old_scope_never_replays_uncertainty() {
        for mode in ["1", "2"] {
            let (mut session, data) = wire_session();
            session.transaction(Transaction::Begin).unwrap();
            let b = adjust::record_build().unwrap();
            let n = adjust::record_native(&b).unwrap();
            let args = b
                .arguments(["1".into(), "0.75".into(), mode.into()])
                .unwrap();
            assert_eq!(
                crate::rpg_program::run(&b, &n, &mut session, &args).unwrap(),
                ["NEXT=72.00", "EQUAL=*ON"]
            );
            assert_eq!(session.transaction_state(), TransactionState::Idle);
            assert_eq!(
                data.0.lock().unwrap().rows[&("M2".into(), "A".into(), 1)],
                if mode == "1" { "72.00" } else { "71.25" }
            );
            assert!(!data.locked());
        }
        let (mut session, data) = wire_session();
        session.transaction(Transaction::Begin).unwrap();
        data.lose_sql();
        let b = adjust::record_build().unwrap();
        let n = adjust::record_native(&b).unwrap();
        let args = b
            .arguments(["1".into(), "0.75".into(), "0".into()])
            .unwrap();
        assert!(crate::rpg_program::run(&b, &n, &mut session, &args).is_err());
        let count = data.trace().len();
        assert!(!session.is_usable());
        assert!(crate::rpg_program::run(&b, &n, &mut session, &args).is_err());
        assert_eq!(data.trace().len(), count);
    }
    #[test]
    fn two_native_cursor_record_programs_keep_null_distinct_and_share_caller_transaction() {
        let (mut s, data) = wire_session();
        s.transaction(Transaction::Begin).unwrap();
        let b = cursor_total::record_build().unwrap();
        let n = cursor_total::record_native(&b).unwrap();
        assert_eq!(
            crate::rpg_program::run(&b, &n, &mut s, &b.arguments([]).unwrap()).unwrap(),
            ["TOTAL=71.25", "NULLCOUNT=1", "RECORDAMOUNT=2.50"]
        );
        assert_eq!(s.transaction_state(), TransactionState::Active);
        let b = cursor_apply::record_build().unwrap();
        let n = cursor_apply::record_native(&b).unwrap();
        assert_eq!(
            crate::rpg_program::run(
                &b,
                &n,
                &mut s,
                &b.arguments(["1".into(), "0".into()]).unwrap()
            )
            .unwrap(),
            ["NEXT=72.00", "DELTANULL=0"]
        );
        assert!(data.locked());
        s.transaction(Transaction::Rollback).unwrap();
        assert_eq!(
            data.0.lock().unwrap().rows[&("M2".into(), "A".into(), 1)],
            "71.25"
        );
        s.transaction(Transaction::Begin).unwrap();
        data.0.lock().unwrap().null_delta = true;
        let before = data.trace().len();
        assert_eq!(
            crate::rpg_program::run(
                &b,
                &n,
                &mut s,
                &b.arguments(["1".into(), "0".into()]).unwrap()
            )
            .unwrap(),
            ["NEXT=71.25", "DELTANULL=-1"]
        );
        assert!(
            !data.trace()[before..]
                .iter()
                .any(|t| t.contains("UPDATE") || t == "SQL")
        );
        assert_eq!(data.trace().iter().filter(|s| *s == "STATUS").count(), 1);
        s.transaction(Transaction::Rollback).unwrap();
    }
    #[test]
    fn cancelled_unknown_and_invalid_cursor_data_stop_without_update_cleanup_or_replay() {
        for mode in 0..3 {
            let (mut s, data) = wire_session();
            s.transaction(Transaction::Begin).unwrap();
            {
                let mut m = data.0.lock().unwrap();
                m.cancel_fetch = mode == 0;
                m.lost_fetch = mode == 1;
                m.invalid_numeric = mode == 2;
            }
            let b = cursor_apply::record_build().unwrap();
            let n = cursor_apply::record_native(&b).unwrap();
            let args = b.arguments(["1".into(), "0".into()]).unwrap();
            let error = crate::rpg_program::run(&b, &n, &mut s, &args).unwrap_err();
            assert!(
                error.contains(if mode == 0 {
                    "57014"
                } else if mode == 1 {
                    "uncertain"
                } else {
                    "numeric"
                }),
                "{error}"
            );
            let trace = data.trace();
            assert!(
                !trace
                    .iter()
                    .any(|s| s.contains("UPDATE") || s.contains("CLOSE") || s == "Rollback")
            );
            assert!(data.locked());
            assert_eq!(
                data.0.lock().unwrap().rows[&("M2".into(), "A".into(), 1)],
                "71.25"
            );
            if mode < 2 {
                let len = trace.len();
                assert!(crate::rpg_program::run(&b, &n, &mut s, &args).is_err());
                assert_eq!(data.trace().len(), len);
            }
        }
    }
    #[test]
    fn native_nullable_lf_read_preserves_null_data_then_sets_nonnull_exactly() {
        let (mut session, data) = wire_session();
        {
            let mut m = data.0.lock().unwrap();
            m.nullable = true;
            m.null_rows.insert(("M1".into(), "A".into(), 2));
        }
        let b = nullable_scan::record_build().unwrap();
        let n = nullable_scan::record_native(&b).unwrap();
        assert_eq!(
            crate::rpg_program::run(&b, &n, &mut session, &b.arguments([]).unwrap()).unwrap(),
            [
                "FIRST=99.25",
                "FIRSTNULL=-1",
                "LAST=9007199254740992.03",
                "LASTNULL=0"
            ]
        );
        assert!(!data.locked());
        assert_eq!(session.transaction_state(), TransactionState::Idle);
    }
    #[test]
    fn native_nullable_pf_write_and_update_keep_real_null_distinct_and_caller_rollback() {
        let (mut session, data) = wire_session();
        data.0.lock().unwrap().nullable = true;
        session.transaction(Transaction::Begin).unwrap();
        let b = nullable_write::record_build().unwrap();
        let n = nullable_write::record_native(&b).unwrap();
        let key = ("M2".into(), "A".into(), 7);
        for (mode, flag, value) in [
            ("0", "-1", "13.50"),
            ("1", "0", "17.75"),
            ("1", "-1", "33.25"),
        ] {
            let args = b
                .arguments(["7".into(), value.into(), flag.into(), mode.into()])
                .unwrap();
            assert_eq!(
                crate::rpg_program::run(&b, &n, &mut session, &args).unwrap(),
                [format!("ACTUAL={value}"), format!("ACTUALNULL={flag}")]
            );
            assert_eq!(
                data.0.lock().unwrap().null_rows.contains(&key),
                flag == "-1"
            );
            assert!(data.locked());
        }
        session.transaction(Transaction::Rollback).unwrap();
        assert!(!data.0.lock().unwrap().rows.contains_key(&key));
        assert!(!data.0.lock().unwrap().null_rows.contains(&key));
        assert!(!data.locked());
        assert_eq!(data.trace().iter().filter(|s| *s == "STATUS").count(), 1);
        session.transaction(Transaction::Begin).unwrap();
        let args = b
            .arguments(["7".into(), "41.50".into(), "-1".into(), "0".into()])
            .unwrap();
        crate::rpg_program::run(&b, &n, &mut session, &args).unwrap();
        session.transaction(Transaction::Commit).unwrap();
        session.transaction(Transaction::Begin).unwrap();
        let args = b
            .arguments(["7".into(), "42.75".into(), "0".into(), "1".into()])
            .unwrap();
        crate::rpg_program::run(&b, &n, &mut session, &args).unwrap();
        assert!(!data.0.lock().unwrap().null_rows.contains(&key));
        session.transaction(Transaction::Rollback).unwrap();
        assert!(data.0.lock().unwrap().null_rows.contains(&key));
    }
    #[test]
    fn invalid_null_flag_never_writes_and_nullable_type_error_never_publishes_partial_data() {
        for flag in ["1", "-2"] {
            let (mut session, data) = wire_session();
            data.0.lock().unwrap().nullable = true;
            session.transaction(Transaction::Begin).unwrap();
            let b = nullable_write::record_build().unwrap();
            let n = nullable_write::record_native(&b).unwrap();
            let args = b
                .arguments(["7".into(), "13.50".into(), flag.into(), "0".into()])
                .unwrap();
            assert!(
                crate::rpg_program::run(&b, &n, &mut session, &args)
                    .unwrap_err()
                    .contains("indicator")
            );
            assert!(
                !data
                    .trace()
                    .iter()
                    .any(|s| s.contains("WRITE") || s.contains("UPDATE"))
            );
            assert!(
                !data
                    .0
                    .lock()
                    .unwrap()
                    .rows
                    .contains_key(&("M2".into(), "A".into(), 7))
            );
        }
        let (mut session, data) = wire_session();
        {
            let mut m = data.0.lock().unwrap();
            m.nullable = true;
            m.invalid_record = true;
        }
        let b = nullable_scan::record_build().unwrap();
        let p = b.io_metadata().unwrap();
        let bound = p
            .bind_port(b.files().iter().map(|f| f.binding().clone()).collect())
            .unwrap();
        let mut frame = bound.host_frame(&BTreeMap::new()).unwrap();
        let mut port = CallerRecords::new(&mut session);
        port.open(
            &bound.files()[0],
            Target {
                cursor: "BADTYPE",
                library: "QGPL",
                file: "VIEW",
                member: "M1",
            },
        )
        .unwrap();
        assert!(
            bound
                .execute(
                    &mut frame,
                    &mut port,
                    l400_rpg_frontend::ExecutionLimits::default()
                )
                .is_err()
        );
        assert_eq!(frame.text("ITEM.DEPT").unwrap(), " ");
        assert_eq!(frame.text("ITEM.ID").unwrap(), "0");
        assert_eq!(frame.text("ITEM.AMOUNT").unwrap(), "99.25");
        assert_eq!(frame.text("ITEM.AMOUNT_NULL").unwrap(), "0");
        assert!(frame.text("FIRST").unwrap() == "0.00");
    }
}
