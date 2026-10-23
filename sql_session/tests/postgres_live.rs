//! NOT part of the qualified default run. Requires a separately authorized fixture.
#[cfg(feature = "postgres-libpq")]
#[test]
#[ignore = "requires an explicit existing authorized synthetic PostgreSQL endpoint; never starts a server"]
fn live_parameter_null_no_data_and_server_sqlstate() {
    use l400_rpg_frontend::sql::SqlProgram;
    use l400_sql_session::{Origin, Session, SqlState, libpq::LibpqDriver};
    use std::collections::BTreeMap;
    let connection = std::env::var("L400_SQL_AUTHORIZED_TEST_DSN")
        .expect("Explicit existing authorized test connection required");
    let mut session = Session::new(
        LibpqDriver::connect(&connection)
            .expect("Authorized fixture connection failed; no fallback"),
    );
    let source = "**free\ndcl-s N int(5) inz(7);\ndcl-s Price packed(8:2) inz(12.50);\ndcl-s NullFlag int(5);\nexec sql select :N+1 into :N;\nexec sql select NULL::numeric into :Price:NullFlag;\nexec sql select 1 into :N where false;\nexec sql select 1/0 into :N;";
    let p = SqlProgram::precompile(source).unwrap();
    let mut frame = p.host_frame(&BTreeMap::new()).unwrap();
    let plans = p.statements();
    assert_eq!(
        session.run(plans[0], &mut frame).unwrap().state,
        SqlState::SUCCESS
    );
    assert_eq!(frame.text("N").unwrap(), "8");
    session.run(plans[1], &mut frame).unwrap();
    assert_eq!(frame.text("Price").unwrap(), "12.50");
    assert_eq!(frame.text("NullFlag").unwrap(), "-1");
    assert_eq!(
        session.run(plans[2], &mut frame).unwrap().state,
        SqlState::NO_DATA
    );
    let e = session.run(plans[3], &mut frame).unwrap_err();
    assert_eq!(e.state.unwrap().as_str(), "22012");
    assert_eq!(e.origin, Origin::Backend);
    assert_eq!(frame.text("N").unwrap(), "8");
}

/// Prepared for an explicitly authorized synthetic endpoint; not executed by
/// default. Reads only VALUES expressions, never user tables or persistent DDL.
#[cfg(feature = "postgres-libpq")]
#[test]
#[ignore = "requires an explicit existing authorized synthetic PostgreSQL endpoint; no fallback or server setup"]
fn live_explicit_cursor_and_transaction_sequence() {
    use l400_rpg_frontend::sql::SqlProgram;
    use l400_sql_session::{
        Effect, Session, SqlState, Transaction, TransactionState, libpq::LibpqDriver,
    };
    use std::collections::BTreeMap;
    let connection = std::env::var("L400_SQL_AUTHORIZED_TEST_DSN")
        .expect("Explicit existing authorized synthetic test connection required");
    let mut session =
        Session::new(LibpqDriver::connect(&connection).expect("No fallback connection"));
    let p = SqlProgram::precompile("**free\ndcl-s N int(5) inz(7);\ndcl-s Flag int(5);\nexec sql select n::smallint into :N :Flag from (values(1),(2),(NULL)) as synthetic(n) order by n nulls last;\nexec sql select 1/0 into :N;").unwrap();
    let mut frame = p.host_frame(&BTreeMap::new()).unwrap();
    session.transaction(Transaction::Begin).unwrap();
    let cursor = session.open_cursor(p.statements()[0], &frame).unwrap();
    for value in ["1", "2"] {
        session.fetch_next(&cursor, &mut frame).unwrap();
        assert_eq!(frame.text("N").unwrap(), value);
    }
    session.fetch_next(&cursor, &mut frame).unwrap();
    assert_eq!(frame.text("N").unwrap(), "2");
    assert_eq!(frame.text("Flag").unwrap(), "-1");
    assert_eq!(
        session.fetch_next(&cursor, &mut frame).unwrap().state,
        SqlState::NO_DATA
    );
    session.close_cursor(&cursor).unwrap();
    session.transaction(Transaction::Commit).unwrap();
    assert_eq!(session.transaction_state(), TransactionState::Idle);
    session.transaction(Transaction::Begin).unwrap();
    let e = session.run(p.statements()[1], &mut frame).unwrap_err();
    assert_eq!(e.state.unwrap().as_str(), "22012");
    assert_eq!(session.transaction_state(), TransactionState::Failed);
    assert_eq!(
        session.transaction(Transaction::Commit).unwrap_err().effect,
        Effect::NotSent
    );
    session.transaction(Transaction::Rollback).unwrap();
    assert_eq!(session.transaction_state(), TransactionState::Idle);
}
