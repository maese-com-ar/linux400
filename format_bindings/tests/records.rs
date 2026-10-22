use l400_format_bindings::{Kind, RecordBinding, Status};
use l400_prtf::Values;

const DISPLAY: &str = include_str!("../../examples/order_entry_memory/display.dds");
const PRINTER: &str = include_str!("../../examples/order_entry_memory/report.dds");
fn display() -> RecordBinding {
    RecordBinding::compile(Kind::Display, DISPLAY, "ITEM").unwrap()
}
fn values() -> Values {
    Values::from([
        ("ID".into(), "A1".into()),
        ("NAME".into(), "Same  ".into()),
        ("PRICE".into(), "999999.99".into()),
        ("QTY".into(), "2147483647".into()),
        ("ACTIVE".into(), "Y".into()),
    ])
}
fn set(buffer: &mut [u8], binding: &RecordBinding, name: &str, text: &[u8]) {
    let f = binding.fields().iter().find(|f| f.name() == name).unwrap();
    assert!(text.len() <= f.width());
    buffer[f.offset()..f.offset() + 2].copy_from_slice(&(text.len() as u16).to_le_bytes());
    buffer[f.offset() + 2..f.offset() + 2 + f.width()].fill(0);
    buffer[f.offset() + 2..f.offset() + 2 + text.len()].copy_from_slice(text);
}

#[test]
fn descriptors_preserve_named_field_order_types_modes_and_offsets() {
    let binding = display();
    let fields = binding.fields();
    assert_eq!(
        fields.iter().map(|f| f.name()).collect::<Vec<_>>(),
        ["ID", "NAME", "PRICE", "QTY", "ACTIVE"]
    );
    assert_eq!(fields[3].usage(), 2);
    assert_eq!(fields[0].usage(), 0);
    assert_eq!(fields[1].width(), 64);
    assert_eq!(fields[2].width(), 10);
    assert!(
        fields
            .windows(2)
            .all(|pair| pair[1].offset() == pair[0].offset() + 2 + pair[0].width())
    );
    assert_eq!(
        fields.last().unwrap().offset() + 2 + fields.last().unwrap().width(),
        binding.record_len()
    );
}

#[test]
fn exact_roundtrip_preserves_trailing_spaces_and_large_numeric_strings() {
    let binding = display();
    let values = values();
    let encoded = binding.encode(&values).unwrap();
    assert_eq!(binding.decode(&encoded).unwrap(), values);
    assert_eq!(&encoded[..4], b"L4T1");
    let name = &binding.fields()[1];
    assert_eq!(
        u16::from_le_bytes([encoded[name.offset()], encoded[name.offset() + 1]]),
        6
    );
}

#[test]
fn printer_decimals_beyond_binary64_roundtrip_without_rounding() {
    let binding = RecordBinding::compile(Kind::Printer, PRINTER, "DETAIL").unwrap();
    let values = Values::from([
        ("ID".into(), "A1".into()),
        ("NAME".into(), "Same".into()),
        ("PRICE".into(), "0.10".into()),
        ("QTY".into(), "2".into()),
        ("AMOUNT".into(), "9999999999999999.99".into()),
    ]);
    assert_eq!(
        binding.decode(&binding.encode(&values).unwrap()).unwrap(),
        values
    );
}

#[test]
fn capacity_or_bad_fields_leave_the_entire_destination_unchanged() {
    let binding = display();
    let mut small = vec![0xa5; binding.record_len() - 1];
    let before = small.clone();
    assert_eq!(
        binding
            .encode_into(&values(), &mut small)
            .unwrap_err()
            .status,
        Status::Capacity
    );
    assert_eq!(small, before);
    let mut destination = vec![0xa5; binding.record_len() + 10];
    let before = destination.clone();
    let mut invalid = values();
    invalid.insert("QTY".into(), "1.0".into());
    assert_eq!(
        binding
            .encode_into(&invalid, &mut destination)
            .unwrap_err()
            .status,
        Status::InvalidRecord
    );
    assert_eq!(destination, before);
    let len = binding.encode_into(&values(), &mut destination).unwrap();
    assert_eq!(len, binding.record_len());
    assert_eq!(&destination[len..], &[0xa5; 10]);
}

