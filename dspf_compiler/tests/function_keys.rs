use l400_dspf::{
    DisplayPlan, Event, FieldError, FunctionKind, Outcome, Record, ScreenSize, Session,
    SubfilePlan, Target, Values,
};
fn record(name: &str, keyword: &str) -> String {
    format!("     A          R {name:<26}{keyword}")
}
fn key(keyword: &str) -> String {
    format!("     A{:<38}{keyword}", "")
}
fn field(name: &str) -> String {
    let mut line = vec![b' '; 44];
    line[5] = b'A';
    line[18..18 + name.len()].copy_from_slice(name.as_bytes());
    line[29..34].copy_from_slice(b"    6");
    line[34] = b'S';
    line[35..37].copy_from_slice(b" 2");
    line[37] = b'I';
    line[38..41].copy_from_slice(b"  2");
    line[41..44].copy_from_slice(b"  4");
    String::from_utf8(line).unwrap()
}
fn source(keys: &[&str]) -> String {
    [
        vec![record("FORM", "")],
        keys.iter().map(|s| key(s)).collect(),
        vec![field("NUMBER"), record("ROW", ""), field("QTY")],
    ]
    .concat()
    .join("\n")
}
fn plan(rows: bool) -> DisplayPlan {
    DisplayPlan {
        size: ScreenSize::new(24, 80).unwrap(),
        format: "FORM".into(),
        subfile: rows.then(|| SubfilePlan {
            format: "ROW".into(),
            first_line: 5,
            page_size: 1,
            capacity: 10,
        }),
    }
}
fn session(def: &l400_dspf::DisplayFile) -> Session<'_> {
    Session::new(
        def,
        plan(false),
        Values::from([("NUMBER".into(), "0.00".into())]),
        vec![],
    )
    .unwrap()
}
fn response(outcome: Outcome) -> l400_dspf::FunctionResponse {
    let Outcome::Function(response) = outcome else {
        panic!("expected declared-key response: {outcome:?}")
    };
    response
}
#[test]
fn parses_record_keys_optional_indicator_and_escaped_documentation() {
    let source = [
        record("FORM", "CF01"),
        key("CF05(05 'Don''t lose decimals')"),
        key("CF24(99)"),
        key("CA12(12 'Back')"),
        field("NUMBER"),
    ]
    .join("\n");
    let d = l400_dspf::parse(&source).unwrap();
    let keys = d.formats()["FORM"].function_keys();
    assert_eq!(keys.len(), 4);
    assert_eq!(keys[&1].indicator, None);
    assert_eq!(keys[&5].text.as_deref(), Some("Don't lose decimals"));
    assert_eq!(keys[&24].indicator, Some(99));
    assert_eq!(keys[&12].kind, FunctionKind::Attention);
}
#[test]
fn malformed_or_out_of_subset_keywords_fail_at_original_keyword_position() {
    let long = format!("CF05(05 '{}')", "x".repeat(51));
    for bad in [
        "CF00",
        "CA25",
        "CF1",
        "CF0X",
        "CF05()",
        "CF05(00)",
        "CA12(100)",
        "CF05(5)",
        "CF05(05text)",
        "CF05(05 'bad'quote')",
        "CF05(05 '')",
        "CF05(05 'oops)",
        "CA12(12 'a') CF05",
        long.as_str(),
    ] {
        let e = l400_dspf::parse(&source(&[bad])).unwrap_err();
        assert_eq!((e.line, e.column), (2, 45), "{bad}: {e}");
    }
}
#[test]
fn declarations_cannot_hide_bad_sequence_controls_or_condition_columns() {
    let good = key("CF05(05)");
    for bad in [
        good.replacen("     ", "abcde", 1),
        good.replacen("     A", "     A 01", 1),
        format!("{}\t", good),
        format!("{}{}", good, " ".repeat(133)),
        good + "é",
    ] {
        assert!(l400_dspf::parse(&[record("FORM", ""), bad, field("NUMBER")].join("\n")).is_err());
    }
    assert!(
        l400_dspf::parse(&[key("CF05"), record("FORM", ""), field("NUMBER")].join("\n"))
            .unwrap_err()
            .message
            .contains("record-level")
    );
    assert!(l400_dspf::parse(&[record("FORM", ""), field("NUMBER") + "CF05"].join("\n")).is_err());
}
#[test]
fn duplicates_and_mixed_attention_command_numbers_are_rejected() {
    assert!(l400_dspf::parse(&source(&["CF05", "CF05"])).is_err());
    assert!(l400_dspf::parse(&source(&["CF05", "CA05"])).is_err());
    let mixed = [
        record("FORM", "CF05"),
        field("NUMBER"),
        record("OTHER", "CA05"),
        field("NUMBER"),
    ]
    .join("\n");
    assert!(l400_dspf::parse(&mixed).is_err());
    let same = mixed.replace("CA05", "CF05(99)");
    assert!(l400_dspf::parse(&same).is_ok());
}
#[test]
fn normalized_declarations_preserve_following_field_diagnostic_line() {
    let source = [
        record("FORM", ""),
        key("CF05"),
        field("NUMBER"),
        field("NUMBER"),
    ]
    .join("\n");
    let e = l400_dspf::parse(&source).unwrap_err();
    assert_eq!(e.line, 4);
}
#[test]
fn command_returns_complete_typed_data_and_only_its_indicator() {
    let d = l400_dspf::parse(&source(&["CF05(05)", "CF06(99)"])).unwrap();
    let mut s = session(&d);
    s.event(Event::Replace("12.34".into())).unwrap();
    let r = response(s.event(Event::Function(5)).unwrap());
    assert_eq!(r.key.kind, FunctionKind::Command);
    for i in 1..=99 {
        assert_eq!(r.indicator(i).unwrap(), i == 5);
    }
    assert_eq!(r.data.unwrap().values["NUMBER"], "12.34");
    assert!(s.render().closed);
    assert!(s.render().cursor.is_none());
}
#[test]
fn attention_returns_no_input_even_with_invalid_drafts_and_skips_validator() {
    let d = l400_dspf::parse(&source(&["CA12(12)"])).unwrap();
    let mut s = session(&d);
    s.event(Event::Replace("bad".into())).unwrap();
    let r = response(
        s.function_with(12, |_| panic!("CA must not validate input"))
            .unwrap(),
    );
    assert!(r.data.is_none());
    assert!(r.indicator(12).unwrap());
    assert!(!r.indicator(5).unwrap());
    assert!(r.indicator(0).is_err());
    assert!(r.indicator(100).is_err());
    assert!(s.render().closed);
    assert!(!s.render().lines[1].contains("bad"));
}
#[test]
fn command_validation_failure_retains_drafts_without_partial_response() {
    let d = l400_dspf::parse(&source(&["CF05(05)"])).unwrap();
    let mut s = session(&d);
    s.event(Event::Replace("bad".into())).unwrap();
    assert!(matches!(
        s.event(Event::Function(5)).unwrap(),
        Outcome::ValidationErrors(_)
    ));
    assert!(!s.render().closed);
    assert!(s.render().lines[1].contains("bad"));
    s.event(Event::Replace("1.00".into())).unwrap();
    let r = response(s.event(Event::Function(5)).unwrap());
    assert_eq!(r.data.unwrap().values["NUMBER"], "1.00");
}
#[test]
fn command_checks_off_page_subfile_rows_and_focuses_first_bad_row() {
    let d = l400_dspf::parse(&source(&["CF05(05)"])).unwrap();
    let rows = (1..=3)
        .map(|n| Record {
            id: format!("A{n}"),
            values: Values::from([("QTY".into(), if n == 3 { "bad" } else { "1.00" }.into())]),
        })
        .collect();
    let mut s = Session::new(
        &d,
        plan(true),
        Values::from([("NUMBER".into(), "1.00".into())]),
        rows,
    )
    .unwrap();
    assert!(matches!(
        s.event(Event::Function(5)).unwrap(),
        Outcome::ValidationErrors(_)
    ));
    assert_eq!(s.render().page, 3);
    assert_eq!(s.render().selected_id.as_deref(), Some("A3"));
    assert!(!s.render().closed);
    s.replace_input(
        &Target::Subfile {
            id: "A3".into(),
            field: "QTY".into(),
        },
        "3.00",
    )
    .unwrap();
    let r = response(s.event(Event::Function(5)).unwrap());
    assert_eq!(r.data.unwrap().rows.len(), 3);
}
#[test]
fn attention_does_not_transfer_or_validate_off_page_rows() {
    let d = l400_dspf::parse(&source(&["CA12"])).unwrap();
    let rows = (1..=3)
        .map(|n| Record {
            id: format!("A{n}"),
            values: Values::from([("QTY".into(), "bad".into())]),
        })
        .collect();
    let mut s = Session::new(
        &d,
        plan(true),
        Values::from([("NUMBER".into(), "bad".into())]),
        rows,
    )
    .unwrap();
    assert!(
        response(s.event(Event::Function(12)).unwrap())
            .data
            .is_none()
    );
    assert!(s.render().closed);
}
#[test]
fn pure_application_validator_can_reject_then_accept_command() {
    let d = l400_dspf::parse(&source(&["CF05(05)"])).unwrap();
    let mut s = session(&d);
    let result = s
        .function_with(5, |candidate| {
            assert_eq!(candidate.values["NUMBER"], "0.00");
            Ok(vec![FieldError {
                target: Target::Field("NUMBER".into()),
                message: "Must be positive".into(),
            }])
        })
        .unwrap();
    assert!(matches!(result, Outcome::ValidationErrors(_)));
    assert!(!s.render().closed);
    s.event(Event::Replace("0.01".into())).unwrap();
    let r = response(s.function_with(5, |_| Ok(vec![])).unwrap());
    assert_eq!(r.data.unwrap().values["NUMBER"], "0.01");
}
#[test]
fn validator_error_leaves_form_open_and_returns_no_key_response() {
    let d = l400_dspf::parse(&source(&["CF05"])).unwrap();
    let mut s = session(&d);
    assert!(
        s.function_with(5, |_| Err(l400_dspf::DisplayError(
            "Check unavailable".into()
        )))
        .is_err()
    );
    assert!(!s.render().closed);
    assert!(matches!(s.event(Event::Enter).unwrap(), Outcome::Submit(_)));
}
#[test]
fn undeclared_keys_do_not_fall_back_to_legacy_help_exit_or_cancel() {
    let d = l400_dspf::parse(&source(&["CF05"])).unwrap();
    let mut s = session(&d);
    let before = s.render();
    for key in [0, 1, 3, 12, 24, 25, 255] {
        assert!(s.event(Event::Function(key)).is_err());
        assert_eq!(s.render(), before);
    }
}
#[test]
fn explicitly_declared_legacy_key_uses_definition_and_not_fixed_action() {
    let d = l400_dspf::parse(&source(&["CF01(91)", "CA03(93)"])).unwrap();
    let mut s = session(&d);
    assert_eq!(
        response(s.event(Event::Function(1)).unwrap()).key.indicator,
        Some(91)
    );
    let mut s = session(&d);
    assert!(
        response(s.event(Event::Function(3)).unwrap())
            .data
            .is_none()
    );
}
#[test]
fn key_sets_are_main_format_scoped_and_subfile_key_definitions_reject() {
    let src = source(&["CF05"]);
    let d = l400_dspf::parse(&src.replace(&record("ROW", ""), &record("ROW", "CF17"))).unwrap();
    let mut s = session(&d);
    assert!(s.event(Event::Function(17)).is_err());
    assert!(
        Session::new(
            &d,
            plan(true),
            Values::from([("NUMBER".into(), "0.00".into())]),
            vec![]
        )
        .is_err()
    );
}
#[test]
fn no_indicator_means_all_response_indicators_off_and_shared_numbers_are_explicit() {
    let d = l400_dspf::parse(&source(&["CF05", "CA12"])).unwrap();
    for key in [5, 12] {
        let mut s = session(&d);
        let r = response(s.event(Event::Function(key)).unwrap());
        for i in 1..=99 {
            assert!(!r.indicator(i).unwrap());
        }
    }
    let d = l400_dspf::parse(&source(&["CF05(40)", "CA12(40)"])).unwrap();
    for key in [5, 12] {
        let mut s = session(&d);
        assert!(
            response(s.event(Event::Function(key)).unwrap())
                .indicator(40)
                .unwrap()
        );
    }
}
#[test]
fn closed_response_cannot_dispatch_or_validate_again() {
    let d = l400_dspf::parse(&source(&["CF05"])).unwrap();
    let mut s = session(&d);
    s.event(Event::Function(5)).unwrap();
    assert!(s.function_with(5, |_| panic!("closed form")).is_err());
    assert!(s.event(Event::Function(5)).is_err());
}
