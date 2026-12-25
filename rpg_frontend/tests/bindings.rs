#[path = "../examples/support/record_demo.rs"]
mod demo;
use l400_format_bindings::{Kind, RecordBinding};
use l400_rpg_frontend::Program;

#[test]
fn source_program_transforms_actual_records_and_drives_screen_report() {
    let result = demo::run().unwrap();
    assert!(result.rejected);
    assert_eq!(result.qty, "10000000001");
    assert_eq!(result.net, "9999999899000000.21");
    assert_eq!((result.screen_pages, result.report_pages), (2, 2));
    assert!(
        result
            .names
            .iter()
            .all(|name| name.len() == 64 && name.starts_with("Same  "))
    );
}
#[test]
fn wrong_record_member_types_or_extra_members_fail_before_execution() {
    let (display, _) = demo::files().unwrap();
    let program =
        Program::compile(&demo::SOURCE.replace("QTY packed(10:0)", "QTY packed(9:0)")).unwrap();
    assert!(
        program
            .bind_record("ITEM", &display.records()["ITEM"])
            .is_err()
    );
    let program =
        Program::compile(&demo::SOURCE.replacen("end-ds;", "EXTRA ind;\nend-ds;", 1)).unwrap();
    assert!(
        program
            .bind_record("ITEM", &display.records()["ITEM"])
            .is_err()
    );
    let program = Program::compile(demo::SOURCE).unwrap();
    assert!(
        program
            .bind_record("MISSING", &display.records()["ITEM"])
            .is_err()
    );
}
#[test]
fn malformed_wire_record_and_duplicate_inputs_are_rejected_without_changes() {
    let (display, _) = demo::files().unwrap();
    let p = Program::compile(demo::SOURCE).unwrap();
    let item = p.bind_record("ITEM", &display.records()["ITEM"]).unwrap();
    let mut bytes = item
        .binding()
        .encode(&demo::row("A1", "0.10", "1"))
        .unwrap();
    let before = bytes.clone();
    assert!(
        p.execute_records(&[(&item, &bytes), (&item, &bytes)])
            .is_err()
    );
    assert_eq!(bytes, before);
    bytes[6] ^= 1;
    let malformed = bytes.clone();
    assert!(p.execute_records(&[(&item, &bytes)]).is_err());
    assert_eq!(bytes, malformed);
}
#[test]
fn overflow_is_positioned_and_does_not_modify_input_record() {
    let (display, _) = demo::files().unwrap();
    let p = Program::compile(demo::SOURCE).unwrap();
    let item = p.bind_record("ITEM", &display.records()["ITEM"]).unwrap();
    let bytes = item
        .binding()
        .encode(&demo::row("A1", "0.10", "9999999999"))
        .unwrap();
    let before = bytes.clone();
    let error = p.execute_records(&[(&item, &bytes)]).unwrap_err();
    assert!(error.line > 20);
    assert_eq!(bytes, before);
}
#[test]
fn adapter_checks_other_program_structure_and_wire_schema_independently() {
    let (display, _) = demo::files().unwrap();
    let original = Program::compile(demo::SOURCE).unwrap();
    let item = original
        .bind_record("ITEM", &display.records()["ITEM"])
        .unwrap();
    let other = Program::compile("**free\ndcl-s N ind;").unwrap();
    assert!(
        other
            .execute(&Default::default())
            .unwrap()
            .encode_record(&item)
            .is_err()
    );
    let printer = RecordBinding::compile(
        Kind::Printer,
        "     A          R X\n     A            ID             1A     1  1",
        "X",
    )
    .unwrap();
    assert!(original.bind_record("ITEM", &printer).is_err());
}
