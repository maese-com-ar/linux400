//! Actual generated RPG body compiled by the existing build script. Storage
//! replies are explicitly scripted; this is native parity, not engine acceptance.
use l400_format_bindings::{Kind, RecordBinding};
use l400_rpg_frontend::{
    Diagnostic, ExecutionLimits,
    io::{
        FileStatus, IoProgram, Operation,
        port::{File, Port, Reply, Request},
    },
};
use std::collections::BTreeMap;
struct Script {
    row: Vec<u8>,
    calls: Vec<Operation>,
    updated: Option<Vec<u8>>,
    status: FileStatus,
}
impl Port for Script {
    fn prepare(&mut self, _: &[File]) -> Result<BTreeMap<String, FileStatus>, Diagnostic> {
        Ok(BTreeMap::from([("ORDERS".into(), self.status)]))
    }
    fn execute(&mut self, q: Request<'_>) -> Result<Reply, Diagnostic> {
        self.calls.push(q.operation);
        match q.operation {
            Operation::Chain => {
                assert_eq!(q.keys, ["A", "2"]);
                self.status.found = true;
                Ok(Reply {
                    status: self.status,
                    record: Some(self.row.clone()),
                })
            }
            Operation::Update => {
                self.updated = Some(q.record.unwrap().to_vec());
                Ok(Reply {
                    status: self.status,
                    record: None,
                })
            }
            _ => panic!("outside the finite native fixture"),
        }
    }
    fn reject_uncertain(&mut self) {
        panic!("valid own fixture")
    }
}
#[test]
fn compiled_rpg_and_interpreter_dispatch_identical_typed_operations_to_borrowed_port() {
    let source = include_str!("../fixtures/record_port.rpgle");
    let p = IoProgram::compile(source).unwrap();
    let native = l400_rpg_native_example::record_port::program(&p).unwrap();
    let layout = RecordBinding::compile(
        Kind::Printer,
        include_str!("../../examples/record_input.dds"),
        "LINE",
    )
    .unwrap();
    let binding = p
        .bind_file("Orders", "Row", &layout, &["DEPT", "ID"])
        .unwrap();
    let bound = p.bind_port(vec![binding]).unwrap();
    let row = layout
        .encode(&BTreeMap::from([
            ("DEPT".into(), "A".into()),
            ("ID".into(), "2".into()),
            ("AMOUNT".into(), "2.50".into()),
        ]))
        .unwrap();
    let mut ports = [
        Script {
            row: row.clone(),
            calls: vec![],
            updated: None,
            status: FileStatus::default(),
        },
        Script {
            row,
            calls: vec![],
            updated: None,
            status: FileStatus::default(),
        },
    ];
    let mut a = bound.host_frame(&BTreeMap::new()).unwrap();
    let mut b = bound.host_frame(&BTreeMap::new()).unwrap();
    bound
        .execute(&mut a, &mut ports[0], ExecutionLimits::default())
        .unwrap();
    bound
        .execute_native(&native, &mut b, &mut ports[1], ExecutionLimits::default())
        .unwrap();
    assert_eq!(a.text("Row.AMOUNT").unwrap(), "3.75");
    assert_eq!(b.text("Row.AMOUNT").unwrap(), "3.75");
    assert_eq!(b.text("Found").unwrap(), "*ON");
    assert_eq!(ports[0].calls, ports[1].calls);
    assert_eq!(ports[0].updated, ports[1].updated);
    assert_eq!(ports[1].calls, [Operation::Chain, Operation::Update]);
    assert_eq!(
        layout.decode(ports[1].updated.as_ref().unwrap()).unwrap()["AMOUNT"],
        "3.75"
    );
}
