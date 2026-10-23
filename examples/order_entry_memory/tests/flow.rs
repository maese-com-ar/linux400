use l400_dspf::{Event, Target};
use l400_ordapp_memory::{App, Article, Program, Stage, Step, demonstrate, fixture};

fn search(app: &mut App<'_>, name: &str) -> usize {
    app.event(Event::Replace(name.into())).unwrap();
    let Step::Found(count) = app.event(Event::Enter).unwrap() else {
        panic!("search result")
    };
    count
}
fn quantity(app: &mut App<'_>, id: &str, value: &str) {
    app.focus(Target::Subfile {
        id: id.into(),
        field: "QTY".into(),
    })
    .unwrap();
    app.event(Event::Replace(value.into())).unwrap();
}

#[test]
fn fixed_workflow_rejects_unbound_declared_actions_during_preflight() {
    let source = include_str!("../display.dds").replacen(
        "     A          R QUERY",
        &format!("{:<44}CF05(05)", "     A          R QUERY"),
        1,
    );
    let result = Program::parse(&source, include_str!("../report.dds"));
    assert!(
        result
            .err()
            .unwrap()
            .0
            .contains("does not bind declared CF/CA")
    );
}

#[test]
fn scripted_flow_uses_real_frames_validation_and_exact_report_pages() {
    let run = demonstrate().unwrap();
    assert_eq!((run.search.page, run.search.pages), (1, 3));
    assert!(run.search.lines[3].starts_with("Resultados: 7"));
    assert_eq!(run.rejected.errors.len(), 1);
    assert_eq!(
        run.rejected.errors[0].target,
        Target::Subfile {
            id: "A4".into(),
            field: "QTY".into()
        }
    );
    assert!(!run.rejected.closed);
    assert_eq!(run.rejected.page, 2);
    assert_eq!(run.edited.selected_id.as_deref(), Some("A7"));
    assert_eq!(run.edited.page, 3);
    let lines = &run.selection.lines;
    assert_eq!(
        lines
            .iter()
            .map(|r| (r.id.as_str(), r.quantity.as_str(), r.amount.as_str()))
            .collect::<Vec<_>>(),
        [
            ("A1", "2", "0.20"),
            ("A2", "1", "0.20"),
            ("A3", "3", "3.75"),
            ("A4", "4", "9.40"),
            ("A7", "5", "2.00")
        ]
    );
    assert_eq!(run.selection.report.totals["NETSUM"], "15.55");
    assert_eq!(run.selection.report.totals["QTYSUM"], "15");
    assert_eq!(run.selection.report.row_count, 5);
    assert_eq!(run.selection.report.pages.len(), 2);
    assert_eq!(run.selection.report.text().matches('\x0c').count(), 1);
    assert!(
        run.selection.report.pages[1]
            .lines
            .iter()
            .any(|s| s.starts_with("TOTAL SELECCION") && s.ends_with("15.55"))
    );
    assert!(
        run.selection
            .report
            .pages
            .iter()
            .all(|p| p.lines.len() == 6)
    );
}

#[test]
fn search_is_exact_preserves_duplicate_names_and_has_stable_fixture_id_order() {
    let program = Program::embedded().unwrap();
    for (name, count) in [("Same", 7), ("same", 0), ("Sam", 0), ("Other", 1)] {
        let mut app = App::new(&program, fixture()).unwrap();
        assert_eq!(search(&mut app, name), count);
        assert_eq!(
            app.frame().unwrap().pages,
            if count == 7 { 3 } else { count }
        );
    }
    let mut data = fixture();
    data.reverse();
    let mut app = App::new(&program, data).unwrap();
    search(&mut app, "Same");
    assert!(app.frame().unwrap().lines[5].starts_with("A1"));
    app.event(Event::End).unwrap();
    assert!(app.frame().unwrap().lines[5].starts_with("A7"));
}

#[test]
fn typed_and_business_quantity_errors_keep_all_drafts_editable() {
    let program = Program::embedded().unwrap();
    let mut app = App::new(&program, fixture()).unwrap();
    search(&mut app, "Same");
    quantity(&mut app, "A1", "2");
    for invalid in ["1.0", "-1", "2147483648"] {
        quantity(&mut app, "A4", invalid);
        let Step::Invalid(errors) = app.event(Event::Enter).unwrap() else {
            panic!("invalid QTY {invalid}")
        };
        assert_eq!(
            errors[0].target,
            Target::Subfile {
                id: "A4".into(),
                field: "QTY".into()
            }
        );
        assert_eq!(app.stage(), Stage::Browse);
        assert!(!app.frame().unwrap().closed);
        assert!(app.selection().is_none());
    }
    quantity(&mut app, "A4", "0");
    assert_eq!(app.event(Event::Enter).unwrap(), Step::Reported);
    let selection = app.selection().unwrap();
    assert_eq!(selection.lines.len(), 1);
    assert_eq!(selection.lines[0].quantity, "2");
    assert_eq!(selection.report.totals["NETSUM"], "0.20");
}

