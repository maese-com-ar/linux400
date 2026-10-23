#[path = "../examples/support/input_demo.rs"]
mod demo;
use l400_rpg_frontend::{
    ExecutionLimits,
    io::{InputFile, InputSession, IoProgram},
    sql::HostFrame,
};
use std::collections::BTreeMap;
const ALL: &str = "*UPDATE:*OUTPUT:*DELETE";
fn program(body: &str, usage: &str, keyed: bool) -> IoProgram {
    IoProgram::compile(&format!("**free\ndcl-f Orders {} usage({usage});dcl-ds Row qualified;DEPT char(1);ID packed(5:0);AMOUNT packed(8:2);end-ds;dcl-s N int(5);dcl-s Phase int(5);dcl-s Flag ind;\n{body}",if keyed{"keyed"}else{""})).unwrap()
}
fn session(p: &IoProgram, rows: &[Vec<u8>], keys: &[&str]) -> (InputSession, HostFrame) {
    let binding = p.bind_file("Orders", "Row", &demo::layout(), keys).unwrap();
    (
        p.bind_inputs(vec![InputFile::from_records(&binding, rows).unwrap()])
            .unwrap(),
        p.host_frame(&BTreeMap::new()).unwrap(),
    )
}
fn records(s: &InputSession) -> Vec<BTreeMap<String, String>> {
    s.records("Orders")
        .unwrap()
        .iter()
        .map(|b| demo::layout().decode(b).unwrap())
        .collect()
}

