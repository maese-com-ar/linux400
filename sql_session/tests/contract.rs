//! Protocol fixtures exercise dispatch/binding; they do not execute or emulate SQL.
use l400_rpg_frontend::sql::{HostType, SqlProgram};
use l400_sql_session::{
    Driver, Effect, Failure, Limits, Origin, Reply, Request, Session, SqlState,
};
use std::{
    cell::RefCell,
    collections::{BTreeMap, VecDeque},
    rc::Rc,
};
#[derive(Debug, Clone)]
struct Sent {
    sql: String,
    parameters: Vec<Option<String>>,
}
struct ContractFixture {
    replies: VecDeque<Result<Reply, Failure>>,
    sent: Rc<RefCell<Vec<Sent>>>,
    question: bool,
}
impl Driver for ContractFixture {
    fn backend(&self) -> &str {
        "protocol-contract fixture; NO DATABASE"
    }
    fn placeholder(&self, n: usize, _: HostType) -> Result<String, Failure> {
        Ok(if self.question {
            "?".into()
        } else {
            format!("$fixture{n}")
        })
    }
    fn execute(&mut self, request: Request<'_>) -> Result<Reply, Failure> {
        self.sent.borrow_mut().push(Sent {
            sql: request.query.into(),
            parameters: request.parameters.iter().map(|p| p.text.clone()).collect(),
        });
        self.replies
            .pop_front()
            .expect("No fixture response was configured")
    }
}
fn fixture(
    replies: Vec<Result<Reply, Failure>>,
    question: bool,
) -> (Session<ContractFixture>, Rc<RefCell<Vec<Sent>>>) {
    let sent = Rc::new(RefCell::new(vec![]));
    (
        Session::new(ContractFixture {
            replies: replies.into(),
            sent: sent.clone(),
            question,
        }),
        sent,
    )
}
const DECL: &str = "**free\ndcl-s Text char(8) inz('Keep');\ndcl-s Price packed(8:2) inz(12.50);\ndcl-s N int(5) inz(-1);\n";
fn program(body: &str) -> SqlProgram {
    SqlProgram::precompile(&format!("{DECL}{body}")).unwrap()
}
fn data(cells: &[Option<&str>]) -> Reply {
    Reply::Rows {
        columns: cells.len(),
        rows: vec![cells.iter().map(|c| c.map(str::to_string)).collect()],
    }
}