#[test]
fn inactive_articles_are_visible_but_cannot_be_included() {
    let program = Program::embedded().unwrap();
    let mut app = App::new(&program, fixture()).unwrap();
    search(&mut app, "Same");
    quantity(&mut app, "A6", "1");
    assert_eq!(app.frame().unwrap().lines[7].as_bytes()[107], b'N');
    let Step::Invalid(errors) = app.event(Event::Enter).unwrap() else {
        panic!("inactive article")
    };
    assert!(errors[0].message.contains("Inactive"));
    assert_eq!(app.stage(), Stage::Browse);
    quantity(&mut app, "A6", "0");
    app.event(Event::Enter).unwrap();
    assert!(app.selection().unwrap().lines.is_empty());
}

#[test]
fn readonly_display_fields_cannot_be_edited_to_change_catalog_prices() {
    let program = Program::embedded().unwrap();
    let mut app = App::new(&program, fixture()).unwrap();
    search(&mut app, "Same");
    let before = app.frame().unwrap();
    for field in ["ID", "NAME", "PRICE", "ACTIVE"] {
        assert!(
            app.focus(Target::Subfile {
                id: "A1".into(),
                field: field.into()
            })
            .is_err()
        );
        assert_eq!(app.frame().unwrap(), before);
    }
    quantity(&mut app, "A1", "2");
    app.event(Event::Enter).unwrap();
    assert_eq!(app.selection().unwrap().lines[0].price, "0.10");
}

#[test]
fn empty_group_and_zero_quantities_generate_an_empty_consistent_report() {
    let program = Program::embedded().unwrap();
    for name in ["Missing", "Same"] {
        let mut app = App::new(&program, fixture()).unwrap();
        search(&mut app, name);
        app.event(Event::Enter).unwrap();
        let selection = app.selection().unwrap();
        assert!(selection.lines.is_empty());
        assert_eq!(selection.report.row_count, 0);
        assert_eq!(selection.report.totals["QTYSUM"], "0");
        assert_eq!(selection.report.totals["NETSUM"], "0.00");
        assert_eq!(selection.report.pages.len(), 1);
    }
}

#[test]
fn query_validation_happens_before_the_query_form_closes() {
    let program = Program::embedded().unwrap();
    let mut app = App::new(&program, fixture()).unwrap();
    for name in ["", "Same "] {
        app.event(Event::Replace(name.into())).unwrap();
        assert!(matches!(app.event(Event::Enter).unwrap(), Step::Invalid(_)));
        assert_eq!(app.stage(), Stage::Query);
        assert!(!app.frame().unwrap().closed);
    }
    assert_eq!(search(&mut app, "Same"), 7);
}

#[test]
fn cancel_discards_quantities_and_returning_from_report_starts_a_fresh_search() {
    let program = Program::embedded().unwrap();
    let mut app = App::new(&program, fixture()).unwrap();
    search(&mut app, "Same");
    quantity(&mut app, "A1", "9");
    assert_eq!(app.event(Event::Function(12)).unwrap(), Step::Cancelled);
    assert_eq!(app.stage(), Stage::Query);
    assert_eq!(app.event(Event::Enter).unwrap(), Step::Found(7));
    app.event(Event::Enter).unwrap();
    assert!(app.selection().unwrap().lines.is_empty());
    app.event(Event::Function(12)).unwrap();
    assert_eq!(app.stage(), Stage::Query);
    app.event(Event::Enter).unwrap();
    quantity(&mut app, "A1", "1");
    app.event(Event::Enter).unwrap();
    assert_eq!(app.selection().unwrap().report.totals["NETSUM"], "0.10");
}

#[test]
fn more_than_eight_lines_are_rejected_without_truncation_or_partial_report() {
    let program = Program::embedded().unwrap();
    let data = (1..=9)
        .map(|n| Article {
            id: format!("A{n}"),
            name: "Same".into(),
            price: "0.10".into(),
            active: true,
        })
        .collect();
    let mut app = App::new(&program, data).unwrap();
    assert_eq!(search(&mut app, "Same"), 9);
    for n in 1..=9 {
        quantity(&mut app, &format!("A{n}"), "1");
    }
    let Step::Invalid(errors) = app.event(Event::Enter).unwrap() else {
        panic!("too many lines")
    };
    assert!(errors[0].message.contains("8 articles"));
    assert!(app.selection().is_none());
    quantity(&mut app, "A9", "0");
    app.event(Event::Enter).unwrap();
    let selection = app.selection().unwrap();
    assert_eq!(selection.lines.len(), 8);
    assert_eq!(selection.report.totals["NETSUM"], "0.80");
}

