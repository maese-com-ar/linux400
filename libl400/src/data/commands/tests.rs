//! Shared frontend tests with explicit operation fixtures, never a SQL engine.
use super::*;
use crate::data::{Error, FileDefinition};
use crate::service::ResultTable;
use std::cell::RefCell;

#[derive(Default)]
struct Fixture {
    calls: RefCell<Vec<String>>,
    writes: Vec<(i64, String, Values, Option<i64>)>,
    reads: Vec<(String, bool)>,
    fail_commit: bool,
    fail_lookup: bool,
}
fn file() -> FileDefinition {
    FileDefinition {
        id: 17,
        library: "QGPL".into(),
        name: "ORDERS".into(),
        fields: vec![
            Field {
                name: "AMOUNT".into(),
                kind: FieldType::Decimal {
                    precision: 63,
                    scale: 2,
                },
                nullable: false,
            },
            Field {
                name: "EMPTY".into(),
                kind: FieldType::Char(10),
                nullable: false,
            },
            Field {
                name: "N".into(),
                kind: FieldType::Char(10),
                nullable: true,
            },
        ],
        keys: vec!["AMOUNT".into()],
        descending: vec![],
        base_id: None,
        owner_uid: 10,
        dds_source: None,
    }
}
fn unused<T>() -> Result<T> {
    Err(Error::Invalid(
        "operation not implemented by frontend fixture".into(),
    ))
}
impl CatalogLookup for Fixture {
    fn contains_file(&self, library: &str, name: &str) -> Result<bool> {
        self.calls
            .borrow_mut()
            .push(format!("contains:{library}/{name}"));
        if self.fail_lookup {
            return Err(std::io::Error::other("catalog unavailable").into());
        }
        Ok(library == "QGPL" && name == "ORDERS")
    }
}
impl Operations for Fixture {
    fn execute_overrides(&mut self, command: &str, raw: &str) -> Result<CommandOutput> {
        self.calls
            .borrow_mut()
            .push(format!("override:{command}:{raw}"));
        Ok("override fixture".to_string().into())
    }
    fn execute_record(&mut self, raw: &str) -> Result<CommandOutput> {
        self.calls.borrow_mut().push(format!("cursor:{raw}"));
        Ok("cursor fixture".to_string().into())
    }
    fn sql(&mut self, raw: &str, library: &str) -> Result<CommandOutput> {
        self.calls.borrow_mut().push(format!("sql:{library}:{raw}"));
        Ok("sql fixture".to_string().into())
    }
    fn begin(&mut self) -> Result<()> {
        self.calls.borrow_mut().push("begin".into());
        Ok(())
    }
    fn commit(&mut self) -> Result<()> {
        self.calls.borrow_mut().push("commit".into());
        if self.fail_commit {
            Err(Error::Invalid("fixture commit rejected".into()))
        } else {
            Ok(())
        }
    }
    fn rollback(&mut self) -> Result<()> {
        self.calls.borrow_mut().push("rollback".into());
        Ok(())
    }
    fn lookup(&self, library: &str, name: &str) -> Result<FileDefinition> {
        self.calls
            .borrow_mut()
            .push(format!("lookup:{library}/{name}"));
        Ok(file())
    }
    fn display_authorities(&self, _file: &FileDefinition) -> Result<ResultTable> {
        unused()
    }
    fn check_user_authority(
        &self,
        _file: &FileDefinition,
        _user: &str,
        _required: i16,
    ) -> Result<()> {
        unused()
    }
    fn change_authority(
        &self,
        _file: &FileDefinition,
        _user: Option<&str>,
        _group: Option<&str>,
        _value: Option<i16>,
    ) -> Result<()> {
        unused()
    }
    fn create_pf(
        &mut self,
        _library: &str,
        _name: &str,
        _fields: Vec<Field>,
        _keys: Vec<String>,
        _unique: bool,
    ) -> Result<()> {
        unused()
    }
    fn create_pf_source(
        &mut self,
        _library: &str,
        _name: &str,
        _fields: Vec<Field>,
        _keys: Vec<String>,
        _unique: bool,
        _source: Option<&str>,
    ) -> Result<()> {
        unused()
    }
    fn create_lf(
        &mut self,
        _library: &str,
        _name: &str,
        _base: &FileDefinition,
        _keys: Vec<String>,
    ) -> Result<()> {
        unused()
    }
    fn create_lf_source(
        &mut self,
        _library: &str,
        _name: &str,
        _base: &FileDefinition,
        _keys: Vec<String>,
        _source: Option<&str>,
    ) -> Result<()> {
        unused()
    }
    fn journal_receivers(
        &mut self,
        _file: &FileDefinition,
        _fields: &BTreeMap<String, String>,
    ) -> Result<CommandOutput> {
        unused()
    }
    fn journal_entries(
        &mut self,
        _file: &FileDefinition,
        _fields: &BTreeMap<String, String>,
    ) -> Result<CommandOutput> {
        unused()
    }
    fn describe_file(
        &mut self,
        _file: &FileDefinition,
        _fields: &BTreeMap<String, String>,
    ) -> Result<CommandOutput> {
        unused()
    }
    fn database_relations(
        &self,
        _file: &FileDefinition,
        _fields: &BTreeMap<String, String>,
    ) -> Result<CommandOutput> {
        unused()
    }
    fn field_information(&self, _file: &FileDefinition) -> Result<ResultTable> {
        unused()
    }
    fn add_member(&mut self, _file: &FileDefinition, member: &str) -> Result<()> {
        self.calls.borrow_mut().push(format!("add:{member}"));
        Ok(())
    }
    fn clear_member(&mut self, _file: &FileDefinition, member: &str) -> Result<u64> {
        self.calls.borrow_mut().push(format!("clear:{member}"));
        Ok(7)
    }
    fn read_records(
        &mut self,
        _file: &FileDefinition,
        member: &str,
        lock: bool,
    ) -> Result<ResultTable> {
        self.reads.push((member.into(), lock));
        Ok(ResultTable {
            columns: vec!["AMOUNT".into(), "OPTIONAL".into()],
            rows: vec![vec![Some("9007199254740992.13".into()), None]],
        })
    }
    fn write_record(
        &mut self,
        file: &FileDefinition,
        member: &str,
        values: &Values,
        rrn: Option<i64>,
    ) -> Result<i64> {
        self.writes
            .push((file.id, member.into(), values.clone(), rrn));
        Ok(9007199254740993)
    }
}