#[test]
fn sqlstate_is_validated_and_vendor_codes_are_not_interpreted_from_messages() {
    for code in ["00000", "02000", "23505", "08P01", "38553"] {
        let s = SqlState::parse(code).unwrap();
        assert_eq!(s.as_str(), code);
        assert_eq!(s.class(), &code[..2]);
    }
    for bad in ["", "2350", "235050", "08p01", "22 00", "é000"] {
        assert!(SqlState::parse(bad).is_err());
    }
}
#[test]
fn selected_driver_renders_neutral_slots_without_interpolating_values() {
    let p = program("exec sql insert into fixture values(:Text,:Price :N);");
    let mut frame = p.host_frame(&BTreeMap::new()).unwrap();
    frame.set("Text", "x';--").unwrap();
    let (mut s, sent) = fixture(vec![Ok(Reply::Command { affected_rows: 1 })], true);
    let status = s.run(p.statements()[0], &mut frame).unwrap();
    assert_eq!(status.state, SqlState::SUCCESS);
    let sent = sent.borrow();
    assert!(sent[0].sql.contains("values(?,?)"));
    assert!(!sent[0].sql.contains("::text"));
    assert!(!sent[0].sql.contains("x';--"));
    assert_eq!(sent[0].parameters, [Some("x';--   ".into()), None]);
    assert!(status.backend.contains("NO DATABASE"));
}
#[test]
fn singleton_row_updates_hosts_and_null_indicators_together() {
    let p = program("exec sql select name,price into :Text,:Price :N from fixture;");
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut s, _) = fixture(
        vec![
            Ok(data(&[Some("New"), None])),
            Ok(data(&[Some("Next"), Some("1.2")])),
        ],
        false,
    );
    let status = s.run(p.statements()[0], &mut f).unwrap();
    assert_eq!((status.state, status.rows_assigned), (SqlState::SUCCESS, 1));
    assert_eq!(f.text("Price").unwrap(), "12.50");
    assert_eq!(f.text("N").unwrap(), "-1");
    s.run(p.statements()[0], &mut f).unwrap();
    assert_eq!(f.text("Price").unwrap(), "1.20");
    assert_eq!(f.text("N").unwrap(), "0");
}
#[test]
fn zero_rows_reports_no_data_without_modifying_hosts() {
    let p = program("exec sql select name into :Text from fixture;");
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut s, _) = fixture(
        vec![Ok(Reply::Rows {
            columns: 1,
            rows: vec![],
        })],
        false,
    );
    let status = s.run(p.statements()[0], &mut f).unwrap();
    assert_eq!(status.state, SqlState::NO_DATA);
    assert_eq!(status.rows_assigned, 0);
    assert_eq!(f.text("Text").unwrap(), "Keep    ");
}
#[test]
fn too_many_rows_and_wrong_column_counts_do_not_bind_a_partial_row() {
    let p = program("exec sql select name into :Text from fixture;");
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let cases = [
        (
            Reply::Rows {
                columns: 1,
                rows: vec![vec![Some("First".into())], vec![Some("Second".into())]],
            },
            SqlState::CARDINALITY,
        ),
        (
            Reply::Rows {
                columns: 2,
                rows: vec![vec![Some("First".into()), None]],
            },
            SqlState::COUNT,
        ),
    ];
    for (reply, state) in cases {
        let (mut s, _) = fixture(vec![Ok(reply)], false);
        let error = s.run(p.statements()[0], &mut f).unwrap_err();
        assert_eq!(error.state, Some(state));
        assert_eq!(error.origin, Origin::Session);
        assert_eq!(f.text("Text").unwrap(), "Keep    ");
    }
}
#[test]
fn host_null_and_coercion_errors_are_local_after_completed_driver_result() {
    let p = program("exec sql select name,price into :Text,:Price from fixture;");
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    for (reply, state) in [
        (data(&[Some("New"), None]), SqlState::NULL_INDICATOR),
        (data(&[Some("New"), Some("1.234")]), SqlState::DATA),
    ] {
        let (mut s, _) = fixture(vec![Ok(reply)], false);
        let error = s.run(p.statements()[0], &mut f).unwrap_err();
        assert_eq!(error.state, Some(state));
        assert_eq!(
            (error.origin, error.effect),
            (Origin::HostBinding, Effect::Completed)
        );
        assert_eq!(f.text("Text").unwrap(), "Keep    ");
        assert_eq!(f.text("Price").unwrap(), "12.50");
    }
}
#[test]
fn server_sqlstate_is_preserved_and_no_hidden_transaction_control_is_sent() {
    let p = program("exec sql update fixture set price=:Price;");
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let supplied = Failure::new(
        Some(SqlState::parse("23505").unwrap()),
        Origin::Backend,
        Effect::ServerReported,
        "mensaje localizado, no se analiza",
    );
    let (mut s, sent) = fixture(
        vec![
            Err(supplied.clone()),
            Ok(Reply::Command { affected_rows: 0 }),
        ],
        false,
    );
    let error = s.run(p.statements()[0], &mut f).unwrap_err();
    assert_eq!(error.state, supplied.state);
    assert_eq!(error.message, supplied.message);
    assert!(s.is_usable());
    assert_eq!(
        s.run(p.statements()[0], &mut f).unwrap().state,
        SqlState::SUCCESS
    );
    let sent = sent.borrow();
    assert_eq!(sent.len(), 2);
    assert!(sent.iter().all(|r| r.sql.starts_with("update fixture")));
}
#[test]
fn unknown_outcome_blocks_further_dispatch_without_retry_reconnect_or_replay() {
    let p = program("exec sql update fixture set price=:Price;");
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut s, sent) = fixture(
        vec![Err(Failure::new(
            Some(SqlState::CONNECTION),
            Origin::Transport,
            Effect::Unknown,
            "uncertain transport outcome",
        ))],
        false,
    );
    assert_eq!(
        s.run(p.statements()[0], &mut f).unwrap_err().effect,
        Effect::Unknown
    );
    assert!(!s.is_usable());
    let error = s.run(p.statements()[0], &mut f).unwrap_err();
    assert_eq!(
        (error.state, error.effect),
        (Some(SqlState::CLOSED), Effect::NotSent)
    );
    assert_eq!(sent.borrow().len(), 1);
}
#[test]
fn output_schema_is_validated_before_sending_any_query() {
    let p = program("exec sql select name into :Text from fixture;");
    let other = SqlProgram::precompile(&format!(
        "{}exec sql select name into :Text from fixture;",
        DECL.replace("char(8)", "char(9)")
    ))
    .unwrap();
    let mut f = other.host_frame(&BTreeMap::new()).unwrap();
    let (mut s, sent) = fixture(vec![], false);
    let e = s.run(p.statements()[0], &mut f).unwrap_err();
    assert_eq!((e.origin, e.effect), (Origin::HostBinding, Effect::NotSent));
    assert!(sent.borrow().is_empty());
}
#[test]
fn result_limits_and_protocol_shapes_preserve_hosts_and_effect_information() {
    let p = program("exec sql select name into :Text from fixture;");
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let (session, _) = fixture(vec![Ok(data(&[Some("large")]))], false);
    let d = session.into_driver();
    let mut s = Session::with_limits(
        d,
        Limits {
            columns: 1,
            cell_bytes: 3,
            result_bytes: 3,
        },
    )
    .unwrap();
    assert_eq!(
        s.run(p.statements()[0], &mut f).unwrap_err().state,
        Some(SqlState::LIMIT)
    );
    assert_eq!(f.text("Text").unwrap(), "Keep    ");
    let (mut s, _) = fixture(vec![Ok(Reply::Command { affected_rows: 1 })], false);
    assert_eq!(
        s.run(p.statements()[0], &mut f).unwrap_err().state,
        Some(SqlState::PROTOCOL)
    );
    assert!(!s.is_usable());
}

