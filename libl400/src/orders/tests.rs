use super::*;
use crate::service::{PROTOCOL_VERSION, ResultTable};
use l400_dspf::{Event, Outcome, Session};
use l400_format_bindings::ResponseBinding;
use l400_format_bindings::response::exchange::Exchange;
use l400_format_file::{CompiledFile, FileName, Kind};

fn stock(count: usize) -> Response {
    Response {
        version: PROTOCOL_VERSION,
        code: "CPF0000".into(),
        message: "".into(),
        session: None,
        tables: vec![ResultTable {
            columns: vec!["sku".into(), "name".into(), "price".into(), "qty".into()],
            rows: (0..count)
                .map(|i| {
                    vec![
                        Some(format!("A{i}")),
                        Some("Long description for the wide terminal".into()),
                        Some("0.10".into()),
                        Some("50".into()),
                    ]
                })
                .collect(),
        }],
    }
}

#[test]
fn entry_and_review_use_catalog_formats_on_both_terminal_sizes() {
    let file = CompiledFile::compile(
        FileName::new("ORDAPP", "ORDDSP").unwrap(),
        Kind::Display,
        SOURCE,
    )
    .unwrap();
    for wide in [false, true] {
        let display = file.display().unwrap();
        let plan = layout(Form::Entry, wide);
        let data = inventory(stock(MAX_ITEMS), wide).unwrap();
        let mut form = Session::new(
            display,
            plan.clone(),
            data.values.clone(),
            data.rows.clone(),
        )
        .unwrap();
        let frame = form.render();
        assert!(frame.pages > 1);
        assert_eq!(frame.lines[0].len(), if wide { 132 } else { 80 });
        assert!(frame.lines[5].contains(if wide { "wide terminal" } else { "..." }));
        form.event(Event::Replace("RC1".into())).unwrap();
        form.event(Event::Tab).unwrap();
        form.event(Event::Replace("C1".into())).unwrap();
        form.event(Event::Tab).unwrap();
        for key in [3, 12] {
            let mut cancelled = Session::new(
                display,
                plan.clone(),
                data.values.clone(),
                data.rows.clone(),
            )
            .unwrap();
            assert!(matches!(cancelled.event(Event::Function(key)).unwrap(),
                Outcome::Function(response) if response.data.is_none()));
        }
        form.event(Event::Replace("51".into())).unwrap();
        assert!(matches!(
            form.submit_with(validate).unwrap(),
            Outcome::ValidationErrors(_)
        ));
        form.event(Event::Replace("2".into())).unwrap();
        form.event(Event::PageDown).unwrap();
        assert_eq!(form.render().page, 2);
        form.event(Event::Replace("1".into())).unwrap();
        let Outcome::Submit(chosen) = form.submit_with(validate).unwrap() else {
            panic!("order must validate")
        };
        assert_eq!(
            chosen
                .rows
                .iter()
                .filter(|row| !row.values["QTY"].is_empty())
                .count(),
            2
        );
        for (kind, data) in [
            (Form::Entry, data),
            (
                Form::Review,
                ProgramData {
                    values: Values::from([
                        ("OID".into(), "RC1".into()),
                        ("CID".into(), "C1".into()),
                        ("NET".into(), "0.30".into()),
                        ("CONFIRM".into(), "".into()),
                    ]),
                    rows: vec![Record {
                        id: "A1".into(),
                        values: Values::from([
                            ("SKU".into(), "A1".into()),
                            ("PRICE".into(), "0.10".into()),
                            ("QTY".into(), "3".into()),
                            ("AMOUNT".into(), "0.30".into()),
                        ]),
                    }],
                },
            ),
        ] {
            let layout = layout(kind, wide);
            let sub = layout.subfile.as_ref().unwrap();
            let binding =
                ResponseBinding::compile(SOURCE, &layout.format, Some((&sub.format, sub.capacity)))
                    .unwrap();
            Exchange::new(binding, layout.clone(), 4096)
                .unwrap()
                .validate_records(&data)
                .unwrap();
            let mut form = Session::new(display, layout, data.values, data.rows).unwrap();
            if matches!(kind, Form::Review) {
                assert!(matches!(
                    form.submit_with(confirm).unwrap(),
                    Outcome::ValidationErrors(_)
                ));
                form.event(Event::Replace("Y".into())).unwrap();
                assert!(matches!(
                    form.submit_with(confirm).unwrap(),
                    Outcome::Submit(_)
                ));
            }
        }
    }
}

#[test]
fn no_injection_rounding_or_partial_inventory() {
    for bad in ["", "A1'", "../QSYS", "12345678901", "foo", "Y) X("] {
        assert!(!identifier(bad));
    }
    for bad in ["1e2", "-1", "+1", "01", "0", "2147483648", "2@1.10"] {
        assert!(quantity(bad).is_none());
    }
    for bad in [
        "-1.00",
        "0.001",
        "01.00",
        "100",
        "1.0",
        "18446744073709551615.01",
    ] {
        assert!(cents(bad).is_none());
    }
    assert_eq!(cents("9007199254740992.01"), Some(900719925474099201));
    assert!(inventory(stock(0), false).is_err());
    assert!(inventory(stock(MAX_ITEMS + 1), true).is_err());
    let mut bad = stock(1);
    bad.tables[0].rows[0][1] = Some("NUT\u{1b}[A".into());
    assert!(inventory(bad, false).is_err());
}
