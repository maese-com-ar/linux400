use super::*;
use l400::service::{PROTOCOL_VERSION, ResultTable};
fn fixture() -> (Inquiry, Response) {
    let row = Inquiry {
        number: 12,
        state: "ANSWERED".into(),
        uid: 1001,
        profile: "SENDER".into(),
        job: "source-job".into(),
        text: "operator question".into(),
        reply: "approved".into(),
        attended: true,
        severity: 80,
    };
    let primary = ResultTable {
        columns: [
            "NUMBER",
            "STATE",
            "FROM_UID",
            "FROM_PROFILE",
            "FROM_JOB",
            "TEXT",
            "REPLY",
            "ATTENDED",
            "SEV",
        ]
        .map(String::from)
        .to_vec(),
        rows: vec![
            vec![
                "12",
                "ANSWERED",
                "1001",
                "SENDER",
                "source-job",
                "operator question",
                "approved",
                "YES",
                "80",
            ]
            .into_iter()
            .map(|s| Some(s.into()))
            .collect(),
        ],
    };
    let secondary = ResultTable {
        columns: COLUMNS.map(String::from).to_vec(),
        rows: [
            ("SEND", "SENDER", "source-job", None),
            ("REPLY", "OPERATOR", "operator-job", None),
            ("ACK", "OPERATOR", "operator-job", Some("1234")),
        ]
        .into_iter()
        .map(|(decision, profile, job, ms)| {
            vec![
                Some("12".into()),
                Some(decision.into()),
                Some("*INQ".into()),
                Some("80".into()),
                Some("1001".into()),
                Some(profile.into()),
                Some(job.into()),
                Some("MSGF_ARGUMENTS".into()),
                Some("a".repeat(32)),
                Some("APP0001".into()),
                ms.map(String::from),
            ]
        })
        .collect(),
    };
    (
        row,
        Response {
            version: PROTOCOL_VERSION,
            code: "CPF0000".into(),
            message: "fixture projection only".into(),
            session: None,
            tables: vec![primary, secondary],
        },
    )
}
#[test]
fn preserves_captured_origin_actors_severity_and_known_time_only() {
    let (row, response) = fixture();
    let (current, lines) = decode(response, &row, &l400::messaging::Selection::default()).unwrap();
    assert_eq!(current, row);
    let text = lines.join("\n");
    for s in [
        "APP0001",
        "operator-job",
        "SEND:",
        "REPLY:",
        "ACK:",
        "message SEV 80",
        "epoch ms): 1234",
    ] {
        assert!(text.contains(s), "{s}");
    }
    let (row, mut response) = fixture();
    response.tables[1].rows[2][10] = None;
    assert!(
        decode(response, &row, &l400::messaging::Selection::default())
            .unwrap()
            .1
            .join("\n")
            .contains("not recorded")
    );
}
#[test]
fn rejects_origin_state_actor_severity_source_or_time_inconsistency() {
    for (table, row, col, value) in [
        (0, 0, 5, "replaced text"),
        (0, 0, 8, "79"),
        (1, 0, 5, "OTHER"),
        (1, 1, 3, "79"),
        (1, 1, 7, "INLINE"),
        (1, 1, 10, "1234"),
        (1, 2, 10, "01234"),
        (1, 2, 5, "bad\nprofile"),
        (1, 0, 9, "BAD"),
    ] {
        let (selected, mut response) = fixture();
        response.tables[table].rows[row][col] = Some(value.into());
        assert!(
            decode(response, &selected, &l400::messaging::Selection::default()).is_err(),
            "{table}/{row}/{col}"
        );
    }
    let (selected, mut response) = fixture();
    response.tables[1].rows.pop();
    assert!(decode(response, &selected, &l400::messaging::Selection::default()).is_err());
    let (selected, response) = fixture();
    let selection = l400::messaging::Selection::parse("*ALL", "*NO", "0").unwrap();
    assert!(decode(response, &selected, &selection).is_err());
}
#[test]
fn f8_reads_once_f5_discards_detail_and_errors_purge_it() {
    use crate::screens::job_test_support::{server, status};
    let (_selected, mut basic) = fixture();
    basic.tables.pop();
    let (_, detail) = fixture();
    let (_, mut refreshed) = fixture();
    refreshed.tables.pop();
    let (_root, session, worker) = server(vec![
        basic,
        refreshed,
        detail,
        status("CPF0001", "read no longer authorized"),
    ]);
    let mut screen = MessageQueue::new(Some("DSPMSG MSGQ(QSYS/FIXMSG)"), session);
    screen.handle_key(KeyEvent::from(KeyCode::Char('5')));
    screen.handle_key(KeyEvent::from(KeyCode::Enter));
    screen.handle_key(KeyEvent::from(KeyCode::F(8)));
    assert!(!screen.decision_lines.is_empty());
    assert!(screen.decision_lines.join("\n").contains("operator-job"));
    screen.handle_key(KeyEvent::from(KeyCode::F(5)));
    assert!(screen.decision_lines.is_empty());
    assert!(screen.rows.is_empty());
    assert!(screen.modal.is_none());
    let requests = worker.join().unwrap();
    assert_eq!(
        requests
            .iter()
            .filter(|r| r.command == "L400DSPMDE")
            .count(),
        1
    );
    assert!(
        requests
            .iter()
            .all(|r| ["DSPMSG", "L400DSPMDE"].contains(&r.command.as_str()))
    );
}
