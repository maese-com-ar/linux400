use l400_prtf::{DataType, PageSize, ReportPlan, SumBinding, Values, parse, render};

fn put(line: &mut [u8], start: usize, width: usize, text: &str, right: bool) {
    assert!(text.len() <= width);
    let offset = start - 1 + if right { width - text.len() } else { 0 };
    line[offset..offset + text.len()].copy_from_slice(text.as_bytes());
}

fn record(name: &str) -> String {
    let mut line = vec![b' '; 44];
    line[5] = b'A';
    line[16] = b'R';
    put(&mut line, 19, 10, name, false);
    String::from_utf8(line).unwrap()
}

fn field(
    name: &str,
    length: &str,
    kind: &str,
    scale: &str,
    row: usize,
    col: usize,
    keyword: &str,
) -> String {
    let mut line = vec![b' '; 44];
    line[5] = b'A';
    put(&mut line, 19, 10, name, false);
    put(&mut line, 30, 5, length, true);
    put(&mut line, 35, 1, kind, false);
    put(&mut line, 36, 2, scale, true);
    put(&mut line, 39, 3, &row.to_string(), true);
    put(&mut line, 42, 3, &col.to_string(), true);
    String::from_utf8(line).unwrap() + keyword
}

fn constant(text: &str, row: usize, col: usize) -> String {
    field("", "", "", "", row, col, text)
}

fn source(precision: u32, scale: u32, total_precision: u32) -> String {
    [
        record("HEADER"),
        constant("'REPORT'", 1, 1),
        constant("PAGNBR", 1, 20),
        record("DETAIL"),
        field("ID", "3", "A", "", 1, 1, ""),
        field(
            "AMOUNT",
            &precision.to_string(),
            "S",
            &scale.to_string(),
            1,
            5,
            "",
        ),
        record("TOTAL"),
        constant("'T='", 1, 1),
        field(
            "GRAND",
            &total_precision.to_string(),
            "S",
            &scale.to_string(),
            1,
            5,
            "",
        ),
    ]
    .join("\n")
}

fn plan(lines: usize) -> ReportPlan {
    ReportPlan {
        size: PageSize::new(lines, 80).unwrap(),
        header: Some("HEADER".into()),
        detail: "DETAIL".into(),
        total: Some("TOTAL".into()),
        sums: vec![SumBinding {
            source: "AMOUNT".into(),
            target: "GRAND".into(),
        }],
    }
}

fn values(id: &str, amount: &str) -> Values {
    Values::from([("ID".into(), id.into()), ("AMOUNT".into(), amount.into())])
}

#[test]
fn actual_dds_example_has_three_formats_and_exact_two_page_report() {
    let definition = parse(include_str!("../examples/ordapp.dds")).unwrap();
    assert_eq!(
        definition
            .formats()
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["DETAIL", "HEADER", "TOTAL"]
    );
    assert_eq!(
        definition.formats()["DETAIL"].fields()[2].kind(),
        &DataType::Decimal {
            precision: 18,
            scale: 2
        }
    );
    let plan = ReportPlan {
        size: PageSize::new(8, 80).unwrap(),
        header: Some("HEADER".into()),
        detail: "DETAIL".into(),
        total: Some("TOTAL".into()),
        sums: vec![SumBinding {
            source: "NET".into(),
            target: "SUMNET".into(),
        }],
    };
    let rows = (1..=10)
        .map(|n| {
            Values::from([
                ("OID".into(), format!("O{n}")),
                ("CID".into(), "C1".into()),
                ("NET".into(), "0.10".into()),
            ])
        })
        .collect::<Vec<_>>();
    let report = render(&definition, &plan, &Values::new(), &rows).unwrap();
    assert_eq!(report.pages.len(), 2);
    assert_eq!(report.totals["SUMNET"], "1.00");
    assert_eq!(report.row_count, 10);
    assert_eq!(report.pages[0].lines[0].len(), 76);
    assert!(report.pages[0].lines[0].ends_with("   1"));
    assert!(report.pages[1].lines[0].ends_with("   2"));
    assert!(report.pages[0].lines[2].starts_with("O1 "));
    assert!(report.pages[1].lines[2].starts_with("O7 "));
    assert!(report.pages[1].lines[6].starts_with("TOTAL"));
    assert!(report.pages[1].lines[7].starts_with("Fin de muestra"));
    assert_eq!(report.text().matches('\x0c').count(), 1);
}

