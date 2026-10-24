use l400_dspf::{
    DisplayError, DisplayPlan, Event, FieldError, Frame, Record, ScreenSize, SubfilePlan, Target,
    Values,
};
use l400_format_bindings::{
    ResponseBinding,
    response::{
        HEADER_BYTES,
        exchange::{
            Completion, Exchange, ExchangeError, Input, MAX_EVENTS, ProgramData, Transport,
        },
    },
};
use std::collections::VecDeque;
const SOURCE: &str = include_str!("response_native/display.dds");
fn plan(rows: bool) -> DisplayPlan {
    DisplayPlan {
        size: ScreenSize::new(24, 80).unwrap(),
        format: "FORM".into(),
        subfile: rows.then(|| SubfilePlan {
            format: "ROW".into(),
            first_line: 6,
            page_size: 1,
            capacity: 4,
        }),
    }
}
fn exchange(rows: bool, budget: usize) -> Exchange {
    Exchange::new(
        ResponseBinding::compile(SOURCE, "FORM", rows.then_some(("ROW", 4))).unwrap(),
        plan(rows),
        budget,
    )
    .unwrap()
}
fn data(rows: bool) -> ProgramData {
    ProgramData {
        values: Values::from([
            ("TITLE".into(), "Program".into()),
            ("AMOUNT".into(), "1.00".into()),
        ]),
        rows: if rows {
            ["A1", "A2"]
                .into_iter()
                .map(|id| Record {
                    id: id.into(),
                    values: Values::from([
                        ("CODE".into(), id.into()),
                        ("QTY".into(), "0".into()),
                        ("NET".into(), "1.01".into()),
                    ]),
                })
                .collect()
        } else {
            vec![]
        },
    }
}
#[derive(Default)]
struct Driver {
    input: VecDeque<Input>,
    frames: Vec<Frame>,
    order: Vec<char>,
    fail_present: bool,
    fail_read: bool,
}
impl Driver {
    fn events(events: impl IntoIterator<Item = Input>) -> Self {
        Self {
            input: events.into_iter().collect(),
            ..Default::default()
        }
    }
}
impl Transport for Driver {
    fn present(&mut self, frame: &Frame, _: Option<&str>) -> Result<(), String> {
        self.order.push('P');
        self.frames.push(frame.clone());
        if self.fail_present {
            Err("present unavailable".into())
        } else {
            Ok(())
        }
    }
    fn read(&mut self) -> Result<Input, String> {
        self.order.push('R');
        if self.fail_read {
            Err("read unavailable".into())
        } else {
            Ok(self.input.pop_front().unwrap_or(Input::EndOfInput))
        }
    }
}
fn event(e: Event) -> Input {
    Input::Event(e)
}
#[test]
fn program_records_are_presented_before_input_and_cf_commits_exact_data_and_real_wire() {
    let x = exchange(false, 8);
    let mut d = data(false);
    let mut driver = Driver::events([
        event(Event::Replace("9007199254740992.03".into())),
        event(Event::Function(17)),
    ]);
    let Completion::Function { response, wire } =
        x.run(&mut d, &mut driver, |_| Ok(vec![])).unwrap()
    else {
        panic!("CF expected")
    };
    assert_eq!(driver.order, ['P', 'R', 'P', 'R']);
    assert!(driver.frames[0].lines.iter().any(|s| s.contains("1.00")));
    assert!(
        driver.frames[1]
            .lines
            .iter()
            .any(|s| s.contains("9007199254740992.03"))
    );
    assert_eq!(d.values["AMOUNT"], "9007199254740992.03");
    assert_eq!(d.values["TITLE"], "Program");
    assert_eq!(x.binding().decode(&wire).unwrap(), response);
    assert_eq!(response.data.unwrap().values, d.values);
}
#[test]
fn attention_never_validates_or_copies_invalid_drafts_into_program_records() {
    let x = exchange(false, 8);
    let mut d = data(false);
    let original = d.clone();
    let mut driver = Driver::events([
        event(Event::Replace("bad".into())),
        event(Event::Function(12)),
    ]);
    let Completion::Function { response, wire } = x
        .run(&mut d, &mut driver, |_| panic!("CA must not validate"))
        .unwrap()
    else {
        panic!("CA expected")
    };
    assert!(response.data.is_none());
    assert_eq!(wire.len(), HEADER_BYTES);
    assert_eq!(d, original);
    assert!(response.indicator(12).unwrap());
}
#[test]
fn invalid_cf_keeps_form_open_until_the_user_corrects_it() {
    let x = exchange(false, 8);
    let mut d = data(false);
    let mut driver = Driver::events([
        event(Event::Replace("bad".into())),
        event(Event::Function(17)),
        event(Event::Replace("2.50".into())),
        event(Event::Function(17)),
    ]);
    let mut calls = 0;
    x.run(&mut d, &mut driver, |_| {
        calls += 1;
        Ok(vec![])
    })
    .unwrap();
    assert_eq!(calls, 1);
    assert_eq!(d.values["AMOUNT"], "2.50");
    assert!(
        driver.frames[2]
            .errors
            .iter()
            .any(|e| e.target == Target::Field("AMOUNT".into()))
    );
}
#[test]
fn off_page_business_validation_focuses_the_real_row_before_whole_record_commit() {
    let x = exchange(true, 8);
    let mut d = data(true);
    let mut driver = Driver::events([
        event(Event::Down),
        event(Event::Function(17)),
        event(Event::Replace("3".into())),
        event(Event::Function(17)),
    ]);
    let mut calls = 0;
    let result = x
        .run(&mut d, &mut driver, |s| {
            calls += 1;
            Ok(if s.rows[0].values["QTY"] == "0" {
                vec![FieldError {
                    target: Target::Subfile {
                        id: "A1".into(),
                        field: "QTY".into(),
                    },
                    message: "Positive quantity required".into(),
                }]
            } else {
                vec![]
            })
        })
        .unwrap();
    assert_eq!(calls, 2);
    assert_eq!(d.rows[0].values["QTY"], "3");
    assert_eq!(d.rows[1].values["QTY"], "0");
    assert_eq!(driver.frames[1].selected_id.as_deref(), Some("A2"));
    assert_eq!(driver.frames[2].selected_id.as_deref(), Some("A1"));
    assert!(!driver.frames[2].errors.is_empty());
    let Completion::Function { response, wire } = result else {
        panic!("CF expected")
    };
    assert_eq!(x.binding().decode(&wire).unwrap(), response);
    assert_eq!(response.data.unwrap().selected_id.as_deref(), Some("A1"));
}
#[test]
fn enter_returns_a_typed_submission_without_fabricating_a_cf_key() {
    let mut d = data(false);
    let mut driver = Driver::events([event(Event::Replace("1.25".into())), event(Event::Enter)]);
    let mut calls = 0;
    let Completion::Enter(submission) = exchange(false, 4)
        .run(&mut d, &mut driver, |_| {
            calls += 1;
            Ok(vec![])
        })
        .unwrap()
    else {
        panic!("Enter expected")
    };
    assert_eq!(calls, 1);
    assert_eq!(submission.values, d.values);
    assert_eq!(d.values["AMOUNT"], "1.25");
}
#[test]
fn cancel_and_eof_are_distinct_from_attention_and_do_not_copy_drafts() {
    for input in [Input::Cancel, Input::EndOfInput] {
        let mut d = data(false);
        let original = d.clone();
        let mut driver = Driver::events([event(Event::Replace("2.00".into())), input.clone()]);
        let result = exchange(false, 4)
            .run(&mut d, &mut driver, |_| panic!("not a submit"))
            .unwrap();
        assert_eq!(
            result,
            if input == Input::Cancel {
                Completion::Cancelled
            } else {
                Completion::EndOfInput
            }
        );
        assert_eq!(d, original);
        assert_eq!(driver.order, ['P', 'R', 'P', 'R']);
    }
}
#[test]
fn driver_failures_are_not_retried_and_leave_all_program_records_unchanged() {
    for read in [false, true] {
        let mut d = data(true);
        let original = d.clone();
        let mut driver = Driver {
            fail_present: !read,
            fail_read: read,
            ..Default::default()
        };
        assert!(matches!(
            exchange(true, 4).run(&mut d, &mut driver, |_| Ok(vec![])),
            Err(ExchangeError::Transport(_))
        ));
        assert_eq!(d, original);
        assert_eq!(driver.order, if read { vec!['P', 'R'] } else { vec!['P'] });
    }
}
#[test]
fn invalid_initial_records_plan_ids_or_capacity_fail_before_driver_io() {
    let binding = || ResponseBinding::compile(SOURCE, "FORM", Some(("ROW", 4))).unwrap();
    for budget in [0, MAX_EVENTS + 1] {
        assert!(Exchange::new(binding(), plan(true), budget).is_err());
    }
    let mut p = plan(true);
    p.subfile.as_mut().unwrap().capacity = 3;
    assert!(Exchange::new(binding(), p, 4).is_err());
    let mut p = plan(true);
    p.format = "OTHER".into();
    assert!(Exchange::new(binding(), p, 4).is_err());
    for mode in 0..4 {
        let mut d = data(true);
        match mode {
            0 => {
                d.values.insert("AMOUNT".into(), "bad".into());
            }
            1 => d.rows[1].id = "A1".into(),
            2 => {
                d.rows = vec![d.rows[0].clone(); 5];
            }
            _ => {
                d.rows[0].id = "X".repeat(65536);
            }
        }
        let original = d.clone();
        let mut driver = Driver::default();
        assert!(
            exchange(true, 4)
                .run(&mut d, &mut driver, |_| Ok(vec![]))
                .is_err()
        );
        assert!(driver.order.is_empty());
        assert_eq!(d, original);
    }
}
#[test]
fn validator_errors_and_undeclared_keys_are_not_cancellation_or_partial_copyout() {
    for key in [3, 17] {
        let mut d = data(true);
        let original = d.clone();
        let mut driver = Driver::events([
            event(Event::Replace("2.00".into())),
            event(Event::Function(key)),
        ]);
        assert!(matches!(
            exchange(true, 4).run(&mut d, &mut driver, |_| Err(DisplayError(
                "application validation unavailable".into()
            ))),
            Err(ExchangeError::Session(_))
        ));
        assert_eq!(d, original);
        assert_eq!(driver.order.len(), 4);
    }
}
#[test]
fn event_budget_stops_without_consuming_an_extra_event_or_publishing_drafts() {
    let mut d = data(false);
    let original = d.clone();
    let mut driver = Driver::events((0..4).map(|_| event(Event::Replace("2.00".into()))));
    assert!(matches!(
        exchange(false, 3).run(&mut d, &mut driver, |_| Ok(vec![])),
        Err(ExchangeError::EventLimit)
    ));
    assert_eq!(driver.order.len(), 6);
    assert_eq!(driver.input.len(), 1);
    assert_eq!(d, original);
}
#[test]
fn next_exchange_displays_current_program_data_without_previous_drafts_or_errors() {
    let x = exchange(false, 8);
    let mut d = data(false);
    let mut first = Driver::events([
        event(Event::Replace("bad".into())),
        event(Event::Function(17)),
        event(Event::Replace("3.00".into())),
        event(Event::Enter),
    ]);
    x.run(&mut d, &mut first, |_| Ok(vec![])).unwrap();
    let before = d.clone();
    let mut next = Driver::events([
        event(Event::Replace("bad".into())),
        event(Event::Function(12)),
    ]);
    x.run(&mut d, &mut next, |_| Ok(vec![])).unwrap();
    assert_eq!(d, before);
    assert!(next.frames[0].errors.is_empty());
    assert!(next.frames[0].lines.iter().any(|s| s.contains("3.00")));
}
