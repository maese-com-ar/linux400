use l400_format_bindings::{Kind, RecordBinding};
use l400_prtf::Values;
use l400_rpg_frontend::{
    io::{InputFile, IoProgram},
    xref::{SymbolId, Usage},
};
use std::collections::BTreeMap;

const SOURCE: &str = include_str!("../examples/local_record_buffers.rpgle");
const DDS: &str = include_str!("../examples/record_input.dds");
fn layout() -> RecordBinding {
    RecordBinding::compile(Kind::Printer, DDS, "LINE").unwrap()
}
fn row(dept: &str, id: &str, amount: &str) -> Vec<u8> {
    layout()
        .encode(&Values::from([
            ("DEPT".into(), dept.into()),
            ("ID".into(), id.into()),
            ("AMOUNT".into(), amount.into()),
        ]))
        .unwrap()
}
fn data() -> Vec<Vec<u8>> {
    vec![
        row("A", "2", "1.25"),
        row("B", "1", "10.00"),
        row("A", "1", "2.50"),
        row("A", "2", "3.75"),
    ]
}

#[test]
fn private_buffers_scan_recursively_and_mutate_the_existing_file_without_global_ds() {
    let p = IoProgram::compile(SOURCE).unwrap();
    let binding = p
        .bind_file_scoped("Orders", Some("edit"), "Row", &layout(), &["DEPT", "ID"])
        .unwrap();
    assert_eq!(binding.procedure(), Some("EDIT"));
    assert_eq!(binding.record().structure(), "ROW");
    let mut session = p
        .bind_inputs(vec![InputFile::from_records(&binding, &data()).unwrap()])
        .unwrap();
    let mut frame = p.host_frame(&BTreeMap::new()).unwrap();
    session.execute(&mut frame).unwrap();
    assert_eq!(frame.text("Total").unwrap(), "21.25");
    assert_eq!(frame.text("Rows").unwrap(), "4");
    assert_eq!(frame.text("Fresh").unwrap(), "0.00");
    assert_eq!(frame.text("Grouped").unwrap(), "5.00");
    assert_eq!(frame.text("GroupRows").unwrap(), "2");
    assert!(frame.text("Row.AMOUNT").is_err());
    assert_eq!(
        session.records("Orders").unwrap(),
        [
            row("A", "1", "3.50"),
            row("A", "2", "3.75"),
            row("A", "3", "4.00"),
            row("B", "1", "10.00")
        ]
    );
}

#[test]
fn local_schema_prototypes_are_explicit_and_never_fall_back_to_other_scopes() {
    let p = IoProgram::compile(SOURCE).unwrap();
    assert!(
        p.bind_file("Orders", "Row", &layout(), &["DEPT", "ID"])
            .is_err()
    );
    for (procedure, structure) in [
        ("Missing", "Row"),
        ("Edit", "Missing"),
        ("Empty", "Row"),
        ("Edit.Member", "Row"),
    ] {
        assert!(
            p.bind_file_scoped(
                "Orders",
                Some(procedure),
                structure,
                &layout(),
                &["DEPT", "ID"]
            )
            .is_err()
        );
    }
    let source = "**free\ndcl-f Orders usage(*input);dcl-ds Global qualified;DEPT char(1);ID packed(5:0);AMOUNT packed(8:2);end-ds;P();dcl-proc P;end-proc;";
    let p = IoProgram::compile(source).unwrap();
    assert!(
        p.bind_file_scoped("Orders", Some("P"), "Global", &layout(), &[])
            .is_err()
    );
    assert!(p.bind_file("Orders", "Global", &layout(), &[]).is_ok());
}