#[test]
fn constants_keep_doubled_apostrophes_and_output_fields_keep_source_positions() {
    let definition = parse(&[record("TEXT"), constant("'O''Brien'", 2, 3)].join("\n")).unwrap();
    let field = &definition.formats()["TEXT"].fields()[0];
    assert_eq!((field.name(), field.line(), field.column()), (None, 2, 3));
    assert_eq!(field.kind(), &DataType::Constant("O'Brien".into()));
}

#[test]
fn crlf_sequences_comments_and_output_usage_are_accepted() {
    let mut data = source(6, 2, 10).replace('\n', "\r\n").into_bytes();
    data[..5].copy_from_slice(b"00100");
    let mut data = String::from_utf8(data).unwrap();
    data.push_str("\r\n     A* comment");
    assert!(parse(&data).is_ok());
    let mut output = field("X", "1", "A", "", 1, 1, "").into_bytes();
    output[37] = b'O';
    assert!(parse(&(record("R") + "\n" + &String::from_utf8(output).unwrap())).is_ok());
}

#[test]
fn maximum_decimal_scale_and_character_width_are_retained() {
    let input = [
        record("DEC"),
        field("X", "31", "S", "31", 1, 1, ""),
        record("TEXT"),
        field("X", "255", "A", "", 255, 1, ""),
    ]
    .join("\n");
    let definition = parse(&input).unwrap();
    assert_eq!(definition.formats()["DEC"].width(), 34);
    assert_eq!(definition.formats()["TEXT"].width(), 255);
    assert_eq!(definition.formats()["TEXT"].height(), 255);
}

#[test]
fn unsupported_syntax_reports_the_source_line_and_column() {
    let cases = [
        (field("X", "5", "P", "2", 1, 1, ""), 35),
        (field("X", "5", "S", "2", 1, 1, "EDTCDE(J)"), 45),
        (constant("SKIPB(1)", 1, 1), 45),
        (field("X", "5", "A", "2", 1, 1, ""), 36),
    ];
    for (line, column) in cases {
        let diagnostic = parse(&(record("R") + "\n" + &line)).unwrap_err();
        assert_eq!(
            (diagnostic.line, diagnostic.column),
            (2, column),
            "{diagnostic}"
        );
    }
    let diagnostic = parse(&(record("R") + "SKIPB(1)")).unwrap_err();
    assert_eq!((diagnostic.line, diagnostic.column), (1, 45));
}

#[test]
fn indicators_references_and_reserved_columns_are_not_ignored() {
    for column in [7, 10, 16, 18, 29] {
        let mut line = field("X", "1", "A", "", 1, 1, "").into_bytes();
        line[column - 1] = b'X';
        let error = parse(&(record("R") + "\n" + &String::from_utf8(line).unwrap())).unwrap_err();
        assert_eq!((error.line, error.column), (2, column));
    }
}

#[test]
fn constants_require_only_the_literal_or_pagnbr_and_no_named_keywords() {
    for keyword in [
        "",
        "''",
        "'unclosed",
        "'A' TEXT('x')",
        "'A' 'B'",
        "PAGNBR EXTRA",
        "DFT('x')",
    ] {
        assert!(
            parse(&(record("R") + "\n" + &constant(keyword, 1, 1))).is_err(),
            "{keyword}"
        );
    }
    assert!(parse(&(record("R") + "\n" + &field("X", "4", "S", "0", 1, 1, "PAGNBR"))).is_err());
    assert!(parse(&(record("R") + "\n" + &field("", "4", "S", "0", 1, 1, "PAGNBR"))).is_err());
}

