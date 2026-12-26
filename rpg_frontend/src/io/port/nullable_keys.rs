use super::*;
use crate::record_program::{Build, Config};

fn source(body: &str) -> String {
    let original =
        include_str!("../../../../source_tools/tests/record_programs/null_key_adjust.rpgle");
    original
        .split("Account.DEPT=Group;")
        .next()
        .unwrap()
        .to_string()
        + body
}
fn bound(source: &str) -> Result<RecordProgram, Diagnostic> {
    let mut c = Config::decode(include_bytes!(
        "../../../../source_tools/tests/record_programs/null_key_adjust.json"
    ))
    .unwrap();
    c.sql = false;
    let b = Build::compile(source, &c)?;
    b.io_metadata()?
        .bind_port(b.files().iter().map(|f| f.binding().clone()).collect())
}
#[derive(Default)]
struct Capture(Vec<Vec<Option<String>>>);
impl Port for Capture {
    fn prepare(&mut self, files: &[File]) -> Result<BTreeMap<String, FileStatus>, Diagnostic> {
        Ok(files
            .iter()
            .map(|f| (f.binding().file().to_string(), FileStatus::default()))
            .collect())
    }
    fn execute(&mut self, _: Request<'_>) -> Result<Reply, Diagnostic> {
        panic!("nullable key request must not lose its explicit capability")
    }
    fn execute_nullable_keys(
        &mut self,
        q: NullableKeyRequest<'_>,
    ) -> Result<NullableReply, Diagnostic> {
        self.0.push(
            q.request
                .keys
                .iter()
                .enumerate()
                .map(|(n, v)| {
                    if q.key_nulls.contains(&n) {
                        None
                    } else {
                        Some(v.clone())
                    }
                })
                .collect(),
        );
        Ok(NullableReply {
            reply: Reply {
                status: FileStatus::default(),
                record: None,
            },
            nulls: BTreeSet::new(),
        })
    }
    fn reject_uncertain(&mut self) {
        panic!("local input failure must not poison caller")
    }
}
#[test]
fn nullable_operand_and_nonnullable_literal_do_not_share_an_inferred_null_flag() {
    let p = bound(&source(
        "Account.DEPT='Z';Account.DEPT_NULL=-1;setll Account.DEPT Balances;setll 'A' Balances;",
    ))
    .unwrap();
    let mut frame = p.host_frame(&BTreeMap::new()).unwrap();
    let mut port = Capture::default();
    p.execute(&mut frame, &mut port, crate::ExecutionLimits::default())
        .unwrap();
    assert_eq!(port.0, [vec![None], vec![Some("A".into())]]);
    assert_eq!(frame.text("Account.DEPT").unwrap(), "Z");
    assert_eq!(frame.text("Account.DEPT_NULL").unwrap(), "-1");
}
#[test]
fn invalid_flags_and_nullable_arithmetic_never_dispatch_or_change_results() {
    for flag in ["1", "-2"] {
        let p = bound(&source(&format!(
            "Account.DEPT_NULL={flag};Next=17.25;setll Account.DEPT Balances;Next=99;"
        )))
        .unwrap();
        let mut f = p.host_frame(&BTreeMap::new()).unwrap();
        let mut port = Capture::default();
        let e = p
            .execute(&mut f, &mut port, crate::ExecutionLimits::default())
            .unwrap_err();
        assert!(e.message.contains("-1 or0"));
        assert!(port.0.is_empty());
        assert_eq!(f.text("Next").unwrap(), "17.25");
    }
    let e = bound(&source("chain ('A':Account.ID+0) Balances Account;"))
        .err()
        .unwrap();
    assert!(e.message.contains("bare mapped DS"));
    let e=bound(&source("chain (Account.DEPT:Change()) Balances Account;dcl-proc Change;dcl-pi *n packed(5:0);end-pi;Account.DEPT_NULL=0;return 1;end-proc;")).err().unwrap();
    assert!(e.message.contains("cannot mix procedure calls"));
}
#[test]
fn local_record_requires_its_own_indicator_and_legacy_port_fails_closed() {
    let bad = source(
        "P();dcl-proc P;dcl-ds LocalRow qualified;DEPT char(1);ID packed(5:0);AMOUNT packed(18:2);end-ds;setll LocalRow.DEPT Balances;read Balances LocalRow;end-proc;",
    );
    let error = bound(&bad).err().unwrap();
    assert!(error.message.contains("DS fields/types"), "{error:?}");
    struct Legacy;
    impl Port for Legacy {
        fn prepare(&mut self, files: &[File]) -> Result<BTreeMap<String, FileStatus>, Diagnostic> {
            Ok(files
                .iter()
                .map(|f| (f.binding().file().to_string(), FileStatus::default()))
                .collect())
        }
        fn execute(&mut self, _: Request<'_>) -> Result<Reply, Diagnostic> {
            panic!("legacy dispatch must not run")
        }
        fn reject_uncertain(&mut self) {
            panic!("missing capability is local")
        }
    }
    let p = bound(&source("Account.DEPT_NULL=-1;setll Account.DEPT Balances;")).unwrap();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    assert!(
        p.execute(&mut f, &mut Legacy, crate::ExecutionLimits::default())
            .unwrap_err()
            .message
            .contains("nullable key support")
    );
}
#[test]
fn null_key_does_not_convert_stale_numeric_data_or_enter_a_nonnullable_column() {
    let mut c = Config::decode(include_bytes!(
        "../../../../source_tools/tests/record_programs/null_key_adjust.json"
    ))
    .unwrap();
    c.sql = false;
    c.files[0]
        .nulls
        .insert("AMOUNT".into(), "AMOUNT_NULL".into());
    let text=source("Account.AMOUNT=9007199254740992.03;Account.AMOUNT_NULL=-1;setll ('A':Account.AMOUNT) Balances;").replace(" ID_NULL int(5);"," ID_NULL int(5);AMOUNT_NULL int(5);");
    let b = Build::compile(&text, &c).unwrap();
    let p = b
        .io_metadata()
        .unwrap()
        .bind_port(b.files().iter().map(|f| f.binding().clone()).collect())
        .unwrap();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let mut port = Capture::default();
    p.execute(&mut f, &mut port, crate::ExecutionLimits::default())
        .unwrap();
    assert_eq!(port.0, [vec![Some("A".into()), None]]);
    assert_eq!(f.text("Account.AMOUNT").unwrap(), "9007199254740992.03");
    let b = Build::compile(
        &text.replace("Account.AMOUNT_NULL=-1", "Account.AMOUNT_NULL=0"),
        &c,
    )
    .unwrap();
    let p = b
        .io_metadata()
        .unwrap()
        .bind_port(b.files().iter().map(|f| f.binding().clone()).collect())
        .unwrap();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let mut port = Capture::default();
    assert!(
        p.execute(&mut f, &mut port, crate::ExecutionLimits::default())
            .is_err()
    );
    assert!(port.0.is_empty());
    c.files[0].keys = vec!["AMOUNT".into()];
    let b = Build::compile(
        &source("Account.ID_NULL=-1;setll Account.ID Balances;"),
        &Config {
            files: vec![crate::record_program::FileConfig {
                nulls: BTreeMap::from([
                    ("DEPT".into(), "DEPT_NULL".into()),
                    ("ID".into(), "ID_NULL".into()),
                ]),
                ..c.files[0].clone()
            }],
            ..c
        },
    )
    .unwrap();
    let p = b
        .io_metadata()
        .unwrap()
        .bind_port(b.files().iter().map(|f| f.binding().clone()).collect())
        .unwrap();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let mut port = Capture::default();
    assert!(
        p.execute(&mut f, &mut port, crate::ExecutionLimits::default())
            .unwrap_err()
            .message
            .contains("not declared nullable")
    );
    assert!(port.0.is_empty());
}
