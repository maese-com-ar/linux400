use l400_dspf::{
    DataType, DisplayPlan, Event, Outcome, Record, ScreenSize, Session, SubfilePlan, Target, Usage,
    Values, parse,
};

fn put(line: &mut [u8], start: usize, width: usize, text: &str, right: bool) {
    assert!(text.len() <= width);
    let start = start - 1 + if right { width - text.len() } else { 0 };
    line[start..start + text.len()].copy_from_slice(text.as_bytes());
}
fn record(name: &str) -> String {
    let mut line = vec![b' '; 44];
    line[5] = b'A';
    line[16] = b'R';
    put(&mut line, 19, 10, name, false);
    String::from_utf8(line).unwrap().trim_end().into()
}
fn field(
    name: &str,
    ty: (&str, &str, &str),
    usage: &str,
    pos: (usize, usize),
    keyword: &str,
) -> String {
    let mut line = vec![b' '; 44];
    line[5] = b'A';
    put(&mut line, 19, 10, name, false);
    put(&mut line, 30, 5, ty.0, true);
    put(&mut line, 35, 1, ty.1, false);
    put(&mut line, 36, 2, ty.2, true);
    put(&mut line, 38, 1, usage, false);
    put(&mut line, 39, 3, &pos.0.to_string(), true);
    put(&mut line, 42, 3, &pos.1.to_string(), true);
    String::from_utf8(line).unwrap() + keyword
}
fn text(name: &str, width: usize, usage: &str, row: usize, col: usize) -> String {
    field(name, (&width.to_string(), "A", ""), usage, (row, col), "")
}
fn decimal(name: &str, p: usize, s: usize, usage: &str, row: usize, col: usize) -> String {
    field(
        name,
        (&p.to_string(), "S", &s.to_string()),
        usage,
        (row, col),
        "",
    )
}
fn literal(value: &str, row: usize, col: usize) -> String {
    field("", ("", "", ""), "", (row, col), value)
}
fn source() -> String {
    [
        record("FORM"),
        literal("'Example'", 1, 1),
        text("TITLE", 4, "O", 2, 1),
        text("NAME", 8, "B", 3, 1),
        decimal("NUMBER", 6, 2, "I", 3, 20),
        record("ROW"),
        text("ID", 5, "O", 1, 1),
        text("OPT", 2, "I", 1, 10),
        decimal("NET", 18, 2, "B", 1, 20),
    ]
    .join("\n")
}
fn plan() -> DisplayPlan {
    DisplayPlan {
        size: ScreenSize::new(24, 80).unwrap(),
        format: "FORM".into(),
        subfile: Some(SubfilePlan {
            format: "ROW".into(),
            first_line: 6,
            page_size: 2,
            capacity: 20,
        }),
    }
}
fn values() -> Values {
    Values::from([
        ("TITLE".into(), "View".into()),
        ("NAME".into(), "Same".into()),
        ("NUMBER".into(), "".into()),
    ])
}
fn rows(n: usize) -> Vec<Record> {
    (1..=n)
        .map(|n| Record {
            id: format!("R{n}"),
            values: Values::from([
                ("ID".into(), format!("R{n}")),
                ("OPT".into(), "".into()),
                ("NET".into(), "0.10".into()),
            ]),
        })
        .collect()
}
fn target(id: &str, name: &str) -> Target {
    Target::Subfile {
        id: id.into(),
        field: name.into(),
    }
}
fn focused(session: &Session<'_>) -> Option<Target> {
    session
        .render()
        .regions
        .iter()
        .find(|r| r.focused)
        .map(|r| r.target.clone())
}
fn finish_number(session: &mut Session<'_>) {
    session
        .replace_input(&Target::Field("NUMBER".into()), "0.00")
        .unwrap();
}

#[test]
fn example_format_drives_a_real_two_page_in_memory_interaction() {
    let definition = parse(include_str!("../examples/ordapp.dds")).unwrap();
    let plan = DisplayPlan {
        size: ScreenSize::new(24, 80).unwrap(),
        format: "SEARCH".into(),
        subfile: Some(SubfilePlan {
            format: "ITEM".into(),
            first_line: 6,
            page_size: 5,
            capacity: 20,
        }),
    };
    let data = (1..=7)
        .map(|n| Record {
            id: format!("A{n}"),
            values: Values::from([
                ("ID".into(), format!("A{n}")),
                ("NAME".into(), "Same".into()),
                ("PRICE".into(), "0.10".into()),
                ("OPT".into(), "".into()),
            ]),
        })
        .collect();
    let mut session = Session::new(
        &definition,
        plan,
        Values::from([("NAME".into(), "Same".into())]),
        data,
    )
    .unwrap();
    assert_eq!((session.render().page, session.render().pages), (1, 2));
    session.event(Event::PageDown).unwrap();
    session.event(Event::Tab).unwrap();
    assert_eq!(focused(&session), Some(target("A6", "OPT")));
    session.event(Event::Replace("5".into())).unwrap();
    let frame = session.render();
    assert_eq!(frame.selected_id.as_deref(), Some("A6"));
    assert_eq!((frame.page, frame.pages), (2, 2));
    assert!(frame.lines[5].starts_with("A6"));
    assert!(frame.lines[6].starts_with("A7"));
    assert_eq!(frame.lines[5].as_bytes()[57], b'5');
    let Outcome::Submit(data) = session.event(Event::Enter).unwrap() else {
        panic!("valid submission")
    };
    assert_eq!(data.rows[5].values["OPT"], "5");
    assert_eq!(data.rows.len(), 7);
}