#[test]
fn malformed_positions_precisions_and_usage_are_rejected() {
    for line in [
        field("X", "0", "A", "", 1, 1, ""),
        field("X", "256", "A", "", 1, 1, ""),
        field("X", "0", "S", "0", 1, 1, ""),
        field("X", "32", "S", "0", 1, 1, ""),
        field("X", "2", "S", "3", 1, 1, ""),
        field("X", "2", "S", "", 1, 1, ""),
        field("X", "1", "A", "", 0, 1, ""),
        field("X", "1", "A", "", 1, 0, ""),
        field("X", "1", "A", "", 256, 1, ""),
        field("X", "2", "A", "", 1, 255, ""),
    ] {
        assert!(parse(&(record("R") + "\n" + &line)).is_err(), "{line}");
    }
    let mut line = field("X", "1", "A", "", 1, 1, "").into_bytes();
    line[37] = b'I';
    assert!(parse(&(record("R") + "\n" + &String::from_utf8(line).unwrap())).is_err());
}

#[test]
fn duplicate_names_empty_formats_and_fields_without_formats_are_rejected() {
    let one = field("X", "1", "A", "", 1, 1, "");
    for input in [
        String::new(),
        "     A* only comment".into(),
        one.clone(),
        record("R"),
        [record("R"), one.clone(), record("R"), one.clone()].join("\n"),
        [record("R"), one, field("X", "1", "A", "", 2, 1, "")].join("\n"),
        record("lower"),
    ] {
        assert!(parse(&input).is_err(), "{input}");
    }
    let error =
        parse(&[record("OK"), constant("'X'", 1, 1), record("EMPTY")].join("\n")).unwrap_err();
    assert_eq!((error.line, error.column), (3, 19));
}

#[test]
fn fields_cannot_overlap_including_reserved_decimal_sign_and_point() {
    for next in [constant("'X'", 1, 6), field("Y", "1", "A", "", 1, 1, "")] {
        assert!(
            parse(&[record("R"), field("X", "4", "S", "2", 1, 1, ""), next].join("\n")).is_err()
        );
    }
    assert!(
        parse(
            &[
                record("R"),
                field("X", "4", "S", "2", 1, 1, ""),
                constant("'X'", 1, 7)
            ]
            .join("\n")
        )
        .is_ok()
    );
}

#[test]
fn unsupported_bytes_long_lines_and_large_sources_are_rejected() {
    for input in [
        "     A* café".into(),
        "     A* tab\t".into(),
        "     A* control\x1b".into(),
        "     A* bare carriage return\r".into(),
        "x".repeat(133),
        " ".repeat(65537),
    ] {
        assert!(parse(&input).is_err());
    }
    let mut line = field("X", "1", "A", "", 1, 1, "").into_bytes();
    line[5] = b'B';
    assert_eq!(
        parse(&String::from_utf8(line).unwrap()).unwrap_err().column,
        6
    );
}

#[test]
fn independent_decimal_columns_keep_their_scales_and_total_targets() {
    let input = [
        record("D"),
        field("QTY", "5", "S", "0", 1, 1, ""),
        field("NET", "18", "S", "2", 1, 10, ""),
        record("T"),
        field("QSUM", "10", "S", "0", 1, 1, ""),
        field("NSUM", "31", "S", "2", 1, 15, ""),
    ]
    .join("\n");
    let definition = parse(&input).unwrap();
    let plan = ReportPlan {
        size: PageSize::new(3, 80).unwrap(),
        header: None,
        detail: "D".into(),
        total: Some("T".into()),
        sums: vec![
            SumBinding {
                source: "NET".into(),
                target: "NSUM".into(),
            },
            SumBinding {
                source: "QTY".into(),
                target: "QSUM".into(),
            },
        ],
    };
    let rows = [
        Values::from([("QTY".into(), "1".into()), ("NET".into(), "0.20".into())]),
        Values::from([("QTY".into(), "2".into()), ("NET".into(), "0.10".into())]),
    ];
    let report = render(&definition, &plan, &Values::new(), &rows).unwrap();
    assert_eq!(
        report.totals,
        Values::from([("NSUM".into(), "0.30".into()), ("QSUM".into(), "3".into())])
    );
    assert_eq!(report.pages.len(), 1);
    assert!(report.pages[0].lines[2].ends_with("0.30"));
}

