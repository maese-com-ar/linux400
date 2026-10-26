use super::*;
use l400_format_bindings::{Kind, RecordBinding};
fn program(body: &str) -> (SqlProgram, Vec<FileBinding>) {
    let p=SqlProgram::precompile_with_records(&format!("**free\ndcl-f Orders keyed usage(*input:*update);dcl-ds Row qualified;DEPT char(1);ID packed(5:0);AMOUNT packed(8:2);end-ds;dcl-s N packed(2:0);{body}")).unwrap();
    let dds = include_str!("../../../../examples/record_input.dds");
    let b = RecordBinding::compile(Kind::Printer, dds, "LINE").unwrap();
    let f = p.bind_file("Orders", "Row", &b, &["DEPT", "ID"]).unwrap();
    (p, vec![f])
}
struct Protocol {
    calls: Vec<&'static str>,
    fail: bool,
    row: Vec<u8>,
    updated: Option<Vec<u8>>,
}
impl Port for Protocol {
    fn prepare(&mut self, _: &[File]) -> Result<BTreeMap<String, FileStatus>, Diagnostic> {
        self.calls.push("prepare");
        Ok(BTreeMap::from([("ORDERS".into(), FileStatus::default())]))
    }
    fn execute(&mut self, q: Request<'_>) -> Result<Reply, Diagnostic> {
        match q.operation {
            Operation::Read => {
                self.calls.push("read");
                Ok(Reply {
                    status: FileStatus::default(),
                    record: Some(self.row.clone()),
                })
            }
            Operation::Update => {
                self.calls.push("update");
                self.updated = q.record.map(Vec::from);
                Ok(Reply {
                    status: FileStatus::default(),
                    record: None,
                })
            }
            _ => unreachable!(),
        }
    }
    fn reject_uncertain(&mut self) {
        self.calls.push("uncertain");
    }
}
impl SqlPort for Protocol {
    fn sql(&mut self, _: &SqlInstruction, f: &mut HostFrame) -> Result<(), Diagnostic> {
        self.calls.push("sql");
        if self.fail {
            return Err(fail(Span::START, "synthetic SQLSTATE08007; no replay"));
        }
        f.set("N", "1")
    }
}
fn port(files: &[File]) -> Protocol {
    let binding = files[0].binding().record().binding();
    Protocol {
        calls: vec![],
        fail: false,
        row: binding
            .encode(&BTreeMap::from([
                ("DEPT".into(), "A".into()),
                ("ID".into(), "1".into()),
                ("AMOUNT".into(), "2.50".into()),
            ]))
            .unwrap(),
        updated: None,
    }
}
#[test]
fn borrowed_sql_and_records_follow_one_body_and_keep_completed_prefix_on_error() {
    let (p, f) =
        program("read Orders Row;exec sql select 1 into :N;Row.AMOUNT+=N;update Orders Row;");
    let bound = p.bind_record_port(f).unwrap();
    for error in [false, true] {
        let mut protocol = port(bound.files());
        protocol.fail = error;
        let mut frame = bound.host_frame(&BTreeMap::new()).unwrap();
        let result = bound.execute(&mut frame, &mut protocol, crate::ExecutionLimits::default());
        assert_eq!(result.is_err(), error);
        assert_eq!(
            protocol.calls,
            if error {
                vec!["prepare", "read", "sql"]
            } else {
                vec!["prepare", "read", "sql", "update"]
            }
        );
        assert_eq!(
            frame.text("Row.AMOUNT").unwrap(),
            if error { "2.50" } else { "3.50" }
        );
        assert_eq!(protocol.updated.is_some(), !error);
    }
}
#[test]
fn shared_sql_cursor_metadata_binds_without_dispatch_even_in_unreached_code() {
    let (p, f) = program("if *off;exec sql declare c cursor for select 1;endif;");
    assert!(p.bind_record_port(f).is_ok());
}
#[test]
fn wrong_frame_fails_before_port_prepare() {
    let (p, f) = program("read Orders Row;exec sql select 1 into :N;");
    let b = p.bind_record_port(f).unwrap();
    let mut port = port(b.files());
    let foreign =
        SqlProgram::precompile("**free\ndcl-s X int(5);exec sql select 1 into :X;").unwrap();
    let mut frame = foreign.host_frame(&BTreeMap::new()).unwrap();
    assert!(
        b.execute(&mut frame, &mut port, crate::ExecutionLimits::default())
            .is_err()
    );
    assert!(port.calls.is_empty());
}
#[test]
fn old_native_sql_context_contract_is_rejected_before_entry() {
    let (p, _) = program("read Orders Row;exec sql commit;");
    let old = p
        .native_contract()
        .replacen("RPG-FREE1-NATIVE-SQL-2", "RPG-FREE1-NATIVE-SQL-1", 1);
    assert!(
        crate::native::NativeSqlProgram::new(&p, &old, |_, _| panic!("stale entry must never run"))
            .is_err()
    );
}