#[test]
fn field_sets_are_exact_and_complete_values_are_required() {
    let binding = display();
    let mut missing = values();
    missing.remove("QTY");
    let mut extra = values();
    extra.insert("OTHER".into(), "x".into());
    for values in [missing, extra] {
        assert_eq!(
            binding.encode(&values).unwrap_err().status,
            Status::InvalidRecord
        );
    }
    assert_eq!(
        binding.decode(&binding.initialize()).unwrap_err().field,
        Some(2)
    );
}

#[test]
fn malformed_decimal_inputs_are_rejected_using_the_compiled_type() {
    let binding = display();
    for value in ["1.0", "+1", "01", "-0", "1e2", "10000000000", ""] {
        let mut values = values();
        values.insert("QTY".into(), value.into());
        let error = binding.encode(&values).unwrap_err();
        assert_eq!(error.status, Status::InvalidRecord);
        assert_eq!(error.field, Some(3));
    }
    // This layer checks the type, not the application's nonnegative/INT_MAX rule.
    let mut values = values();
    values.insert("QTY".into(), "-1".into());
    assert!(binding.encode(&values).is_ok());
}

#[test]
fn byte_lengths_padding_nul_and_nontext_values_are_validated() {
    let binding = display();
    let original = binding.encode(&values()).unwrap();
    let name = &binding.fields()[1];
    let mut over = original.clone();
    over[name.offset()..name.offset() + 2].copy_from_slice(&65_u16.to_le_bytes());
    assert_eq!(binding.decode(&over).unwrap_err().field, Some(1));
    let mut padding = original.clone();
    padding[name.offset() + 2 + 63] = b'X';
    assert_eq!(binding.decode(&padding).unwrap_err().field, Some(1));
    for text in [b"A\0".as_slice(), b"\xff".as_slice(), b"A\n".as_slice()] {
        let mut invalid = original.clone();
        set(&mut invalid, &binding, "NAME", text);
        assert_eq!(binding.decode(&invalid).unwrap_err().field, Some(1));
    }
}

#[test]
fn truncated_extended_and_corrupted_headers_return_errors_without_panics() {
    let binding = display();
    let original = binding.encode(&values()).unwrap();
    for len in [0, 1, 4, 5, binding.record_len() - 1] {
        assert!(binding.decode(&original[..len]).is_err());
    }
    let mut extended = original.clone();
    extended.push(0);
    assert!(binding.decode(&extended).is_err());
    for byte in [0, 4, 6] {
        let mut corrupt = original.clone();
        corrupt[byte] ^= 0xff;
        assert_eq!(binding.decode(&corrupt).unwrap_err().field, None);
    }
}

