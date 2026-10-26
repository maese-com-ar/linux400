use super::*;
use l400_format_bindings::{Kind, RecordBinding};
use std::collections::VecDeque;
fn program(body: &str) -> RecordProgram {
    let p=IoProgram::compile(&format!("**free\ndcl-f Orders keyed usage(*input:*update:*output:*delete);dcl-ds Row qualified;DEPT char(1);ID packed(5:0);AMOUNT packed(8:2);end-ds;dcl-s Seen ind;{body}")).unwrap();
    let b = RecordBinding::compile(
        Kind::Printer,
        include_str!("../../../examples/record_input.dds"),
        "LINE",
    )
    .unwrap();
    let f = p.bind_file("Orders", "Row", &b, &["DEPT", "ID"]).unwrap();
    p.bind_port(vec![f]).unwrap()
}
struct Script {
    replies: VecDeque<Reply>,
    calls: Vec<(Operation, Vec<String>, Option<Vec<u8>>)>,
    rejects: usize,
    bad_prepare: bool,
}
impl Port for Script {
    fn prepare(&mut self, _: &[File]) -> Result<BTreeMap<String, FileStatus>, Diagnostic> {
        Ok(if self.bad_prepare {
            BTreeMap::new()
        } else {
            BTreeMap::from([("ORDERS".into(), FileStatus::default())])
        })
    }
    fn execute(&mut self, q: Request<'_>) -> Result<Reply, Diagnostic> {
        self.calls
            .push((q.operation, q.keys.to_vec(), q.record.map(<[u8]>::to_vec)));
        Ok(self.replies.pop_front().expect("finite script"))
    }
    fn reject_uncertain(&mut self) {
        self.rejects += 1;
    }
}
fn script(replies: Vec<Reply>) -> Script {
    Script {
        replies: replies.into(),
        calls: vec![],
        rejects: 0,
        bad_prepare: false,
    }
}
fn record(p: &RecordProgram, n: &str) -> Vec<u8> {
    p.files()[0]
        .binding()
        .record()
        .binding()
        .encode(&BTreeMap::from([
            ("DEPT".into(), "A".into()),
            ("ID".into(), "2".into()),
            ("AMOUNT".into(), n.into()),
        ]))
        .unwrap()
}
#[test]
fn actual_body_reads_and_updates_exact_values() {
    let p = program(
        "chain ('A':2) Orders Row;if %found(Orders);Row.AMOUNT+=1.25;update Orders Row;endif;Seen=%found(Orders);",
    );
    let mut port = script(vec![
        Reply {
            status: FileStatus {
                found: true,
                ..Default::default()
            },
            record: Some(record(&p, "2.50")),
        },
        Reply {
            status: FileStatus {
                found: true,
                ..Default::default()
            },
            record: None,
        },
    ]);
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    p.execute(&mut f, &mut port, crate::ExecutionLimits::default())
        .unwrap();
    assert_eq!(f.text("Row.AMOUNT").unwrap(), "3.75");
    assert_eq!(f.text("Seen").unwrap(), "*ON");
    assert_eq!(port.calls[0].0, Operation::Chain);
    assert_eq!(port.calls[0].1, ["A", "2"]);
    assert_eq!(port.calls[1].0, Operation::Update);
    assert_eq!(port.calls[1].2.as_ref().unwrap(), &record(&p, "3.75"));
    assert_eq!(port.rejects, 0);
}
#[test]
fn malformed_row_keeps_the_entire_old_ds_and_rejects_uncertainty() {
    let p = program("Row.AMOUNT=8.25;chain ('A':2) Orders Row;");
    let mut port = script(vec![Reply {
        status: FileStatus {
            found: true,
            ..Default::default()
        },
        record: Some(vec![0; 12]),
    }]);
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    assert!(
        p.execute(&mut f, &mut port, crate::ExecutionLimits::default())
            .is_err()
    );
    assert_eq!(f.text("Row.AMOUNT").unwrap(), "8.25");
    assert_eq!(port.rejects, 1);
    assert_eq!(port.calls.len(), 1);
}
#[test]
fn not_found_preserves_the_old_buffer() {
    let p = program("Row.AMOUNT=8.25;chain ('A':2) Orders Row;Seen=%found(Orders);");
    let mut port = script(vec![Reply {
        status: FileStatus::default(),
        record: None,
    }]);
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    p.execute(&mut f, &mut port, crate::ExecutionLimits::default())
        .unwrap();
    assert_eq!(f.text("Row.AMOUNT").unwrap(), "8.25");
    assert_eq!(f.text("Seen").unwrap(), "*OFF");
}
#[test]
fn mismatched_file_set_fails_before_any_assignment_or_io() {
    let p = program("Row.AMOUNT=8.25;read Orders Row;");
    let mut port = script(vec![]);
    port.bad_prepare = true;
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    assert!(
        p.execute(&mut f, &mut port, crate::ExecutionLimits::default())
            .is_err()
    );
    assert_eq!(f.text("Row.AMOUNT").unwrap(), "0.00");
    assert!(port.calls.is_empty());
    assert_eq!(port.rejects, 1);
}
#[test]
fn setll_is_rejected_without_a_consuming_probe() {
    let p=IoProgram::compile("**free\ndcl-f Orders keyed usage(*input);dcl-ds Row qualified;DEPT char(1);ID packed(5:0);AMOUNT packed(8:2);end-ds;setll ('A':2) Orders;").unwrap();
    let b = RecordBinding::compile(
        Kind::Printer,
        include_str!("../../../examples/record_input.dds"),
        "LINE",
    )
    .unwrap();
    let f = p.bind_file("Orders", "Row", &b, &["DEPT", "ID"]).unwrap();
    assert!(
        p.bind_port(vec![f])
            .err()
            .unwrap()
            .message
            .contains("SETLL")
    );
}

#[test]
fn old_native_io_context_contract_is_rejected_before_entry() {
    fn unused(
        _: &mut crate::native::IoContext<'_>,
        _: crate::ExecutionLimits,
    ) -> Result<(), Diagnostic> {
        panic!("stale entry must not run")
    }
    let p=IoProgram::compile("**free\ndcl-f Orders usage(*input);dcl-ds Row qualified;DEPT char(1);ID packed(5:0);AMOUNT packed(8:2);end-ds;read Orders Row;").unwrap();
    let old = p
        .native_contract()
        .replacen("NATIVE-IO-2", "NATIVE-IO-1", 1);
    assert!(crate::native::NativeIoProgram::new(&p, &old, unused).is_err());
}