#[test]
fn format_and_field_count_limits_are_enforced() {
    let formats = (0..32)
        .flat_map(|n| [record(&format!("R{n}")), constant("'X'", 1, 1)])
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(parse(&formats).unwrap().formats().len(), 32);
    assert!(parse(&(formats + "\n" + &record("EXTRA") + "\n" + &constant("'X'", 1, 1))).is_err());
    let fields = (0..128)
        .map(|n| field(&format!("F{n}"), "1", "A", "", 1, n + 1, ""))
        .collect::<Vec<_>>()
        .join("\n");
    let input = record("R") + "\n" + &fields;
    assert_eq!(parse(&input).unwrap().formats()["R"].fields().len(), 128);
    assert!(parse(&(input + "\n" + &field("EXTRA", "1", "A", "", 2, 1, ""))).is_err());
}

#[test]
fn decimal_totals_preserve_cents_beyond_binary64() {
    let definition = parse(&source(18, 2, 31)).unwrap();
    let report = render(
        &definition,
        &plan(6),
        &Values::new(),
        &[
            values("R1", "9999999999999999.99"),
            values("R2", "0.01"),
            values("R3", "0.20"),
        ],
    )
    .unwrap();
    assert_eq!(report.totals["GRAND"], "10000000000000000.20");
    assert!(report.text().contains("9999999999999999.99"));
    assert!(report.text().contains("10000000000000000.20"));
}

#[test]
fn thousand_and_one_small_amounts_do_not_accumulate_rounding_error() {
    let definition = parse(&source(4, 2, 31)).unwrap();
    let rows = vec![values("R", "0.01"); 1001];
    let report = render(&definition, &plan(66), &Values::new(), &rows).unwrap();
    assert_eq!(report.totals["GRAND"], "10.01");
    assert_eq!(report.row_count, 1001);
}

#[test]
fn negative_values_and_zero_scale_are_exact() {
    let definition = parse(&source(10, 0, 10)).unwrap();
    let report = render(
        &definition,
        &plan(5),
        &Values::new(),
        &[values("R1", "-20"), values("R2", "3")],
    )
    .unwrap();
    assert_eq!(report.totals["GRAND"], "-17");
    let definition = parse(&source(2, 2, 2)).unwrap();
    let report = render(
        &definition,
        &plan(4),
        &Values::new(),
        &[values("R1", "-0.99"), values("R2", "0.99")],
    )
    .unwrap();
    assert_eq!(report.totals["GRAND"], "0.00");
}

#[test]
fn thirty_one_fractional_digits_are_preserved() {
    let amount = "0.1234567890123456789012345678901";
    let definition = parse(&source(31, 31, 31)).unwrap();
    let report = render(
        &definition,
        &plan(3),
        &Values::new(),
        &[values("R", amount)],
    )
    .unwrap();
    assert_eq!(report.totals["GRAND"], amount);
}

#[test]
fn only_final_total_precision_is_checked_and_overflow_is_an_error() {
    let definition = parse(&source(3, 0, 2)).unwrap();
    assert_eq!(
        render(
            &definition,
            &plan(5),
            &Values::new(),
            &[values("R1", "99"), values("R2", "99"), values("R3", "-99")]
        )
        .unwrap()
        .totals["GRAND"],
        "99"
    );
    let error = render(
        &definition,
        &plan(4),
        &Values::new(),
        &[values("R1", "99"), values("R2", "1")],
    )
    .unwrap_err();
    assert!(error.to_string().contains("exceeds precision"));
}

#[test]
fn malformed_decimal_strings_are_not_rounded_or_coerced() {
    let definition = parse(&source(6, 2, 10)).unwrap();
    for amount in [
        "1", "1.0", "1.000", "01.00", "+1.00", "1e2", " 1.00", "1.00 ", "-0.00", ".01", "1,00",
        "NaN", "10000.00",
    ] {
        let error = render(
            &definition,
            &plan(3),
            &Values::new(),
            &[values("R1", amount)],
        )
        .unwrap_err();
        assert!(
            error.to_string().contains("row 1.AMOUNT"),
            "{amount}: {error}"
        );
    }
}