#[test]
fn incompatible_local_operands_are_rejected_even_in_unreached_procedures() {
    let bad = SOURCE.replace(
        "    return Row.AMOUNT;\nend-proc;",
        "    read Orders Row;\n    return Row.AMOUNT;\nend-proc;",
    );
    let p = IoProgram::compile(&bad).unwrap();
    let binding = p
        .bind_file_scoped("Orders", Some("Edit"), "Row", &layout(), &["DEPT", "ID"])
        .unwrap();
    let input = InputFile::from_records(&binding, &data()).unwrap();
    let before = p.host_frame(&BTreeMap::new()).unwrap();
    let error = p
        .bind_inputs(vec![input])
        .err()
        .expect("incomplete local schema must fail preflight");
    assert!(error.message.contains("fields/types"), "{error}");
    assert_eq!(before.text("Rows").unwrap(), "0");
    let dead = SOURCE.replace("Fresh=Empty();", "Fresh=0.00;").replace(
        "    return Row.AMOUNT;\nend-proc;",
        "    read Orders Row;\n    return Row.AMOUNT;\nend-proc;",
    );
    let p = IoProgram::compile(&dead).unwrap();
    let binding = p
        .bind_file_scoped("Orders", Some("Edit"), "Row", &layout(), &["DEPT", "ID"])
        .unwrap();
    assert!(
        p.bind_inputs(vec![InputFile::from_records(&binding, &data()).unwrap()])
            .is_err()
    );
}

#[test]
fn local_prototype_can_describe_a_global_operand_with_the_same_exact_layout() {
    let source = "**free\ndcl-f Orders usage(*input);dcl-ds Global qualified;DEPT char(1);ID packed(5:0);AMOUNT packed(8:2);end-ds;read Orders Global;dcl-proc Reader;dcl-ds Local qualified;DEPT char(1);ID packed(5:0);AMOUNT packed(8:2);end-ds;end-proc;";
    let p = IoProgram::compile(source).unwrap();
    let b = p
        .bind_file_scoped("Orders", Some("Reader"), "Local", &layout(), &[])
        .unwrap();
    let mut s = p
        .bind_inputs(vec![
            InputFile::from_records(&b, &[row("A", "1", "2.50")]).unwrap(),
        ])
        .unwrap();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    s.execute(&mut f).unwrap();
    assert_eq!(f.text("Global.AMOUNT").unwrap(), "2.50");
    assert!(f.text("Local.AMOUNT").is_err());
}

#[test]
fn record_operations_accept_an_explicit_procedure_local_buffer() {
    // Bind through a global prototype to isolate the parser/transfer gap first.
    let source = "**free\ndcl-f Orders keyed usage(*input);dcl-ds Schema qualified;DEPT char(1);ID packed(5:0);AMOUNT packed(8:2);end-ds;dcl-s Amount packed(8:2);ReadOne();dcl-proc ReadOne;dcl-ds Row qualified;DEPT char(1);ID packed(5:0);AMOUNT packed(8:2);end-ds;chain ('A':1) Orders Row;Amount=Row.AMOUNT;end-proc;";
    let p = IoProgram::compile(source).unwrap();
    let binding = p
        .bind_file("Orders", "Schema", &layout(), &["DEPT", "ID"])
        .unwrap();
    let mut s = p
        .bind_inputs(vec![
            InputFile::from_records(&binding, &[row("A", "1", "2.50")]).unwrap(),
        ])
        .unwrap();
    let mut frame = p.host_frame(&BTreeMap::new()).unwrap();
    s.execute(&mut frame).unwrap();
    assert_eq!(frame.text("Amount").unwrap(), "2.50");
    assert_eq!(frame.text("Schema.AMOUNT").unwrap(), "0.00");
    assert!(frame.text("Row.AMOUNT").is_err());
}

#[test]
fn record_references_use_the_actual_lexical_structure_identity() {
    let p = IoProgram::compile(SOURCE).unwrap();
    let index = p.cross_reference().unwrap();
    for (name, usage) in [
        ("EDIT", Usage::RecordInput),
        ("EDIT", Usage::RecordOutput),
        ("SCAN", Usage::RecordOutput),
    ] {
        let symbol = SymbolId {
            procedure: Some(name.into()),
            name: "ROW".into(),
        };
        assert!(
            index
                .references
                .iter()
                .any(|r| r.symbol == symbol && r.usage == usage),
            "{name}/{usage:?}"
        );
    }
    assert!(
        !index
            .references
            .iter()
            .any(|r| r.symbol.name == "ROW" && r.symbol.procedure.is_none())
    );
}
