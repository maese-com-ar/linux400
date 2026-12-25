use super::*;
pub(crate) struct Fixture {
    pub file: CompiledFile,
    pub plan: ReportPlan,
    pub header: Vec<u8>,
    pub records: Vec<Vec<u8>>,
}
impl Fixture {
    pub fn prepare(&self) -> PreparedReport {
        PreparedReport::prepare(&self.file, &self.plan, Some(&self.header), &self.records).unwrap()
    }
}
pub(crate) fn fixture() -> Fixture {
    let file = CompiledFile::compile(
        FileName::new("ORDAPP", "REPORT").unwrap(),
        Kind::Printer,
        include_str!("../../../examples/order_entry_memory/report.dds"),
    )
    .unwrap();
    let plan = ReportPlan {
        size: PageSize::new(6, 132).unwrap(),
        header: Some("HEADER".into()),
        detail: "DETAIL".into(),
        total: Some("TOTAL".into()),
        sums: vec![
            SumBinding {
                source: "AMOUNT".into(),
                target: "NETSUM".into(),
            },
            SumBinding {
                source: "QTY".into(),
                target: "QTYSUM".into(),
            },
        ],
    };
    let header = file.records()["HEADER"]
        .encode(&[("QUERY".into(), "O'Brien (fixture)".into())].into())
        .unwrap();
    let records = ["9007199254740992.13", "0.07", "-0.10", "0.10"]
        .iter()
        .enumerate()
        .map(|(i, amount)| {
            file.records()["DETAIL"]
                .encode(
                    &[
                        ("ID".into(), format!("ID{i}")),
                        ("NAME".into(), "Synthetic order".into()),
                        ("PRICE".into(), "1.00".into()),
                        ("QTY".into(), (i + 1).to_string()),
                        ("AMOUNT".into(), (*amount).into()),
                    ]
                    .into(),
                )
                .unwrap()
        })
        .collect();
    Fixture {
        file,
        plan,
        header,
        records,
    }
}
pub(super) fn response(report: &PreparedReport) -> Response {
    Response {
        version: crate::service::PROTOCOL_VERSION,
        code: "CPF0000".into(),
        message: "protocol fixture only".into(),
        session: None,
        tables: vec![crate::service::ResultTable {
            columns: [
                "NUMBER",
                "NAME",
                "UID",
                "USER",
                "JOB",
                "SESSION_ID",
                "OUTQ",
                "QUEUE_ID",
                "STATE",
                "BYTES",
                "SHA256",
            ]
            .map(String::from)
            .to_vec(),
            rows: vec![vec![
                Some("7".into()),
                Some("REPORT".into()),
                Some("1001".into()),
                Some("USER".into()),
                None,
                Some("1".repeat(32)),
                Some("QGPL/OUT".into()),
                Some("synthetic-queue".into()),
                Some("Held".into()),
                Some(report.text().len().to_string()),
                Some(crate::spool::digest(report.text().as_bytes())),
            ]],
        }],
    }
}
#[test]
fn real_binding_render_keeps_exact_totals_pages_and_literal_content() {
    let report = fixture().prepare();
    assert_eq!(report.page_count(), 2);
    assert_eq!(report.row_count(), 4);
    assert_eq!(report.totals()["NETSUM"], "9007199254740992.20");
    assert_eq!(report.totals()["QTYSUM"], "10");
    assert_eq!(report.text().matches('\x0c').count(), 1);
    assert!(report.text().contains("O'Brien (fixture)"));
    assert!(!report.attempted());
}
#[test]
fn rejects_wrong_file_header_or_late_record_before_any_submission() {
    let mut input = fixture();
    assert!(PreparedReport::prepare(&input.file, &input.plan, None, &input.records).is_err());
    input.records.last_mut().unwrap().push(0);
    assert!(
        PreparedReport::prepare(
            &input.file,
            &input.plan,
            Some(&input.header),
            &input.records
        )
        .is_err()
    );
    let display = CompiledFile::compile(
        FileName::new("ORDAPP", "DISPLAY").unwrap(),
        Kind::Display,
        include_str!("../../../examples/order_entry_memory/display.dds"),
    )
    .unwrap();
    assert!(PreparedReport::prepare(&display, &input.plan, None, &[]).is_err());
}
#[test]
fn rejects_oversize_report_and_invalid_layout_without_truncation() {
    let mut input = fixture();
    input.records = vec![input.records[1].clone(); 800];
    assert!(
        PreparedReport::prepare(
            &input.file,
            &input.plan,
            Some(&input.header),
            &input.records
        )
        .unwrap_err()
        .to_string()
        .contains("spool bytes")
    );
    let mut input = fixture();
    input.plan.size = PageSize::new(2, 10).unwrap();
    assert!(
        PreparedReport::prepare(
            &input.file,
            &input.plan,
            Some(&input.header),
            &input.records
        )
        .is_err()
    );
}
#[test]
fn invalid_input_sends_nothing_but_uncertain_attempt_is_never_replayed() {
    let mut report = fixture().prepare();
    assert!(
        report
            .submit_with("*LIBL/OUT", "key", "REPORT", |_| panic!("no send"))
            .is_err()
    );
    assert!(!report.attempted());
    let mut calls = 0;
    assert!(
        report
            .submit_with("QGPL/OUT", "key", "REPORT", |_| {
                calls += 1;
                Err(io::Error::other("fixture lost response"))
            })
            .is_err()
    );
    assert_eq!(calls, 1);
    assert!(report.attempted());
    assert!(
        report
            .submit_with("QGPL/OUT", "key", "REPORT", |_| panic!("no retry"))
            .is_err()
    );
}
#[test]
fn receipts_require_exact_payload_destination_and_fresh_admission_shape() {
    for (column, value) in [
        (0, "0"),
        (1, "OTHER"),
        (2, "01001"),
        (5, "invalid"),
        (6, "QGPL/OTHER"),
        (8, "Delivered"),
        (9, "0"),
        (10, "wrong-digest"),
    ] {
        let mut report = fixture().prepare();
        let mut receipt = response(&report);
        receipt.tables[0].rows[0][column] = Some(value.into());
        assert!(
            report
                .submit_with("QGPL/OUT", "key", "REPORT", |_| Ok(receipt))
                .is_err()
        );
        assert!(report.attempted());
    }
    let mut report = fixture().prepare();
    let receipt = response(&report);
    let accepted = report
        .submit_with("QGPL/OUT", "key", "REPORT", |args| {
            let fields = crate::cl::parse_fields(&args.join(" ")).unwrap();
            assert_eq!(fields["KEY"], "key");
            assert!(fields["TEXT"].contains("O'Brien (fixture)"));
            Ok(receipt)
        })
        .unwrap();
    assert_eq!(accepted.number, 7);
    assert_eq!(accepted.state, State::Held);
}
#[test]
fn public_submit_uses_caller_owned_runtime_session_and_one_structured_command() {
    use std::os::unix::net::UnixListener;
    let root = tempfile::tempdir().unwrap();
    let socket = root.path().join("private-fixture.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let mut report = fixture().prepare();
    let receipt = response(&report);
    let expected = report.text().to_string();
    let worker = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let request: crate::service::Request = crate::service::read_frame(&mut stream).unwrap();
        assert_eq!(request.command, "L400SPOOL");
        assert!(request.structured);
        let fields = crate::cl::parse_fields(&request.arguments.join(" ")).unwrap();
        assert_eq!(fields["TEXT"], expected);
        crate::service::write_frame(&mut stream, &receipt).unwrap();
    });
    let mut session = RuntimeSession::new(socket);
    assert_eq!(
        report
            .submit(&mut session, "QGPL/OUT", "key", "REPORT")
            .unwrap()
            .number,
        7
    );
    worker.join().unwrap();
}