#[test]
fn explicit_display_usages_and_common_decimal_types_are_retained() {
    let definition = parse(&source()).unwrap();
    let fields = definition.formats()["FORM"].fields();
    assert_eq!(fields[0].usage(), Usage::Output);
    assert_eq!(fields[1].usage(), Usage::Output);
    assert_eq!(fields[2].usage(), Usage::Both);
    assert_eq!(fields[3].usage(), Usage::Input);
    assert_eq!(
        fields[3].kind(),
        &DataType::Decimal {
            precision: 6,
            scale: 2
        }
    );
    assert_eq!(fields[3].width(), 8);
}

#[test]
fn missing_or_unknown_usage_has_an_exact_source_diagnostic() {
    for mode in ["", "Z"] {
        let error = parse(&[record("R"), text("X", 1, mode, 1, 1)].join("\n")).unwrap_err();
        assert_eq!((error.line, error.column), (2, 38));
        assert!(error.message.contains("I, O or B"));
    }
}

#[test]
fn short_right_padded_lines_cannot_bypass_usage_tracking() {
    let mut input = text("X", 1, "I", 1, 1).into_bytes();
    input[41] = b'1';
    input[42] = b' ';
    input[43] = b' ';
    let input = String::from_utf8(input).unwrap().trim_end().to_owned();
    assert_eq!(input.len(), 42);
    let definition = parse(&(record("R") + "\n" + &input)).unwrap();
    assert_eq!(definition.formats()["R"].fields()[0].usage(), Usage::Input);
}

#[test]
fn unsupported_ibm_keywords_and_printer_fields_are_rejected() {
    for keyword in [
        "SFL",
        "SFLCTL(ROW)",
        "SFLPAG(2)",
        "SFLSIZ(20)",
        "CF03(03)",
        "EXFMT",
        "PAGNBR",
    ] {
        assert!(
            parse(&[record("R"), literal(keyword, 1, 1)].join("\n")).is_err(),
            "{keyword}"
        );
    }
    assert!(parse(&(format!("{:<44}", record("R")) + "SFL")).is_err());
}

#[test]
fn shared_source_limits_comments_and_fixed_column_rejections_apply() {
    let valid = (source() + "\n     A* comment").replace('\n', "\r\n");
    assert!(parse(&valid).is_ok());
    for input in [
        " ".repeat(65537),
        "     A* café".into(),
        "     A* tab\t".into(),
        "x".repeat(133),
        record("R"),
    ] {
        assert!(parse(&input).is_err());
    }
    let mut line = text("X", 1, "I", 1, 1).into_bytes();
    line[8] = b'1';
    let error = parse(&(record("R") + "\n" + &String::from_utf8(line).unwrap())).unwrap_err();
    assert_eq!((error.line, error.column), (2, 9));
    assert!(
        parse(
            &[
                record("R"),
                text("X", 2, "O", 1, 1),
                text("Y", 1, "I", 1, 2)
            ]
            .join("\n")
        )
        .is_err()
    );
}

#[test]
fn both_supported_screen_sizes_produce_exact_dimension_images() {
    let definition = parse(&source()).unwrap();
    for (lines, columns) in [(24, 80), (27, 132)] {
        let mut plan = plan();
        plan.size = ScreenSize::new(lines, columns).unwrap();
        let session = Session::new(&definition, plan, values(), rows(3)).unwrap();
        let frame = session.render();
        assert_eq!(frame.lines.len(), lines);
        assert!(
            frame
                .lines
                .iter()
                .all(|r| r.len() == columns && r.is_ascii())
        );
        assert!(frame.lines.iter().all(|r| !r.contains('\x1b')));
        assert!(frame.lines[0].starts_with("Example"));
    }
    for size in [(0, 80), (24, 79), (27, 80), (25, 132)] {
        assert!(ScreenSize::new(size.0, size.1).is_err());
    }
}