#[test]
fn placeholder_like_literals_and_into_removal_survive_backend_rendering() {
    let p = program(
        "exec sql select 'literal $1',price into :Text,:Price :N from fixture where price=:Price :N;",
    );
    let mut frame = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut s, sent) = fixture(vec![Ok(data(&[Some("New"), None]))], true);
    s.run(p.statements()[0], &mut frame).unwrap();
    let sent = sent.borrow();
    assert!(sent[0].sql.contains("'literal $1'"));
    assert!(!sent[0].sql.contains("into :Text"));
    assert!(sent[0].sql.contains("where price=?"));
    assert_eq!(sent[0].parameters, vec![None]);
}
#[test]
fn unsupported_driver_parameter_type_stops_before_dispatch() {
    struct Unsupported;
    impl Driver for Unsupported {
        fn backend(&self) -> &str {
            "unimplemented contract driver; NO DATABASE"
        }
        fn placeholder(&self, _: usize, _: HostType) -> Result<String, Failure> {
            Err(Failure::new(
                Some(SqlState::UNSUPPORTED),
                Origin::Dialect,
                Effect::NotSent,
                "Unsupported type",
            ))
        }
        fn execute(&mut self, _: Request<'_>) -> Result<Reply, Failure> {
            panic!("A rejected parameter must never be dispatched")
        }
    }
    let p = program("exec sql update fixture set price=:Price;");
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let mut s = Session::new(Unsupported);
    let e = s.run(p.statements()[0], &mut f).unwrap_err();
    assert_eq!(
        (e.state, e.origin, e.effect),
        (
            Some(SqlState::UNSUPPORTED),
            Origin::Dialect,
            Effect::NotSent
        )
    );
}