#[test]
fn missing_extra_and_oversized_text_fields_fail_with_context() {
    let definition = parse(&source(6, 2, 10)).unwrap();
    let missing = Values::from([("AMOUNT".into(), "1.00".into())]);
    let mut extra = values("R1", "1.00");
    extra.insert("UNKNOWN".into(), "x".into());
    for row in [
        missing,
        extra,
        values("LONG", "1.00"),
        values("é", "1.00"),
        values("A\n", "1.00"),
    ] {
        assert!(render(&definition, &plan(3), &Values::new(), &[row]).is_err());
    }
}

#[test]
fn invalid_last_row_rejects_the_whole_report_before_returning_any_page() {
    let definition = parse(&source(6, 2, 10)).unwrap();
    let rows = [vec![values("R", "1.00"); 20], vec![values("R", "1.001")]].concat();
    let error = render(&definition, &plan(3), &Values::new(), &rows).unwrap_err();
    assert!(error.to_string().contains("row 21.AMOUNT"));
}

#[test]
fn header_is_repeated_and_total_is_emitted_once_on_the_last_page() {
    let definition = parse(&source(6, 2, 10)).unwrap();
    let report = render(
        &definition,
        &plan(3),
        &Values::new(),
        &[
            values("A", "1.00"),
            values("B", "2.00"),
            values("C", "3.00"),
        ],
    )
    .unwrap();
    assert_eq!(report.pages.len(), 2);
    assert!(
        report
            .pages
            .iter()
            .all(|p| p.lines.len() == 3 && p.lines[0].starts_with("REPORT"))
    );
    assert!(report.pages[0].lines[1].starts_with('A'));
    assert!(report.pages[0].lines[2].starts_with('B'));
    assert!(report.pages[1].lines[1].starts_with('C'));
    assert!(report.pages[1].lines[2].starts_with("T="));
    assert_eq!(report.text().matches("T=").count(), 1);
}

#[test]
fn multiline_blocks_are_not_split_and_total_can_start_a_fresh_page() {
    let input = [source(6, 2, 10), constant("'END'", 2, 1)].join("\n");
    let definition = parse(&input).unwrap();
    let report = render(
        &definition,
        &plan(3),
        &Values::new(),
        &[values("A", "1.00"), values("B", "2.00")],
    )
    .unwrap();
    assert_eq!(report.pages.len(), 2);
    assert!(report.pages[1].lines[1].starts_with("T="));
    assert_eq!(report.pages[1].lines[2], "END");
    let input = [
        record("D"),
        field("X", "1", "A", "", 1, 1, ""),
        constant("'END'", 2, 1),
    ]
    .join("\n");
    let definition = parse(&input).unwrap();
    let plan = ReportPlan {
        size: PageSize::new(3, 5).unwrap(),
        header: None,
        detail: "D".into(),
        total: None,
        sums: vec![],
    };
    let rows = vec![Values::from([("X".into(), "A".into())]); 2];
    let report = render(&definition, &plan, &Values::new(), &rows).unwrap();
    assert_eq!(report.pages[0].lines, ["A", "END", ""]);
    assert_eq!(report.pages[1].lines, ["A", "END", ""]);
}

#[test]
fn full_final_page_does_not_add_a_blank_page() {
    let definition = parse(&source(6, 2, 10)).unwrap();
    let report = render(
        &definition,
        &plan(3),
        &Values::new(),
        &[values("R", "1.00")],
    )
    .unwrap();
    assert_eq!(report.pages.len(), 1);
    assert!(!report.text().contains('\x0c'));
    assert!(report.text().ends_with('\n'));
}

#[test]
fn empty_report_keeps_header_and_zero_total() {
    let definition = parse(&source(6, 2, 10)).unwrap();
    let report = render(&definition, &plan(3), &Values::new(), &[]).unwrap();
    assert_eq!(report.pages.len(), 1);
    assert_eq!(report.row_count, 0);
    assert_eq!(report.totals["GRAND"], "0.00");
    assert!(report.pages[0].lines[1].ends_with("0.00"));
}