#[test]
fn explicit_transactions_keep_order_and_reject_parameters_before_backend() {
    let mut f = Fixture::default();
    for command in ["STRCMTCTL", "COMMIT", "ROLLBACK"] {
        execute(&mut f, command, "", "QGPL").unwrap();
    }
    assert_eq!(*f.calls.borrow(), ["begin", "commit", "rollback"]);
    let before = f.calls.borrow().clone();
    assert!(execute(&mut f, "COMMIT", "EXTRA(*YES)", "QGPL").is_err());
    assert_eq!(*f.calls.borrow(), before);
}
#[test]
fn failed_commit_is_reported_without_implicit_rollback_or_replay() {
    let mut f = Fixture {
        fail_commit: true,
        ..Fixture::default()
    };
    assert_eq!(
        execute(&mut f, "COMMIT", "", "QGPL")
            .err()
            .unwrap()
            .detail(),
        "fixture commit rejected"
    );
    assert_eq!(*f.calls.borrow(), ["commit"]);
}
#[test]
fn write_keeps_exact_text_null_empty_member_and_rrn_after_name_normalization() {
    let mut f = Fixture::default();
    let out=execute(&mut f,"WRTPFM",r#"FILE(QGPL/ORDERS) VALUES({"amount":"9007199254740992.13","EMPTY":"","N":null}) RRN(9007199254740993)"#,"QGPL").unwrap();
    assert_eq!(out.message, "Record written: RRN(9007199254740993)");
    assert_eq!(f.writes.len(), 1);
    let (id, member, values, rrn) = &f.writes[0];
    assert_eq!(
        (*id, member.as_str(), *rrn),
        (17, FIRST_MEMBER, Some(9007199254740993))
    );
    assert_eq!(values["AMOUNT"].as_deref(), Some("9007199254740992.13"));
    assert_eq!(values["EMPTY"].as_deref(), Some(""));
    assert_eq!(values["N"], None);
}
#[test]
fn invalid_record_inputs_never_reach_write_hook() {
    let mut f = Fixture::default();
    for raw in [
        r#"FILE(QGPL/ORDERS) VALUES({"a":"x","A":"y"})"#,
        r#"FILE(QGPL/ORDERS) VALUES({"A":"x"}) KEY(x)"#,
        r#"FILE(QGPL/ORDERS) VALUES({"A":"x"}) RRN(invalid)"#,
        r#"FILE(QGPL/ORDERS) VALUES(not-json)"#,
    ] {
        assert!(execute(&mut f, "WRTPFM", raw, "QGPL").is_err());
    }
    assert!(f.writes.is_empty());
    assert_eq!(f.calls.borrow().len(), 4); // Existing lookup order, no write effect.
}

#[test]
fn record_input_rejects_exact_encoded_and_normalized_duplicates_before_copy() {
    for source in [
        r#"{"A":"first","A":null}"#,
        r#"{"A":null,"\u0041":"second"}"#,
        r#"{" A ":null,"a":null}"#,
        r#"{"ID":"1"} {"ID":"2"}"#,
        r#"{"N":1}"#,
        "{}",
    ] {
        assert!(record_values(source).is_err(), "{source}");
    }
    assert_eq!(
        record_values(r#"{" key ":"a","data":null}"#).unwrap()["KEY"],
        Some("a".into())
    );
}

#[test]
fn reviewed_edits_never_fall_back_to_ordinary_reads_or_writes() {
    let mut f = Fixture::default();
    for extra in [
        "REVISION(token)",
        "RRN(-1)",
        "RRN(0)",
        "RRN(1) REVISION('')",
        "RRN(2) REVISION('bad value')",
        "RRN(1) REVISION(token)",
    ] {
        let raw = format!("FILE(QGPL/ORDERS) KEY(A) DATA(B) {extra}");
        assert!(execute(&mut f, "WRTPFM", &raw, "QGPL").is_err(), "{extra}");
    }
    for extra in ["DETAIL(*EDIT)", "DETAIL(*BAD)"] {
        let raw = format!("FILE(QGPL/ORDERS) {extra}");
        assert!(execute(&mut f, "DSPPFM", &raw, "QGPL").is_err());
    }
    assert!(f.reads.is_empty() && f.writes.is_empty());
}
#[test]
fn read_preserves_lock_choice_default_member_and_structured_nulls() {
    let mut f = Fixture::default();
    let out = execute(&mut f, "DSPPFM", "FILE(QGPL/ORDERS) LOCK(*UPDATE)", "QGPL").unwrap();
    assert_eq!(f.reads, [(FIRST_MEMBER.into(), true)]);
    assert_eq!(
        out.tables[0].rows[0],
        [Some("9007199254740992.13".into()), None]
    );
    assert_eq!(out.message, out.tables[0].display());
    assert!(execute(&mut f, "DSPPFM", "FILE(QGPL/ORDERS) LOCK(*INVALID)", "QGPL").is_err());
    assert_eq!(f.reads.len(), 1);
}
#[test]
fn sql_cursor_and_override_dispatch_keep_payload_opaque_and_current_library() {
    let mut f = Fixture::default();
    execute(&mut f, "STRSQL", "select 'not parsed by CL'", "QTEMP").unwrap();
    execute(&mut f, "L400RCD", "OP(OPEN) ID(C1)", "QGPL").unwrap();
    execute(&mut f, "OVRDBF", "FILE(A) TOFILE(QGPL/B)", "QGPL").unwrap();
    assert_eq!(
        *f.calls.borrow(),
        [
            "sql:QTEMP:select 'not parsed by CL'",
            "cursor:OP(OPEN) ID(C1)",
            "override:OVRDBF:FILE(A) TOFILE(QGPL/B)"
        ]
    );
}
#[test]
fn unsupported_commands_and_parameters_do_not_query_provider() {
    let mut f = Fixture::default();
    for (command, raw) in [
        ("UNKNOWN", ""),
        ("DSPFFD", "FILE(QGPL/ORDERS) EXTRA(X)"),
        ("STRCMTCTL", "X(Y)"),
        ("DSPFD", "FILE(QGPL/FD*)"),
        ("DSPDBR", "FILE(QGPL/*ALL)"),
        ("DSPFD", "FILE(QGPL/FD) UNSUPPORTED(X)"),
        ("CRTPF", "FILE(QGPL/DD) DDS('BAD') KEY(K)"),
        ("CRTPF", "FILE(QGPL/DD) DDS('BAD')"),
    ] {
        let Err(Error::EmbeddedSql(fault)) = execute(&mut f, command, raw, "QGPL") else {
            panic!("Expected a pre-dispatch error for {command} {raw}");
        };
        assert_eq!(fault.state.as_deref(), Some("22023"));
        assert_eq!(fault.effect, "NotSent");
    }
    assert!(f.calls.borrow().is_empty());
}
#[test]
fn missing_display_target_is_local_only_after_successful_catalog_lookup() {
    let mut f = Fixture::default();
    let fields = BTreeMap::from([("FILE".into(), "*CURLIB/MISSING".into())]);
    let request = "FILE(*CURLIB/MISSING) LOCK(*UPDATE)";
    let Err(Error::EmbeddedSql(fault)) = execute(&mut f, "DSPPFM", request, "QGPL") else {
        panic!("missing display target must have a local refusal");
    };
    assert_eq!(fault.state.as_deref(), Some("42P01"));
    assert_eq!(fault.effect, "NotSent");
    assert!(f.reads.is_empty());
    assert_eq!(f.calls.borrow().len(), 1);

    // OPEN and other target consumers may already have consumed overrides.
    assert!(matches!(
        target(&fields, "FILE", "LIB", &f, false),
        Err(Error::Invalid(_))
    ));
    f.fail_lookup = true;
    assert!(matches!(
        execute(&mut f, "DSPPFM", request, "QGPL"),
        Err(Error::Io(_))
    ));
    assert_eq!(f.calls.borrow().len(), 3);
    assert!(f.reads.is_empty());
}

#[test]
fn inline_schema_and_explicit_qualified_names_keep_existing_grammar() {
    let fields = schema(Some(
        &"name:CHAR:10,amount:DEC:63:20,day:DATE,at:TIME,stamp:TIMESTAMP,id:INT".into(),
    ))
    .unwrap();
    assert_eq!(fields[0].name, "NAME");
    assert_eq!(
        fields[1].kind,
        FieldType::Decimal {
            precision: 63,
            scale: 20
        }
    );
    assert!(schema(Some(&"x:UNKNOWN".into())).is_err());
    let raw = BTreeMap::from([("FILE".into(), "qgpl/orders".into())]);
    assert_eq!(
        target(&raw, "FILE", "LIB", &Fixture::default(), false).unwrap(),
        ("QGPL".into(), "ORDERS".into())
    );
}
#[test]
fn member_commands_preserve_required_selection_and_result_counts() {
    let mut f = Fixture::default();
    assert!(execute(&mut f, "ADDPFM", "FILE(QGPL/ORDERS)", "QGPL").is_err());
    assert!(!f.calls.borrow().iter().any(|e| e.starts_with("add:")));
    execute(&mut f, "ADDPFM", "FILE(QGPL/ORDERS) MBR(SECOND)", "QGPL").unwrap();
    let out = execute(&mut f, "CLRPFM", "FILE(QGPL/ORDERS)", "QGPL").unwrap();
    assert_eq!(out.message, "7 record(s) removed");
    assert!(f.calls.borrow().iter().any(|e| e == "add:SECOND"));
    assert!(f.calls.borrow().iter().any(|e| e == "clear:PF_MEMBER"));
}
