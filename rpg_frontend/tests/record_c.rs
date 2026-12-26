use l400_format_bindings::{Kind, RecordBinding};
use l400_rpg_frontend::Program;
const SOURCE: &str = include_str!("../examples/line_amount.rpgle");
fn bindings() -> (RecordBinding, RecordBinding) {
    (
        RecordBinding::compile(
            Kind::Display,
            include_str!("../../examples/order_entry_memory/display.dds"),
            "ITEM",
        )
        .unwrap(),
        RecordBinding::compile(
            Kind::Printer,
            include_str!("../../examples/order_entry_memory/report.dds"),
            "DETAIL",
        )
        .unwrap(),
    )
}
#[test]
fn generated_record_adapter_is_deterministic_and_reuses_existing_abis() {
    let p = Program::compile(SOURCE).unwrap();
    let (i, o) = bindings();
    let i = p.bind_record("Item", &i).unwrap();
    let o = p.bind_record("Detail", &o).unwrap();
    let h = p.c_record_header("order", &i, &o).unwrap();
    assert_eq!(h, p.c_record_header("order", &i, &o).unwrap());
    for required in [
        "l400_rpg_v1.h",
        "l400_format_v1.h",
        "order_in_get_QTY",
        "order_out_set_AMOUNT",
        "order_invoke(&call)",
        "memmove(output, target.bytes",
        "*written = ORDER_OUT_RECORD_BYTES",
    ] {
        assert!(h.contains(required), "{required}");
    }
    assert!(!h.contains("libl400") && !h.contains("l400_format_v1_validate(&"));
}
#[test]
fn adapter_validates_both_record_contracts_and_all_generated_namespaces() {
    let p = Program::compile(SOURCE).unwrap();
    let (i, o) = bindings();
    let i = p.bind_record("Item", &i).unwrap();
    let o = p.bind_record("Detail", &o).unwrap();
    for prefix in [
        "",
        "l400",
        "Upper",
        "bad__name",
        "trailing_",
        &"x".repeat(37),
    ] {
        assert!(p.c_record_header(prefix, &i, &o).is_err(), "{prefix}");
    }
    assert!(p.c_record_header(&"x".repeat(36), &i, &o).is_ok());
    let changed =
        Program::compile(&SOURCE.replace("AMOUNT packed(18:2)", "AMOUNT packed(17:2)")).unwrap();
    assert!(changed.c_record_header("order", &i, &o).is_err());
    let changed = Program::compile(&SOURCE.replace("ID char(10)", "ID char(9)")).unwrap();
    assert!(changed.c_record_header("order", &i, &o).is_err());
}
#[test]
fn same_structure_binding_is_valid_and_empty_ds_remains_outside_the_profile() {
    let p = Program::compile(SOURCE).unwrap();
    let (i, _) = bindings();
    let i = p.bind_record("Item", &i).unwrap();
    assert!(
        p.c_record_header("same", &i, &i)
            .unwrap()
            .contains("SAME_OUT_RECORD_BYTES")
    );
    assert!(Program::compile("**free\ndcl-ds Empty qualified;end-ds;\n").is_err());
}