#[test]
fn optional_header_and_total_allow_plain_record_blocks() {
    let definition = parse(&[record("D"), field("X", "3", "A", "", 1, 2, "")].join("\n")).unwrap();
    let plan = ReportPlan {
        size: PageSize::new(2, 4).unwrap(),
        header: None,
        detail: "D".into(),
        total: None,
        sums: vec![],
    };
    let rows = [Values::from([("X".into(), "A".into())])];
    let report = render(&definition, &plan, &Values::new(), &rows).unwrap();
    assert_eq!(report.pages[0].lines, [" A", ""]);
    assert!(report.totals.is_empty());
    assert_eq!(
        render(&definition, &plan, &Values::new(), &[])
            .unwrap()
            .pages
            .len(),
        1
    );
    assert!(
        render(
            &definition,
            &plan,
            &Values::from([("X".into(), "A".into())]),
            &rows
        )
        .is_err()
    );
}

#[test]
fn header_values_are_validated_and_reused_without_changing_row_order() {
    let input = [
        record("H"),
        field("TITLE", "6", "A", "", 1, 1, ""),
        record("D"),
        field("X", "1", "A", "", 1, 1, ""),
    ]
    .join("\n");
    let definition = parse(&input).unwrap();
    let plan = ReportPlan {
        size: PageSize::new(2, 6).unwrap(),
        header: Some("H".into()),
        detail: "D".into(),
        total: None,
        sums: vec![],
    };
    let rows = [
        Values::from([("X".into(), "B".into())]),
        Values::from([("X".into(), "A".into())]),
    ];
    assert!(render(&definition, &plan, &Values::new(), &rows).is_err());
    let report = render(
        &definition,
        &plan,
        &Values::from([("TITLE".into(), "Title".into())]),
        &rows,
    )
    .unwrap();
    assert_eq!(report.pages[0].lines, ["Title", "B"]);
    assert_eq!(report.pages[1].lines, ["Title", "A"]);
}

#[test]
fn unknown_formats_duplicate_roles_and_unfitting_blocks_are_errors() {
    let definition = parse(&source(6, 2, 10)).unwrap();
    let mut missing = plan(3);
    missing.detail = "MISSING".into();
    let mut repeated = plan(3);
    repeated.header = Some("DETAIL".into());
    let mut narrow = plan(3);
    narrow.size = PageSize::new(3, 5).unwrap();
    let short = plan(1);
    for plan in [missing, repeated, narrow, short] {
        assert!(render(&definition, &plan, &Values::new(), &[]).is_err());
    }
    for (lines, columns) in [(0, 80), (1, 0), (256, 80), (66, 256)] {
        assert!(PageSize::new(lines, columns).is_err());
    }
}

#[test]
fn sum_bindings_require_existing_numeric_fields_unique_targets_and_equal_scale() {
    let definition = parse(&source(6, 2, 10)).unwrap();
    for binding in [
        SumBinding {
            source: "ID".into(),
            target: "GRAND".into(),
        },
        SumBinding {
            source: "MISSING".into(),
            target: "GRAND".into(),
        },
        SumBinding {
            source: "AMOUNT".into(),
            target: "MISSING".into(),
        },
    ] {
        let mut plan = plan(3);
        plan.sums = vec![binding];
        assert!(render(&definition, &plan, &Values::new(), &[]).is_err());
    }
    let mut duplicate = plan(3);
    duplicate.sums.push(duplicate.sums[0].clone());
    assert!(render(&definition, &duplicate, &Values::new(), &[]).is_err());
    let mut no_total = plan(3);
    no_total.total = None;
    assert!(render(&definition, &no_total, &Values::new(), &[]).is_err());
    let mut no_sum = plan(3);
    no_sum.sums.clear();
    assert!(render(&definition, &no_sum, &Values::new(), &[]).is_err());
    let input = source(6, 2, 10).replace(
        &field("GRAND", "10", "S", "2", 1, 5, ""),
        &field("GRAND", "10", "S", "1", 1, 5, ""),
    );
    assert!(render(&parse(&input).unwrap(), &plan(3), &Values::new(), &[]).is_err());
}