#[test]
fn rpg_mutations_use_real_record_model_and_prtf_totals() {
    let r = demo::run(Some(include_str!("../examples/record_mutations.rpgle"))).unwrap();
    for (name, value) in [
        ("Summary.ROWS", "2"),
        ("Summary.ALLROWS", "4"),
        ("Summary.SUBTOTAL", "6.00"),
        ("Summary.GRAND", "13.00"),
    ] {
        assert_eq!(r.frame.text(name).unwrap(), value, "{name}");
    }
    assert_eq!(r.pages, 1);
    assert!(r.text.contains("6.00") && r.text.contains("13.00"));
}
#[test]
fn duplicate_key_mutations_target_one_stable_record_identity() {
    let p = program(
        "chain ('A':2) Orders Row;Row.AMOUNT=9;update Orders Row;chain ('A':2) Orders Row;read Orders Row;delete Orders;",
        ALL,
        true,
    );
    let (mut s, mut f) = session(
        &p,
        &[demo::row("A", "2", "1.00"), demo::row("A", "2", "2.00")],
        &["DEPT", "ID"],
    );
    s.execute(&mut f).unwrap();
    let rows = records(&s);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["AMOUNT"], "9.00");
    assert_eq!(f.text("Row.AMOUNT").unwrap(), "2.00");
    assert!(s.file_status("Orders").unwrap().found);
}
#[test]
fn key_changing_update_rebuilds_index_and_keeps_old_position_bookmark() {
    let p = program(
        "read Orders Row;Row.ID=9;update Orders Row;read Orders Row;N=Row.ID;",
        ALL,
        true,
    );
    let (mut s, mut f) = session(
        &p,
        &[
            demo::row("A", "1", "1.00"),
            demo::row("A", "2", "2.00"),
            demo::row("A", "3", "3.00"),
        ],
        &["ID"],
    );
    s.execute(&mut f).unwrap();
    assert_eq!(f.text("N").unwrap(), "2");
    let rows = records(&s);
    assert_eq!(
        rows.iter().map(|r| r["ID"].as_str()).collect::<Vec<_>>(),
        ["2", "3", "9"]
    );
    assert_eq!(rows[2]["AMOUNT"], "1.00");
}
#[test]
fn insertion_before_cursor_does_not_repeat_the_last_read() {
    let p = program(
        "read Orders Row;Row.ID=1;write Orders Row;read Orders Row;N=Row.ID;",
        ALL,
        true,
    );
    let (mut s, mut f) = session(
        &p,
        &[demo::row("A", "2", "2.00"), demo::row("A", "4", "4.00")],
        &["ID"],
    );
    s.execute(&mut f).unwrap();
    assert_eq!(f.text("N").unwrap(), "4");
    assert_eq!(
        records(&s)
            .iter()
            .map(|r| r["ID"].as_str())
            .collect::<Vec<_>>(),
        ["1", "2", "4"]
    );
}
#[test]
fn delete_current_ignores_edited_buffer_key_and_keeps_next_record() {
    let p = program(
        "read Orders Row;Row.ID=3;delete Orders;read Orders Row;N=Row.ID;",
        ALL,
        true,
    );
    let (mut s, mut f) = session(
        &p,
        &[
            demo::row("A", "1", "1.00"),
            demo::row("A", "2", "2.00"),
            demo::row("A", "3", "3.00"),
        ],
        &["ID"],
    );
    s.execute(&mut f).unwrap();
    assert_eq!(f.text("N").unwrap(), "2");
    assert_eq!(
        records(&s)
            .iter()
            .map(|r| r["ID"].as_str())
            .collect::<Vec<_>>(),
        ["2", "3"]
    );
}
#[test]
fn update_and_delete_require_fresh_read_and_failed_input_clears_current() {
    for prefix in [
        "",
        "setll ('A':1) Orders;",
        "read Orders Row;chain ('Z':9) Orders Row;",
        "read Orders Row;read Orders Row;",
    ] {
        for mutation in ["update Orders Row;", "delete Orders;"] {
            let p = program(&format!("{prefix}{mutation}"), ALL, true);
            let rows = vec![demo::row("A", "1", "1.00")];
            let (mut s, mut f) = session(&p, &rows, &["DEPT", "ID"]);
            let before = s.records("Orders").unwrap();
            let e = s.execute(&mut f).unwrap_err();
            assert!(
                e.message.contains("fresh successful read"),
                "{prefix}{mutation}: {e}"
            );
            assert_eq!(s.records("Orders").unwrap(), before);
        }
    }
    for body in [
        "read Orders Row;update Orders Row;update Orders Row;",
        "read Orders Row;delete Orders;delete Orders;",
    ] {
        let p = program(body, ALL, true);
        let (mut s, mut f) = session(&p, &[demo::row("A", "1", "1.00")], &["ID"]);
        assert!(
            s.execute(&mut f)
                .unwrap_err()
                .message
                .contains("fresh successful read")
        );
        assert_eq!(
            records(&s).len(),
            if body.contains("delete") { 0 } else { 1 }
        );
    }
}
#[test]
fn usage_modes_gate_operations_even_in_unreached_procedures() {
    for (usage, body) in [
        ("*INPUT", "write Orders Row;"),
        ("*INPUT", "update Orders Row;"),
        ("*UPDATE", "write Orders Row;"),
        ("*UPDATE", "delete Orders;"),
        ("*DELETE", "update Orders Row;"),
        ("*OUTPUT", "read Orders Row;"),
    ] {
        let source = format!(
            "**free\ndcl-f Orders keyed usage({usage});dcl-ds Row qualified;DEPT char(1);ID packed(5:0);AMOUNT packed(8:2);end-ds;dcl-proc Unused;{body}end-proc;"
        );
        let e = IoProgram::compile(&source).unwrap_err();
        assert!(e.message.contains("USAGE"), "{usage}: {e}");
    }
    for mode in [
        "*UPDATE:*UPDATE",
        "*DELETE:*DELETE",
        "*INPUT:*OUTPUT:*INPUT",
        "*UNKNOWN",
        "",
    ] {
        assert!(IoProgram::compile(&format!("**free\ndcl-f Orders usage({mode});")).is_err());
    }
}
#[test]
fn output_only_writes_append_and_exports_are_owned() {
    let p = program(
        "Row.DEPT='A';Row.ID=1;Row.AMOUNT=2.50;write Orders Row;",
        "*OUTPUT",
        false,
    );
    let (mut s, mut f) = session(&p, &[], &[]);
    s.execute(&mut f).unwrap();
    s.execute(&mut f).unwrap();
    let mut exported = s.records("Orders").unwrap();
    assert_eq!(exported.len(), 2);
    exported[0][6] ^= 1;
    assert_ne!(exported, s.records("Orders").unwrap());
    assert_eq!(records(&s)[0]["AMOUNT"], "2.50");
}
#[test]
fn capacity_error_keeps_all_rows_and_current_read_eligible_for_update() {
    let p = program(
        "if Phase=0;chain ('A':1) Orders Row;Phase=1;Row.ID=2;write Orders Row;else;Row.ID=1;Row.AMOUNT=7;update Orders Row;endif;",
        ALL,
        true,
    );
    let rows = vec![demo::row("A", "1", "1.00"); l400_rpg_frontend::io::MAX_RECORDS];
    let (mut s, mut f) = session(&p, &rows, &["DEPT", "ID"]);
    let before = s.records("Orders").unwrap();
    let e = s.execute(&mut f).unwrap_err();
    assert!(e.message.contains("4096"));
    assert_eq!(s.records("Orders").unwrap(), before);
    assert_eq!(f.text("Row.ID").unwrap(), "2");
    s.execute(&mut f).unwrap();
    let rows = records(&s);
    assert_eq!(rows.len(), l400_rpg_frontend::io::MAX_RECORDS);
    assert_eq!(rows[0]["AMOUNT"], "7.00");
    assert_eq!(rows[1]["AMOUNT"], "1.00");
}
#[test]
fn write_after_eof_preserves_status_until_explicit_reposition() {
    let p = program(
        "if Phase=0;read Orders Row;read Orders Row;Row.ID=2;write Orders Row;Flag=%eof(Orders);Phase=1;else;setll 2 Orders;read Orders Row;N=Row.ID;endif;",
        ALL,
        true,
    );
    let (mut s, mut f) = session(&p, &[demo::row("A", "1", "1.00")], &["ID"]);
    s.execute(&mut f).unwrap();
    assert_eq!(f.text("Flag").unwrap(), "*ON");
    assert!(s.file_status("Orders").unwrap().eof);
    assert_eq!(records(&s).len(), 2);
    s.execute(&mut f).unwrap();
    assert_eq!(f.text("N").unwrap(), "2");
    assert!(!s.file_status("Orders").unwrap().eof);
}
#[test]
fn updates_do_not_modify_the_callers_initial_encoded_records() {
    let p = program(
        "read Orders Row;Row.AMOUNT=8.25;update Orders Row;",
        ALL,
        false,
    );
    let initial = vec![demo::row("A", "1", "1.00")];
    let before = initial.clone();
    let (mut s, mut f) = session(&p, &initial, &[]);
    s.execute(&mut f).unwrap();
    assert_eq!(initial, before);
    assert_eq!(records(&s)[0]["AMOUNT"], "8.25");
}
#[test]
fn budget_stops_before_next_write_and_keeps_prior_committed_operation() {
    let p = program(
        "Row.DEPT='A';Row.ID=1;Row.AMOUNT=1;write Orders Row;Row.ID=2;write Orders Row;",
        "*OUTPUT",
        true,
    );
    let (mut s, mut f) = session(&p, &[], &["ID"]);
    let e = s
        .execute_with_limits(
            &mut f,
            ExecutionLimits {
                steps: 5,
                call_depth: 32,
            },
        )
        .unwrap_err();
    assert!(e.message.contains("budget"));
    assert_eq!(records(&s).len(), 1);
    assert_eq!(records(&s)[0]["ID"], "1");
    assert_eq!(f.text("Row.ID").unwrap(), "2");
}
#[test]
fn delete_write_churn_releases_live_capacity_and_does_not_reuse_identity() {
    let p = program(
        "Row.DEPT='A';dow N<4100;Row.ID=1;write Orders Row;chain ('A':1) Orders Row;delete Orders;N+=1;enddo;",
        ALL,
        true,
    );
    let (mut s, mut f) = session(&p, &[], &["DEPT", "ID"]);
    s.execute(&mut f).unwrap();
    assert_eq!(f.text("N").unwrap(), "4100");
    assert!(s.records("Orders").unwrap().is_empty());
    let p = program(
        "read Orders Row;delete Orders;Row.AMOUNT=9;write Orders Row;read Orders Row;Flag=%eof(Orders);",
        ALL,
        true,
    );
    let (mut s, mut f) = session(&p, &[demo::row("A", "1", "1.00")], &["ID"]);
    s.execute(&mut f).unwrap();
    assert_eq!(f.text("Flag").unwrap(), "*OFF");
    assert_eq!(f.text("Row.AMOUNT").unwrap(), "9.00");
}
#[test]
fn exported_mutations_round_trip_through_existing_read_profile() {
    let p = IoProgram::compile(include_str!("../examples/record_mutations.rpgle")).unwrap();
    let (mut s, mut f) = session(&p, &demo::data(), &["DEPT", "ID"]);
    s.execute(&mut f).unwrap();
    let bytes = s.records("Orders").unwrap();
    let rows = records(&s);
    assert_eq!(
        rows.iter()
            .map(|r| (r["DEPT"].as_str(), r["ID"].as_str()))
            .collect::<Vec<_>>(),
        [("A", "2"), ("A", "2"), ("C", "3"), ("D", "4")]
    );
    let reader = IoProgram::compile(demo::SOURCE).unwrap();
    let (mut read, mut frame) = session(&reader, &bytes, &["DEPT", "ID"]);
    read.execute(&mut frame).unwrap();
    assert_eq!(frame.text("Summary.SUBTOTAL").unwrap(), "6.00");
    assert_eq!(frame.text("Summary.GRAND").unwrap(), "13.00");
}