#[test]
fn order_net_range_is_checked_before_the_form_closes_and_can_be_corrected() {
    let program = Program::embedded().unwrap();
    let data = (1..=8)
        .map(|n| Article {
            id: format!("A{n}"),
            name: "Same".into(),
            price: "999999.99".into(),
            active: true,
        })
        .collect();
    let mut app = App::new(&program, data).unwrap();
    search(&mut app, "Same");
    for n in 1..=8 {
        quantity(&mut app, &format!("A{n}"), "2147483647");
    }
    let Step::Invalid(errors) = app.event(Event::Enter).unwrap() else {
        panic!("net overflow")
    };
    assert!(errors[0].message.contains("DEC18:2"));
    assert_eq!(app.stage(), Stage::Browse);
    assert!(!app.frame().unwrap().closed);
    for n in 5..=8 {
        quantity(&mut app, &format!("A{n}"), "0");
    }
    app.event(Event::Enter).unwrap();
    assert_eq!(
        app.selection().unwrap().report.totals["NETSUM"],
        "8589934502100654.12"
    );
    assert_eq!(
        app.selection().unwrap().lines[0].amount,
        "2147483625525163.53"
    );
}

#[test]
fn long_names_are_preserved_in_both_actual_components() {
    let program = Program::embedded().unwrap();
    let name = "N".repeat(64);
    let mut app = App::new(
        &program,
        vec![Article {
            id: "A1".into(),
            name: name.clone(),
            price: "0.01".into(),
            active: true,
        }],
    )
    .unwrap();
    search(&mut app, &name);
    assert!(app.frame().unwrap().lines[5].contains(&name));
    quantity(&mut app, "A1", "1");
    app.event(Event::Enter).unwrap();
    assert!(app.selection().unwrap().report.text().contains(&name));
}

#[test]
fn malformed_catalogs_fail_before_the_first_editable_form() {
    let program = Program::embedded().unwrap();
    let good = fixture()[0].clone();
    for bad in [
        Article {
            id: "bad".into(),
            ..good.clone()
        },
        Article {
            name: "".into(),
            ..good.clone()
        },
        Article {
            name: "é".into(),
            ..good.clone()
        },
        Article {
            price: "-1.00".into(),
            ..good.clone()
        },
        Article {
            price: "1.0".into(),
            ..good.clone()
        },
        Article {
            price: "1000000.00".into(),
            ..good.clone()
        },
    ] {
        assert!(App::new(&program, vec![bad]).is_err());
    }
    assert!(App::new(&program, vec![good.clone(), good]).is_err());
}

#[test]
fn incompatible_source_bindings_are_rejected_before_any_submission() {
    let display = include_str!("../display.dds");
    let report = include_str!("../report.dds");
    // Real DDS inputs are changed; results are produced by the real parsers.
    let rename = |source: &str, old: &str, new: &str| {
        source
            .lines()
            .map(|line| {
                let mut line = line.to_owned();
                if line.get(18..28).is_some_and(|s| s.trim() == old) {
                    line.replace_range(18..28, &format!("{new:<10}"));
                }
                line
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert!(
        Program::parse(&rename(display, "QTY", "QBAD"), report)
            .err()
            .unwrap()
            .0
            .contains("Missing DSPF binding")
    );
    assert!(
        Program::parse(display, &rename(report, "NETSUM", "OTHER"))
            .err()
            .unwrap()
            .0
            .contains("Missing PRTF binding")
    );
    let altered = report
        .lines()
        .map(|line| {
            if line.get(18..28).is_some_and(|s| s.trim() == "PRICE") {
                let mut bytes = line.as_bytes().to_vec();
                bytes[36] = b'3';
                String::from_utf8(bytes).unwrap()
            } else {
                line.into()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        Program::parse(display, &altered)
            .err()
            .unwrap()
            .0
            .contains("PRTF binding mismatch")
    );
}

#[test]
fn rejected_edits_and_navigation_keep_model_state_and_selection_consistent() {
    let program = Program::embedded().unwrap();
    let mut app = App::new(&program, fixture()).unwrap();
    search(&mut app, "Same");
    let before = app.frame().unwrap();
    assert!(app.event(Event::Replace("x".repeat(12))).is_err());
    assert_eq!(app.frame().unwrap(), before);
    app.event(Event::PageDown).unwrap();
    assert_eq!(app.frame().unwrap().selected_id.as_deref(), Some("A4"));
    quantity(&mut app, "A4", "1");
    app.event(Event::Home).unwrap();
    quantity(&mut app, "A1", "1");
    app.event(Event::Enter).unwrap();
    let selection = app.selection().unwrap();
    assert_eq!(selection.selected_id.as_deref(), Some("A1"));
    assert_eq!(
        selection
            .lines
            .iter()
            .map(|r| r.id.as_str())
            .collect::<Vec<_>>(),
        ["A1", "A4"]
    );
}

#[test]
fn application_exit_closes_the_memory_flow_and_does_not_change_the_fixture() {
    let program = Program::embedded().unwrap();
    let original = fixture();
    let mut app = App::new(&program, original.clone()).unwrap();
    search(&mut app, "Same");
    quantity(&mut app, "A1", "3");
    assert_eq!(app.event(Event::Function(3)).unwrap(), Step::Exited);
    assert_eq!(app.stage(), Stage::Closed);
    assert!(app.event(Event::Enter).is_err());
    assert!(app.frame().is_none());
    assert!(app.selection().is_none());
    assert_eq!(original, fixture());
}