#[test]
fn invalid_plan_geometry_and_roles_fail_before_a_session_is_created() {
    let definition = parse(&source()).unwrap();
    let mut cases = Vec::new();
    let mut p = plan();
    p.format = "UNKNOWN".into();
    cases.push(p);
    let mut p = plan();
    p.subfile.as_mut().unwrap().format = "UNKNOWN".into();
    cases.push(p);
    let mut p = plan();
    p.subfile.as_mut().unwrap().format = "FORM".into();
    cases.push(p);
    for (first, size, capacity) in [
        (0, 2, 20),
        (25, 2, 20),
        (23, 3, 20),
        (6, 0, 20),
        (6, 21, 20),
        (6, 2, 0),
        (6, 2, 4097),
        (3, 2, 20),
    ] {
        let mut p = plan();
        let sub = p.subfile.as_mut().unwrap();
        sub.first_line = first;
        sub.page_size = size;
        sub.capacity = capacity;
        cases.push(p);
    }
    for p in cases {
        assert!(Session::new(&definition, p, values(), rows(3)).is_err());
    }
    let too_wide = parse(&[record("R"), text("X", 81, "O", 1, 1)].join("\n")).unwrap();
    let p = DisplayPlan {
        size: ScreenSize::new(24, 80).unwrap(),
        format: "R".into(),
        subfile: None,
    };
    assert!(
        Session::new(
            &too_wide,
            p,
            Values::from([("X".into(), "".into())]),
            vec![]
        )
        .is_err()
    );
}

#[test]
fn row_ids_capacity_and_initial_field_maps_are_validated() {
    let definition = parse(&source()).unwrap();
    let mut duplicate = rows(2);
    duplicate[1].id = "R1".into();
    let mut invalid = rows(1);
    invalid[0].id = "bad".into();
    let mut empty = rows(1);
    empty[0].id.clear();
    let mut missing = rows(1);
    missing[0].values.remove("NET");
    for data in [duplicate, invalid, empty, missing, rows(21)] {
        assert!(Session::new(&definition, plan(), values(), data).is_err());
    }
    let mut missing = values();
    missing.remove("NAME");
    let mut extra = values();
    extra.insert("UNKNOWN".into(), "x".into());
    for data in [missing, extra] {
        assert!(Session::new(&definition, plan(), data, vec![]).is_err());
    }
}

#[test]
fn input_only_decimals_can_start_blank_but_output_and_both_must_be_valid() {
    let definition = parse(&source()).unwrap();
    assert!(Session::new(&definition, plan(), values(), rows(1)).is_ok());
    let mut bad = rows(1);
    bad[0].values.insert("NET".into(), "".into());
    assert!(Session::new(&definition, plan(), values(), bad).is_err());
    let mut bad = values();
    bad.insert("TITLE".into(), "longer".into());
    assert!(Session::new(&definition, plan(), bad, vec![]).is_err());
    let mut bad = values();
    bad.insert("NUMBER".into(), "\x1b".into());
    assert!(Session::new(&definition, plan(), bad, vec![]).is_err());
}

#[test]
fn tab_and_backtab_skip_output_and_cycle_through_the_selected_row() {
    let definition = parse(&source()).unwrap();
    let mut session = Session::new(&definition, plan(), values(), rows(3)).unwrap();
    let sequence = [
        Target::Field("NAME".into()),
        Target::Field("NUMBER".into()),
        target("R1", "OPT"),
        target("R1", "NET"),
    ];
    for expected in &sequence {
        assert_eq!(focused(&session).as_ref(), Some(expected));
        session.event(Event::Tab).unwrap();
    }
    assert_eq!(focused(&session), Some(sequence[0].clone()));
    session.event(Event::BackTab).unwrap();
    assert_eq!(focused(&session), Some(sequence[3].clone()));
}

#[test]
fn output_or_missing_targets_are_rejected_without_changing_the_frame() {
    let definition = parse(&source()).unwrap();
    let mut session = Session::new(&definition, plan(), values(), rows(3)).unwrap();
    for target in [
        Target::Field("TITLE".into()),
        Target::Field("UNKNOWN".into()),
        target("R1", "ID"),
        target("R9", "OPT"),
    ] {
        let before = session.render();
        assert!(session.replace_input(&target, "x").is_err());
        assert_eq!(session.render(), before);
        assert!(session.focus(target).is_err());
        assert_eq!(session.render(), before);
    }
}

