use l400_format_bindings::{Kind, RecordBinding, Status, validate_c_prefix};

const DISPLAY: &str = include_str!("../../examples/order_entry_memory/display.dds");

#[test]
fn caller_namespaces_accept_portable_names_and_reject_reserved_or_injected_text() {
    for prefix in ["a", "ordapp_item", "r1", &"a".repeat(40)] {
        validate_c_prefix(prefix).unwrap();
    }
    for prefix in [
        "",
        "_private",
        "1name",
        "Upper",
        "x-y",
        "x\n#error",
        "é",
        "x_",
        "x__y",
        "l400",
        "l400_item",
        &"a".repeat(41),
    ] {
        assert_eq!(
            validate_c_prefix(prefix).unwrap_err().status,
            Status::InvalidArgument
        );
    }
}

#[test]
fn generator_rejects_bad_namespace_without_emitting_source() {
    let binding = RecordBinding::compile(Kind::Display, DISPLAY, "ITEM").unwrap();
    assert!(binding.c_header("x\"\n#error").is_err());
}

#[test]
fn generated_declarations_follow_the_record_contract_rather_than_screen_positions() {
    let original = RecordBinding::compile(Kind::Display, DISPLAY, "ITEM").unwrap();
    let change = |column: usize, byte: u8| {
        DISPLAY
            .lines()
            .map(|line| {
                let mut bytes = line.as_bytes().to_vec();
                if line.get(18..28).is_some_and(|s| s.trim() == "QTY") {
                    bytes[column] = byte;
                }
                String::from_utf8(bytes).unwrap()
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    let moved = RecordBinding::compile(Kind::Display, &change(40, b'2'), "ITEM").unwrap();
    assert_eq!(
        original.c_header("ordapp_item").unwrap(),
        moved.c_header("ordapp_item").unwrap()
    );
    let input_only = RecordBinding::compile(Kind::Display, &change(37, b'I'), "ITEM").unwrap();
    assert_ne!(
        original.c_header("ordapp_item").unwrap(),
        input_only.c_header("ordapp_item").unwrap()
    );
}

#[test]
fn constant_only_format_has_a_real_empty_record_without_invented_fields() {
    let binding = RecordBinding::compile(
        Kind::Printer,
        "     A          R EMPTY\n     A                                  1  1'Hello'",
        "EMPTY",
    )
    .unwrap();
    let header = binding.c_header("ordapp_empty").unwrap();
    assert!(header.contains("ORDAPP_EMPTY_FIELD_COUNT = 0,"));
    assert!(!header.contains("ordapp_empty_set_"));
    assert!(header.contains("ordapp_empty_validate"));
}
