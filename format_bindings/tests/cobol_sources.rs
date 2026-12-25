use l400_format_bindings::{Kind, RecordBinding, Status, validate_cobol_prefix};
const DISPLAY: &str = include_str!("../../examples/order_entry_memory/display.dds");
#[test]
fn namespaces_are_bounded_portable_cobol_words_without_injected_source() {
    for name in ["A", "ORD-ITEM", "R1", &"A".repeat(20)] {
        validate_cobol_prefix(name).unwrap();
    }
    for name in [
        "",
        "lower",
        "1NAME",
        "A_1",
        "-A",
        "A-",
        "A--B",
        "A.\nGOBACK",
        "é",
        &"A".repeat(21),
    ] {
        assert_eq!(
            validate_cobol_prefix(name).unwrap_err().status,
            Status::InvalidArgument
        );
    }
}
#[test]
fn bad_namespace_returns_no_copy_sources() {
    let binding = RecordBinding::compile(Kind::Display, DISPLAY, "ITEM").unwrap();
    assert!(binding.cobol_bindings("X. GOBACK").is_err());
}
#[test]
fn generated_copy_parts_separate_linkage_layout_storage_and_procedures() {
    let binding = RecordBinding::compile(Kind::Display, DISPLAY, "ITEM").unwrap();
    let copy = binding.cobol_bindings("ORD-ITEM").unwrap();
    assert!(copy.record.starts_with("*> Generated L400TXT1"));
    assert!(copy.record.contains("01 ORD-ITEM-RECORD."));
    assert!(!copy.record.contains("VALUE"));
    assert!(!copy.record.contains("COMP"));
    assert!(copy.storage.contains(&format!(
        "78 ORD-ITEM-RECORD-BYTES VALUE {}.",
        binding.record_len()
    )));
    assert!(copy.procedures.contains("ORD-ITEM-GET-QTY."));
    assert!(copy.procedures.contains("ORD-ITEM-SET-QTY."));
    for part in [&copy.record, &copy.storage, &copy.procedures] {
        assert!(part.is_ascii());
        assert!(part.lines().all(|line| line.len() <= 128));
    }
    let longest = binding.cobol_bindings(&"A".repeat(20)).unwrap();
    assert!(
        [longest.record, longest.storage, longest.procedures]
            .iter()
            .all(|part| part.lines().all(|line| line.len() <= 128))
    );
}
#[test]
fn dds_underscores_map_to_distinct_qualified_cobol_identifiers() {
    let changed = DISPLAY
        .lines()
        .map(|line| {
            if line.get(18..28).is_some_and(|s| s.trim() == "ID") {
                let mut b = line.as_bytes().to_vec();
                b[18..28].copy_from_slice(b"LINE_ID   ");
                String::from_utf8(b).unwrap()
            } else {
                line.into()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    let copy = RecordBinding::compile(Kind::Display, &changed, "ITEM")
        .unwrap()
        .cobol_bindings("ORD-ITEM")
        .unwrap();
    assert!(copy.record.contains("ORD-ITEM-F-LINE-UID-TEXT"));
    assert!(copy.procedures.contains("ORD-ITEM-GET-LINE-UID."));
}
#[test]
fn constants_only_format_generates_init_without_invented_data_accessors() {
    let source = "     A          R EMPTY\n     A                                  1  1'Hello'";
    let copy = RecordBinding::compile(Kind::Printer, source, "EMPTY")
        .unwrap()
        .cobol_bindings("ORD-EMPTY")
        .unwrap();
    assert!(copy.storage.contains("FIELD-COUNT VALUE 0"));
    assert!(copy.procedures.contains("ORD-EMPTY-INIT."));
    assert!(!copy.procedures.contains("ORD-EMPTY-GET-"));
}