#[test]
fn append_backspace_and_overflow_have_explicit_non_truncating_behavior() {
    let definition = parse(&source()).unwrap();
    let mut session = Session::new(&definition, plan(), values(), rows(1)).unwrap();
    session.event(Event::Replace("".into())).unwrap();
    session.event(Event::Backspace).unwrap();
    session.event(Event::Character('A')).unwrap();
    session.event(Event::Character(' ')).unwrap();
    session.event(Event::Character('B')).unwrap();
    session.event(Event::Backspace).unwrap();
    assert!(session.render().lines[2].starts_with("A "));
    session.event(Event::Replace("12345678".into())).unwrap();
    for event in [
        Event::Character('9'),
        Event::Character('é'),
        Event::Character('\n'),
        Event::Replace("x".repeat(9)),
    ] {
        let before = session.render();
        assert!(session.event(event).is_err());
        assert_eq!(session.render(), before);
    }
}

#[test]
fn an_incomplete_decimal_is_a_draft_until_enter_and_can_be_corrected() {
    let definition = parse(&source()).unwrap();
    let mut session = Session::new(&definition, plan(), values(), vec![]).unwrap();
    session.focus(Target::Field("NUMBER".into())).unwrap();
    session.event(Event::Replace("-".into())).unwrap();
    let Outcome::ValidationErrors(errors) = session.event(Event::Enter).unwrap() else {
        panic!("expected input error")
    };
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].target, Target::Field("NUMBER".into()));
    assert!(errors[0].message.contains("canonical decimal"));
    assert!(!session.render().closed);
    assert!(
        session
            .render()
            .regions
            .iter()
            .any(|r| r.invalid && r.focused)
    );
    session.event(Event::Replace("-1.20".into())).unwrap();
    let Outcome::Submit(data) = session.event(Event::Enter).unwrap() else {
        panic!("corrected input")
    };
    assert_eq!(data.values["NUMBER"], "-1.20");
}

#[test]
fn errors_on_other_pages_are_validated_and_focus_moves_to_the_first_error() {
    let definition = parse(&source()).unwrap();
    let mut session = Session::new(&definition, plan(), values(), rows(5)).unwrap();
    finish_number(&mut session);
    session
        .replace_input(&target("R1", "NET"), "1.001")
        .unwrap();
    session
        .replace_input(&target("R5", "NET"), "-0.00")
        .unwrap();
    session.event(Event::End).unwrap();
    assert_eq!(session.render().page, 3);
    let Outcome::ValidationErrors(errors) = session.event(Event::Enter).unwrap() else {
        panic!("off-page errors")
    };
    assert_eq!(errors.len(), 2);
    assert_eq!(errors[0].target, target("R1", "NET"));
    assert_eq!(session.render().page, 1);
    assert_eq!(focused(&session), Some(target("R1", "NET")));
    session.event(Event::Replace("1.00".into())).unwrap();
    let Outcome::ValidationErrors(errors) = session.event(Event::Enter).unwrap() else {
        panic!("remaining error")
    };
    assert_eq!(errors[0].target, target("R5", "NET"));
    assert_eq!(session.render().page, 3);
}

#[test]
fn exact_large_decimal_input_is_never_converted_to_binary_floating_point() {
    let definition = parse(&source()).unwrap();
    let mut session = Session::new(&definition, plan(), values(), rows(1)).unwrap();
    finish_number(&mut session);
    session
        .replace_input(&target("R1", "NET"), "9999999999999999.99")
        .unwrap();
    assert!(session.render().lines[5].contains("9999999999999999.99"));
    let Outcome::Submit(data) = session.event(Event::Enter).unwrap() else {
        panic!("exact data")
    };
    assert_eq!(data.rows[0].values["NET"], "9999999999999999.99");
}

#[test]
fn row_navigation_clamps_without_wrapping_and_keeps_static_focus() {
    let definition = parse(&source()).unwrap();
    let mut session = Session::new(&definition, plan(), values(), rows(5)).unwrap();
    session.event(Event::Up).unwrap();
    assert_eq!(session.render().selected_id.as_deref(), Some("R1"));
    session.event(Event::PageDown).unwrap();
    assert_eq!(
        (
            session.render().page,
            session.render().selected_id.as_deref()
        ),
        (2, Some("R3"))
    );
    assert_eq!(focused(&session), Some(Target::Field("NAME".into())));
    session.event(Event::PageDown).unwrap();
    session.event(Event::Down).unwrap();
    assert_eq!(session.render().selected_id.as_deref(), Some("R5"));
    session.event(Event::PageUp).unwrap();
    assert_eq!(session.render().selected_id.as_deref(), Some("R3"));
    session.event(Event::Home).unwrap();
    assert_eq!(session.render().page, 1);
    session.event(Event::End).unwrap();
    assert_eq!(session.render().page, 3);
}