#[test]
fn compiled_schema_mismatch_rejects_other_kind_format_order_and_mode() {
    let binding = display();
    let bytes = binding.encode(&values()).unwrap();
    let printer = RecordBinding::compile(Kind::Printer, PRINTER, "DETAIL").unwrap();
    assert!(printer.decode(&bytes).is_err());
    let changed = DISPLAY
        .lines()
        .map(|line| {
            if line.get(18..28).is_some_and(|s| s.trim() == "QTY") {
                let mut bytes = line.as_bytes().to_vec();
                bytes[37] = b'I';
                String::from_utf8(bytes).unwrap()
            } else {
                line.into()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    let changed = RecordBinding::compile(Kind::Display, &changed, "ITEM").unwrap();
    assert_ne!(binding.signature(), changed.signature());
    assert!(changed.decode(&bytes).is_err());
    let mut lines = DISPLAY.lines().map(str::to_owned).collect::<Vec<_>>();
    let last = lines.len() - 1;
    lines.swap(last, last - 1);
    let reordered = RecordBinding::compile(Kind::Display, &lines.join("\n"), "ITEM").unwrap();
    assert!(reordered.decode(&bytes).is_err());
}

#[test]
fn display_position_changes_do_not_change_the_program_record_contract() {
    let changed = DISPLAY
        .lines()
        .map(|line| {
            if line.get(18..28).is_some_and(|s| s.trim() == "ACTIVE") {
                let mut bytes = line.as_bytes().to_vec();
                bytes[41..44].copy_from_slice(b"110");
                String::from_utf8(bytes).unwrap()
            } else {
                line.into()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    let original = display();
    let changed = RecordBinding::compile(Kind::Display, &changed, "ITEM").unwrap();
    assert_eq!(changed.signature(), original.signature());
    assert_eq!(
        changed
            .decode(&original.encode(&values()).unwrap())
            .unwrap(),
        values()
    );
}

#[test]
fn constants_and_generated_page_fields_are_not_program_record_slots() {
    let source = "     A          R HEADER\n     A                                  1  1'Hello'";
    let binding = RecordBinding::compile(Kind::Printer, source, "HEADER").unwrap();
    assert!(binding.fields().is_empty());
    assert_eq!(
        binding.decode(&binding.initialize()).unwrap(),
        Values::new()
    );
    let header = RecordBinding::compile(Kind::Printer, PRINTER, "HEADER").unwrap();
    assert_eq!(header.fields().len(), 1);
    assert_eq!(header.fields()[0].name(), "QUERY");
}

#[test]
fn compilation_reports_invalid_sources_unknown_formats_and_bounded_arguments() {
    assert_eq!(
        RecordBinding::compile(Kind::Display, "bad", "ITEM")
            .unwrap_err()
            .status,
        Status::InvalidSource
    );
    assert_eq!(
        RecordBinding::compile(Kind::Display, DISPLAY, "UNKNOWN")
            .unwrap_err()
            .status,
        Status::UnknownFormat
    );
    for name in ["", "VERYLONGNAME", "é"] {
        assert_eq!(
            RecordBinding::compile(Kind::Display, DISPLAY, name)
                .unwrap_err()
                .status,
            Status::InvalidArgument
        );
    }
    assert_eq!(
        RecordBinding::compile(Kind::Display, &" ".repeat(65537), "ITEM")
            .unwrap_err()
            .status,
        Status::InvalidArgument
    );
}

#[test]
fn decoded_records_drive_the_actual_display_and_report_models_in_process() {
    let binding = display();
    let mut input = values();
    input.insert("PRICE".into(), "0.10".into());
    input.insert("QTY".into(), "2".into());
    let input = binding.decode(&binding.encode(&input).unwrap()).unwrap();
    let definition = l400_dspf::parse(DISPLAY).unwrap();
    let plan = l400_dspf::DisplayPlan {
        size: l400_dspf::ScreenSize::new(27, 132).unwrap(),
        format: "BROWSE".into(),
        subfile: Some(l400_dspf::SubfilePlan {
            format: "ITEM".into(),
            first_line: 6,
            page_size: 3,
            capacity: 8,
        }),
    };
    let mut session = l400_dspf::Session::new(
        &definition,
        plan,
        Values::from([
            ("NAME".into(), "Same".into()),
            ("COUNT".into(), "1 result".into()),
        ]),
        vec![l400_dspf::Record {
            id: "A1".into(),
            values: input.clone(),
        }],
    )
    .unwrap();
    assert!(session.render().lines[5].starts_with("A1"));
    let l400_dspf::Outcome::Submit(submitted) = session.event(l400_dspf::Event::Enter).unwrap()
    else {
        panic!("complete record")
    };
    assert_eq!(
        binding
            .decode(&binding.encode(&submitted.rows[0].values).unwrap())
            .unwrap(),
        input
    );
    let output = RecordBinding::compile(Kind::Printer, PRINTER, "DETAIL").unwrap();
    let values = Values::from([
        ("ID".into(), "A1".into()),
        ("NAME".into(), "Same  ".into()),
        ("PRICE".into(), "0.10".into()),
        ("QTY".into(), "2".into()),
        ("AMOUNT".into(), "0.20".into()),
    ]);
    let definition = l400_prtf::parse(PRINTER).unwrap();
    let plan = l400_prtf::ReportPlan {
        size: l400_prtf::PageSize::new(6, 132).unwrap(),
        header: Some("HEADER".into()),
        detail: "DETAIL".into(),
        total: Some("TOTAL".into()),
        sums: vec![
            l400_prtf::SumBinding {
                source: "AMOUNT".into(),
                target: "NETSUM".into(),
            },
            l400_prtf::SumBinding {
                source: "QTY".into(),
                target: "QTYSUM".into(),
            },
        ],
    };
    let report = l400_prtf::render(
        &definition,
        &plan,
        &Values::from([("QUERY".into(), "Same".into())]),
        &[output.decode(&output.encode(&values).unwrap()).unwrap()],
    )
    .unwrap();
    assert_eq!(report.totals["NETSUM"], "0.20");
    assert_eq!(report.totals["QTYSUM"], "2");
}
