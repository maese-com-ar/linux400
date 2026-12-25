//! Cross typed/raw ownership at explicit transaction boundaries; no SQL engine.
use super::*;
use l400_rpg_frontend::sql::Mode;

fn raw_query() -> Request<'static> {
    Request {
        query: "select n from synthetic",
        parameters: &[],
        mode: Mode::CursorSelect,
        expected_columns: 1,
        limits: Limits::default(),
    }
}

#[test]
fn explicit_commit_and_rollback_invalidate_both_cursor_kinds_without_revival() {
    for end in [Transaction::Commit, Transaction::Rollback] {
        let p = program();
        let mut frame = p.host_frame(&BTreeMap::new()).unwrap();
        let (mut session, trace) = fixture(
            Active,
            vec![
                ok("open", Active),
                ok("open", Active),
                ok(
                    if end == Transaction::Commit {
                        "Commit"
                    } else {
                        "Rollback"
                    },
                    Idle,
                ),
                ok("Begin", Active),
                ok("open", Active),
            ],
        );
        let typed = session.open_cursor(p.statements()[0], &frame).unwrap();
        let raw = session.open_raw(raw_query()).unwrap();
        let raw_alias = raw.clone();
        session.transaction(end).unwrap();
        assert!(!session.owns_cursor(&typed));
        assert!(!session.owns_cursor(&raw_alias));
        session.transaction(Transaction::Begin).unwrap();
        let before = trace.borrow().events.len();
        for error in [
            session.fetch_next(&typed, &mut frame).unwrap_err(),
            session
                .fetch_raw(&raw_alias, 1, Limits::default())
                .unwrap_err(),
            session.close_cursor(&typed).unwrap_err(),
            session.close_raw(&raw).unwrap_err(),
        ] {
            assert_eq!(
                (error.state, error.effect),
                (Some(SqlState::CURSOR), Effect::NotSent)
            );
        }
        assert_eq!(frame.text("N").unwrap(), "7");
        assert_eq!(trace.borrow().events.len(), before);
        let next = session.open_raw(raw_query()).unwrap();
        assert!(session.owns_cursor(&next));
        assert_eq!(
            trace.borrow().events.last().unwrap().op,
            "open:l400_sql_cursor_3"
        );
        assert!(trace.borrow().steps.is_empty());
        drop((session, next, raw, raw_alias, typed));
        assert_eq!(
            trace.borrow().events.len(),
            before + 1,
            "Drop sends no CLOSE or transaction command"
        );
    }
}

#[test]
fn server_sqlstate_blocks_both_cursor_paths_until_one_explicit_rollback() {
    let p = program();
    let mut frame = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut session, trace) = fixture(
        Active,
        vec![
            ok("open", Active),
            ok("open", Active),
            Step(
                "execute",
                Failed,
                Err(error("23505", Effect::ServerReported)),
            ),
            ok("Rollback", Idle),
            ok("Begin", Active),
        ],
    );
    let typed = session.open_cursor(p.statements()[0], &frame).unwrap();
    let raw = session.open_raw(raw_query()).unwrap();
    let failure = session
        .execute_raw(Request {
            query: "update synthetic set n=1",
            parameters: &[],
            mode: Mode::Update,
            expected_columns: 0,
            limits: Limits::default(),
        })
        .unwrap_err();
    assert_eq!(
        (failure.state, failure.origin, failure.effect),
        (
            Some(SqlState::parse("23505").unwrap()),
            Origin::Backend,
            Effect::ServerReported
        )
    );
    assert_eq!(session.transaction_state(), Failed);
    assert!(session.is_usable());
    assert!(session.owns_cursor(&typed) && session.owns_cursor(&raw));
    for failure in [
        session.fetch_next(&typed, &mut frame).unwrap_err(),
        session.fetch_raw(&raw, 1, Limits::default()).unwrap_err(),
        session.transaction(Transaction::Commit).unwrap_err(),
    ] {
        assert_eq!(
            (failure.state, failure.effect),
            (Some(SqlState::FAILED_TRANSACTION), Effect::NotSent)
        );
    }
    assert_eq!(
        trace.borrow().events.len(),
        3,
        "No automatic end, fetch or replay"
    );
    assert_eq!(frame.text("N").unwrap(), "7");
    session.transaction(Transaction::Rollback).unwrap();
    assert!(!session.owns_cursor(&typed) && !session.owns_cursor(&raw));
    session.transaction(Transaction::Begin).unwrap();
    assert_eq!(
        session
            .fetch_raw(&raw, 1, Limits::default())
            .unwrap_err()
            .state,
        Some(SqlState::CURSOR)
    );
    assert_eq!(
        session.fetch_next(&typed, &mut frame).unwrap_err().state,
        Some(SqlState::CURSOR)
    );
    assert_eq!(trace.borrow().events.len(), 5);
    assert!(trace.borrow().steps.is_empty());
}

#[test]
fn uncertain_commit_quarantines_typed_raw_aliases_and_preserves_sqlstate() {
    let p = program();
    let mut frame = p.host_frame(&BTreeMap::new()).unwrap();
    let (mut session, trace) = fixture(
        Active,
        vec![
            ok("open", Active),
            ok("open", Active),
            Step("Commit", Unknown, Err(error("08006", Effect::Unknown))),
        ],
    );
    let typed = session.open_cursor(p.statements()[0], &frame).unwrap();
    let raw = session.open_raw(raw_query()).unwrap();
    let failure = session.transaction(Transaction::Commit).unwrap_err();
    assert_eq!(
        (failure.state, failure.effect),
        (Some(SqlState::CONNECTION), Effect::Unknown)
    );
    assert!(!session.is_usable());
    assert_eq!(session.transaction_state(), Unknown);
    assert!(!session.owns_cursor(&typed) && !session.owns_cursor(&raw));
    for operation in [
        Transaction::Commit,
        Transaction::Rollback,
        Transaction::Begin,
    ] {
        assert_eq!(
            session.transaction(operation).unwrap_err().effect,
            Effect::NotSent
        );
    }
    for failure in [
        session.fetch_next(&typed, &mut frame).unwrap_err(),
        session.fetch_raw(&raw, 1, Limits::default()).unwrap_err(),
        session.close_cursor(&typed).unwrap_err(),
        session.close_raw(&raw).unwrap_err(),
    ] {
        assert_eq!(
            (failure.state, failure.effect),
            (Some(SqlState::CLOSED), Effect::NotSent)
        );
    }
    assert_eq!(frame.text("N").unwrap(), "7");
    drop((session, typed, raw));
    assert_eq!(
        trace.borrow().events.len(),
        3,
        "Uncertain COMMIT never dispatches cleanup or retry"
    );
    assert!(trace.borrow().steps.is_empty());
}