#[test]
fn focused_row_field_follows_selection_and_edits_remain_attached_to_ids() {
    let definition = parse(&source()).unwrap();
    let mut session = Session::new(&definition, plan(), values(), rows(5)).unwrap();
    finish_number(&mut session);
    session.focus(target("R1", "OPT")).unwrap();
    session.event(Event::Replace("5".into())).unwrap();
    session.event(Event::PageDown).unwrap();
    assert_eq!(focused(&session), Some(target("R3", "OPT")));
    session.event(Event::Replace("2".into())).unwrap();
    session.event(Event::Home).unwrap();
    assert_eq!(session.render().lines[5].as_bytes()[9], b'5');
    let Outcome::Submit(data) = session.event(Event::Enter).unwrap() else {
        panic!("drafts")
    };
    assert_eq!(data.rows[0].values["OPT"], "5");
    assert_eq!(data.rows[2].values["OPT"], "2");
    assert_eq!(
        data.rows.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
        ["R1", "R2", "R3", "R4", "R5"]
    );
}

#[test]
fn empty_subfiles_have_no_invented_selection_or_row_and_navigation_is_stable() {
    let definition = parse(&source()).unwrap();
    let mut session = Session::new(&definition, plan(), values(), vec![]).unwrap();
    finish_number(&mut session);
    for event in [
        Event::Up,
        Event::Down,
        Event::PageUp,
        Event::PageDown,
        Event::Home,
        Event::End,
    ] {
        session.event(event).unwrap();
    }
    let frame = session.render();
    assert_eq!((frame.page, frame.pages, frame.selected_id), (0, 0, None));
    assert!(
        frame
            .regions
            .iter()
            .all(|r| matches!(r.target, Target::Field(_)))
    );
    let Outcome::Submit(data) = session.event(Event::Enter).unwrap() else {
        panic!("empty")
    };
    assert!(data.rows.is_empty());
}

#[test]
fn no_subfile_rejects_rows_and_row_navigation_but_accepts_plain_form_input() {
    let definition = parse(&source()).unwrap();
    let mut p = plan();
    p.subfile = None;
    assert!(Session::new(&definition, p.clone(), values(), rows(1)).is_err());
    let mut session = Session::new(&definition, p, values(), vec![]).unwrap();
    let before = session.render();
    assert!(session.event(Event::Down).is_err());
    assert_eq!(session.render(), before);
    finish_number(&mut session);
    assert!(matches!(
        session.event(Event::Enter).unwrap(),
        Outcome::Submit(_)
    ));
}

#[test]
fn multiline_subfile_records_are_kept_as_complete_blocks() {
    let input = [source(), literal("'second line'", 2, 1)].join("\n");
    let definition = parse(&input).unwrap();
    let mut session = Session::new(&definition, plan(), values(), rows(3)).unwrap();
    let first = session.render();
    assert!(first.lines[5].starts_with("R1"));
    assert!(first.lines[6].starts_with("second line"));
    assert!(first.lines[7].starts_with("R2"));
    assert!(first.lines[8].starts_with("second line"));
    session.event(Event::PageDown).unwrap();
    assert!(session.render().lines[5].starts_with("R3"));
    assert!(session.render().lines[7].trim().is_empty());
}

#[test]
fn f3_and_f12_discard_drafts_and_closed_sessions_cannot_submit_again() {
    let definition = parse(&source()).unwrap();
    for (key, expected) in [(3, Outcome::Exit), (12, Outcome::Cancel)] {
        let original = values();
        let original_rows = rows(1);
        let mut session =
            Session::new(&definition, plan(), original.clone(), original_rows.clone()).unwrap();
        session.event(Event::Replace("Changed".into())).unwrap();
        session.replace_input(&target("R1", "OPT"), "5").unwrap();
        assert_eq!(session.event(Event::Function(key)).unwrap(), expected);
        let frame = session.render();
        assert!(frame.closed);
        assert_eq!(frame.cursor, None);
        assert!(frame.lines[2].starts_with("Same"));
        assert_eq!(frame.lines[5].as_bytes()[9], b' ');
        assert!(session.event(Event::Enter).is_err());
        assert!(
            session
                .replace_input(&Target::Field("NAME".into()), "x")
                .is_err()
        );
        assert_eq!(original["NAME"], "Same");
        assert_eq!(original_rows[0].values["OPT"], "");
    }
}

#[test]
fn successful_submission_closes_the_session_and_preserves_output_fields() {
    let definition = parse(&source()).unwrap();
    let mut session = Session::new(&definition, plan(), values(), rows(1)).unwrap();
    finish_number(&mut session);
    session.event(Event::Replace("Edited".into())).unwrap();
    let Outcome::Submit(data) = session.event(Event::Enter).unwrap() else {
        panic!("submission")
    };
    assert_eq!(data.values["NAME"], "Edited");
    assert_eq!(data.values["TITLE"], "View");
    assert_eq!(data.rows[0].values["ID"], "R1");
    assert!(session.event(Event::Enter).is_err());
    assert!(session.event(Event::Tab).is_err());
}