#[test]
fn row_page_and_text_cell_limits_fail_without_silent_truncation() {
    let definition = parse(&source(6, 2, 10)).unwrap();
    assert!(
        render(
            &definition,
            &plan(66),
            &Values::new(),
            &vec![values("R", "1.00"); 10001]
        )
        .unwrap_err()
        .to_string()
        .contains("10000")
    );
    let definition = parse(&[record("D"), field("X", "1", "A", "", 1, 1, "")].join("\n")).unwrap();
    let mut plan = ReportPlan {
        size: PageSize::new(1, 1).unwrap(),
        header: None,
        detail: "D".into(),
        total: None,
        sums: vec![],
    };
    let rows = vec![Values::from([("X".into(), "A".into())]); 257];
    assert_eq!(
        render(&definition, &plan, &Values::new(), &rows[..256])
            .unwrap()
            .pages
            .len(),
        256
    );
    assert!(render(&definition, &plan, &Values::new(), &rows).is_err());
    let definition =
        parse(&[record("D"), field("X", "1", "A", "", 255, 1, "")].join("\n")).unwrap();
    plan.size = PageSize::new(255, 255).unwrap();
    assert!(
        render(&definition, &plan, &Values::new(), &rows[..17])
            .unwrap_err()
            .to_string()
            .contains("1048576")
    );
}

#[test]
fn repeated_rendering_is_deterministic_and_keeps_inputs_unchanged() {
    let definition = parse(&source(6, 2, 10)).unwrap();
    let rows = [values("R1", "0.10"), values("R2", "0.20")];
    let original = rows.clone();
    let first = render(&definition, &plan(3), &Values::new(), &rows).unwrap();
    let second = render(&definition, &plan(3), &Values::new(), &rows).unwrap();
    assert_eq!(first, second);
    assert_eq!(rows, original);
}

#[test]
fn typed_decimal_bridge_keeps_exact_coefficients_and_field_precision() {
    let definition = parse(&source(18, 2, 31)).unwrap();
    let amount = definition.formats()["DETAIL"]
        .fields()
        .iter()
        .find(|f| f.name() == Some("AMOUNT"))
        .unwrap();
    let coefficient = amount.decimal_value("9999999999999999.99").unwrap();
    assert_eq!(coefficient, 999999999999999999_i128);
    assert_eq!(
        amount.decimal_text(coefficient).unwrap(),
        "9999999999999999.99"
    );
    assert!(amount.decimal_text(coefficient + 1).is_err());
    assert!(amount.decimal_value("-0.00").is_err());
    assert_eq!(amount.decimal_text(0).unwrap(), "0.00");
}

#[test]
fn decimal_bridge_rejects_non_decimal_fields_and_extreme_coefficients() {
    let definition = parse(&source(6, 2, 10)).unwrap();
    let character = &definition.formats()["DETAIL"].fields()[0];
    assert!(character.decimal_value("1").is_err());
    assert!(character.decimal_text(1).is_err());
    for generated in definition.formats()["HEADER"].fields() {
        assert!(generated.decimal_text(1).is_err());
    }
    let amount = &definition.formats()["DETAIL"].fields()[1];
    assert!(amount.decimal_text(i128::MIN).is_err());
    assert!(amount.decimal_text(i128::MAX).is_err());
}

#[test]
fn plan_preflight_checks_static_contract_without_values_or_rendering() {
    let model = parse(&source(8, 2, 18)).unwrap();
    let good = plan(6);
    good.validate(&model).unwrap();
    let mut bad = good.clone();
    bad.total = None;
    assert!(bad.validate(&model).is_err());
    let mut bad = good.clone();
    bad.sums.clear();
    assert!(bad.validate(&model).is_err());
    let mut bad = good.clone();
    bad.sums[0].target = "MISSING".into();
    assert!(bad.validate(&model).is_err());
    let mut bad = good.clone();
    bad.size = PageSize::new(1, 80).unwrap();
    assert!(bad.validate(&model).is_err());
    let mut bad = good;
    bad.sums[0].source = "ID".into();
    assert!(bad.validate(&model).is_err());
}

#[test]
fn valid_structure_does_not_claim_produced_values_or_total_precision() {
    let model = parse(&source(8, 2, 3)).unwrap();
    let good = plan(6);
    good.validate(&model).unwrap();
    // Valid structure can still overflow the total once real values exist.
    let row = Values::from([("ID".into(), "A".into()), ("AMOUNT".into(), "99.99".into())]);
    assert!(render(&model, &good, &Values::new(), &[row]).is_err());
}