#[test]
fn unsupported_keys_do_not_change_the_screen_or_drafts() {
    let definition = parse(&source()).unwrap();
    let mut session = Session::new(&definition, plan(), values(), rows(1)).unwrap();
    for key in [0, 2, 4, 24, 255] {
        let before = session.render();
        assert!(session.event(Event::Function(key)).is_err());
        assert_eq!(session.render(), before);
    }
}

#[test]
fn focus_by_id_moves_to_its_page_and_numeric_cursor_tracks_right_alignment() {
    let definition = parse(&source()).unwrap();
    let mut session = Session::new(&definition, plan(), values(), rows(5)).unwrap();
    session.focus(target("R5", "NET")).unwrap();
    let frame = session.render();
    assert_eq!(frame.page, 3);
    assert_eq!(frame.cursor, Some((6, 39)));
    session.focus(Target::Field("NAME".into())).unwrap();
    assert_eq!(session.render().cursor, Some((3, 5)));
}

#[test]
fn f1_help_is_contextual_and_does_not_mutate_the_model() {
    let definition = parse(&source()).unwrap();
    let mut session = Session::new(&definition, plan(), values(), rows(1)).unwrap();
    let before = session.render();
    let Outcome::Help { message, .. } = session.event(Event::Function(1)).unwrap() else {
        panic!("help")
    };
    assert!(message.contains("8 characters"));
    assert_eq!(session.render(), before);
    session.focus(Target::Field("NUMBER".into())).unwrap();
    let before = session.render();
    let Outcome::Help { message, .. } = session.event(Event::Function(1)).unwrap() else {
        panic!("help")
    };
    assert!(message.contains("(6,2)"));
    assert_eq!(session.render(), before);
}

#[test]
fn read_only_forms_have_no_fake_focus_and_can_return_unchanged_values() {
    let definition = parse(&[record("R"), text("X", 3, "O", 1, 1)].join("\n")).unwrap();
    let p = DisplayPlan {
        size: ScreenSize::new(24, 80).unwrap(),
        format: "R".into(),
        subfile: None,
    };
    let mut session = Session::new(
        &definition,
        p,
        Values::from([("X".into(), "ABC".into())]),
        vec![],
    )
    .unwrap();
    assert_eq!(focused(&session), None);
    session.event(Event::Tab).unwrap();
    assert!(session.event(Event::Character('X')).is_err());
    let Outcome::Help { message, .. } = session.event(Event::Function(1)).unwrap() else {
        panic!("help")
    };
    assert!(message.contains("F12"));
    let Outcome::Submit(data) = session.event(Event::Enter).unwrap() else {
        panic!("read only")
    };
    assert_eq!(data.values["X"], "ABC");
}

#[test]
fn full_capacity_can_be_navigated_without_truncation() {
    let input = [
        record("F"),
        literal("'list'", 1, 1),
        record("R"),
        text("ID", 10, "O", 1, 1),
    ]
    .join("\n");
    let definition = parse(&input).unwrap();
    let p = DisplayPlan {
        size: ScreenSize::new(24, 80).unwrap(),
        format: "F".into(),
        subfile: Some(SubfilePlan {
            format: "R".into(),
            first_line: 3,
            page_size: 10,
            capacity: 4096,
        }),
    };
    let data = (0..4096)
        .map(|n| Record {
            id: format!("R{n}"),
            values: Values::from([("ID".into(), format!("R{n}"))]),
        })
        .collect();
    let mut session = Session::new(&definition, p, Values::new(), data).unwrap();
    session.event(Event::End).unwrap();
    let frame = session.render();
    assert_eq!((frame.page, frame.pages), (410, 410));
    assert_eq!(frame.selected_id.as_deref(), Some("R4095"));
    let Outcome::Submit(data) = session.event(Event::Enter).unwrap() else {
        panic!("complete rows")
    };
    assert_eq!(data.rows.len(), 4096);
}

#[test]
fn aggregate_named_value_budget_is_checked_before_copying_record_data() {
    for count in [16, 17] {
        let mut input = vec![record("F"), literal("'list'", 1, 1), record("R")];
        let mut row = Values::new();
        for n in 0..count {
            let name = format!("F{n}");
            input.push(text(&name, 1, "I", 1, n + 1));
            row.insert(name, "X".into());
        }
        let definition = parse(&input.join("\n")).unwrap();
        let plan = DisplayPlan {
            size: ScreenSize::new(24, 80).unwrap(),
            format: "F".into(),
            subfile: Some(SubfilePlan {
                format: "R".into(),
                first_line: 3,
                page_size: 10,
                capacity: 4096,
            }),
        };
        let rows = (0..4096)
            .map(|n| Record {
                id: format!("R{n}"),
                values: row.clone(),
            })
            .collect();
        let result = Session::new(&definition, plan, Values::new(), rows);
        if count == 16 {
            assert!(result.is_ok());
        } else {
            assert!(result.err().unwrap().to_string().contains("65536"));
        }
    }
}

#[test]
fn application_validation_runs_before_close_and_keeps_drafts_on_rejection() {
    let definition = parse(&source()).unwrap();
    let mut session = Session::new(&definition, plan(), values(), rows(1)).unwrap();
    finish_number(&mut session);
    let mut calls = 0;
    let result = session
        .submit_with(|candidate| {
            calls += 1;
            assert_eq!(candidate.values["NAME"], "Same");
            assert_eq!(candidate.rows[0].id, "R1");
            Ok(vec![l400_dspf::FieldError {
                target: Target::Field("NAME".into()),
                message: "Choose a different name".into(),
            }])
        })
        .unwrap();
    assert_eq!(calls, 1);
    assert!(matches!(result, Outcome::ValidationErrors(_)));
    assert!(!session.render().closed);
    assert_eq!(focused(&session), Some(Target::Field("NAME".into())));
    session.event(Event::Replace("Other".into())).unwrap();
    let Outcome::Submit(candidate) = session.submit_with(|_| Ok(vec![])).unwrap() else {
        panic!("corrected candidate")
    };
    assert_eq!(candidate.values["NAME"], "Other");
}

#[test]
fn typed_errors_prevent_application_validation_from_running() {
    let definition = parse(&source()).unwrap();
    let mut session = Session::new(&definition, plan(), values(), rows(1)).unwrap();
    let result = session
        .submit_with(|_| panic!("Typed values must pass first"))
        .unwrap();
    assert!(matches!(result, Outcome::ValidationErrors(_)));
    assert!(!session.render().closed);
}

#[test]
fn application_failure_preserves_the_open_form_and_current_drafts() {
    let definition = parse(&source()).unwrap();
    let mut session = Session::new(&definition, plan(), values(), rows(1)).unwrap();
    finish_number(&mut session);
    let before = session.render();
    assert!(
        session
            .submit_with(|_| Err(l400_dspf::DisplayError("Invalid report binding".into())))
            .is_err()
    );
    assert_eq!(session.render(), before);
    session.event(Event::Replace("Changed".into())).unwrap();
    assert!(!session.render().closed);
}

#[test]
fn application_errors_must_reference_editable_fields_with_valid_messages() {
    let definition = parse(&source()).unwrap();
    let mut session = Session::new(&definition, plan(), values(), rows(1)).unwrap();
    finish_number(&mut session);
    let mut cases = Vec::new();
    for target in [
        Target::Field("TITLE".into()),
        Target::Field("MISSING".into()),
    ] {
        cases.push(vec![l400_dspf::FieldError {
            target,
            message: "Error".into(),
        }]);
    }
    for message in [
        "".into(),
        "x".repeat(257),
        "é".into(),
        "bad\nmessage".into(),
    ] {
        cases.push(vec![l400_dspf::FieldError {
            target: Target::Field("NAME".into()),
            message,
        }]);
    }
    let duplicate = l400_dspf::FieldError {
        target: Target::Field("NAME".into()),
        message: "Error".into(),
    };
    cases.push(vec![duplicate.clone(), duplicate]);
    for errors in cases {
        let before = session.render();
        assert!(session.submit_with(|_| Ok(errors)).is_err());
        assert_eq!(session.render(), before);
    }
}

#[test]
fn successful_application_validation_returns_the_actual_candidate_once() {
    let definition = parse(&source()).unwrap();
    let mut session = Session::new(&definition, plan(), values(), rows(1)).unwrap();
    finish_number(&mut session);
    let Outcome::Submit(candidate) = session
        .submit_with(|c| {
            assert_eq!(c.rows[0].values["NET"], "0.10");
            Ok(vec![])
        })
        .unwrap()
    else {
        panic!("validated candidate")
    };
    assert_eq!(candidate.values["TITLE"], "View");
    assert!(session.render().closed);
    assert!(
        session
            .submit_with(|_| panic!("Closed form must not call validator"))
            .is_err()
    );
}

#[test]
fn application_errors_can_focus_an_off_page_row_without_losing_other_edits() {
    let definition = parse(&source()).unwrap();
    let mut session = Session::new(&definition, plan(), values(), rows(5)).unwrap();
    finish_number(&mut session);
    session.replace_input(&target("R1", "NET"), "1.10").unwrap();
    let result = session
        .submit_with(|_| {
            Ok(vec![l400_dspf::FieldError {
                target: target("R5", "NET"),
                message: "Choose another amount".into(),
            }])
        })
        .unwrap();
    assert!(matches!(result, Outcome::ValidationErrors(_)));
    assert_eq!(session.render().page, 3);
    assert_eq!(focused(&session), Some(target("R5", "NET")));
    let Outcome::Submit(candidate) = session.submit_with(|_| Ok(vec![])).unwrap() else {
        panic!("accepted")
    };
    assert_eq!(candidate.rows[0].values["NET"], "1.10");
}

#[test]
fn field_editing_repositions_without_submission_and_preserves_other_rows() {
    let definition = parse(&source()).unwrap();
    for size in [(24, 80), (27, 132)] {
        let p = DisplayPlan {
            size: ScreenSize::new(size.0, size.1).unwrap(),
            ..plan()
        };
        let mut form = Session::new(&definition, p, values(), rows(2)).unwrap();
        assert_eq!(form.render().cursor, Some((3, 5)));
        for event in [
            Event::Left,
            Event::Left,
            Event::Character('v'),
            Event::Delete,
            Event::Insert,
            Event::Left,
            Event::Character('z'),
            Event::Reset,
        ] {
            assert_eq!(form.event(event).unwrap(), Outcome::Continue);
        }
        assert!(form.render().lines[2].starts_with("Sazv "));
        form.event(Event::FieldExit).unwrap();
        assert!(form.render().lines[2].starts_with("Saz "));
        assert_eq!(focused(&form), Some(Target::Field("NUMBER".into())));
        form.event(Event::Replace("12.34".into())).unwrap();
        form.event(Event::Left).unwrap();
        let pos = form.render().cursor.unwrap();
        form.event(Event::Left).unwrap();
        assert_eq!(form.render().cursor, Some((pos.0, pos.1 - 1)));
        form.event(Event::Right).unwrap();
        form.event(Event::Right).unwrap();
        form.event(Event::FieldMinus).unwrap();
        assert_eq!(focused(&form), Some(target("R1", "OPT")));
        form.event(Event::Character('5')).unwrap();
        form.event(Event::Down).unwrap();
        form.event(Event::Character('9')).unwrap();
        form.event(Event::Left).unwrap();
        form.event(Event::EraseEnd).unwrap();
        assert_eq!(focused(&form), Some(target("R2", "OPT")));
        form.focus(target("R2", "NET")).unwrap();
        form.event(Event::Replace("-0.15".into())).unwrap();
        form.event(Event::FieldPlus).unwrap();
        let Outcome::Submit(data) = form.event(Event::Enter).unwrap() else {
            panic!("expected submission")
        };
        assert_eq!(data.values["NUMBER"], "-12.34");
        assert_eq!(data.values["NAME"], "Saz");
        assert_eq!(data.values["TITLE"], "View");
        assert_eq!(data.rows[0].values["OPT"], "5");
        assert_eq!(data.rows[1].values["OPT"], "");
        assert_eq!(data.rows[1].values["NET"], "0.15");
    }
}

#[test]
fn invalid_sign_and_insert_overflow_are_recoverable_without_truncation() {
    let definition = parse(&source()).unwrap();
    let mut form = Session::new(&definition, plan(), values(), rows(1)).unwrap();
    form.event(Event::Replace("ABCDEFGH".into())).unwrap();
    form.event(Event::Left).unwrap();
    form.event(Event::Insert).unwrap();
    let before = form.render();
    for event in [Event::Character('!'), Event::FieldMinus] {
        assert!(matches!(
            form.event(event).unwrap(),
            Outcome::ValidationErrors(_)
        ));
        assert_eq!(form.render().lines, before.lines);
        assert_eq!(form.render().cursor, before.cursor);
    }
    form.event(Event::Reset).unwrap();
    assert!(form.render().errors.is_empty());
    form.event(Event::Character('Z')).unwrap();
    assert!(form.render().lines[2].starts_with("ABCDEFGZ"));
    form.event(Event::Tab).unwrap();
    form.event(Event::Replace("1.234".into())).unwrap();
    let before = form.render();
    assert!(matches!(
        form.event(Event::FieldMinus).unwrap(),
        Outcome::ValidationErrors(_)
    ));
    assert_eq!(form.render().lines, before.lines);
    assert_eq!(form.render().cursor, before.cursor);
    assert_eq!(form.event(Event::Function(12)).unwrap(), Outcome::Cancel);
    assert!(form.render().lines[2].starts_with("Same"));
}
