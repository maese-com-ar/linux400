use l400_dspf::{
    DisplayPlan, Event, FunctionResponse, Outcome, Record, ScreenSize, Session, SubfilePlan,
    Target, Values,
};
use l400_format_bindings::ResponseBinding;
pub const SOURCE: &str = include_str!("display.dds");
pub fn binding() -> ResponseBinding {
    ResponseBinding::compile(SOURCE, "FORM", Some(("ROW", 4))).unwrap()
}
pub fn reply(mode: u32) -> Option<FunctionResponse> {
    let d = l400_dspf::parse(SOURCE).unwrap();
    let rows = if mode == 2 {
        vec![]
    } else {
        vec![
            Record {
                id: "A1".into(),
                values: Values::from([
                    ("CODE".into(), "A1".into()),
                    ("QTY".into(), "10".into()),
                    ("NET".into(), "10.50".into()),
                ]),
            },
            Record {
                id: "A2".into(),
                values: Values::from([
                    ("CODE".into(), "A2".into()),
                    ("QTY".into(), "5".into()),
                    ("NET".into(), "5.05".into()),
                ]),
            },
        ]
    };
    let mut s = Session::new(
        &d,
        DisplayPlan {
            size: ScreenSize::new(24, 80).unwrap(),
            format: "FORM".into(),
            subfile: Some(SubfilePlan {
                format: "ROW".into(),
                first_line: 6,
                page_size: 1,
                capacity: 4,
            }),
        },
        Values::from([
            ("TITLE".into(), "Fixture".into()),
            ("AMOUNT".into(), "9007199254740992.03".into()),
        ]),
        rows,
    )
    .unwrap();
    if mode != 2 {
        s.event(Event::Down).unwrap();
    }
    if mode == 1 || mode == 4 {
        s.replace_input(&Target::Field("AMOUNT".into()), "bad")
            .unwrap();
        s.replace_input(
            &Target::Subfile {
                id: "A2".into(),
                field: "QTY".into(),
            },
            "bad",
        )
        .unwrap();
    }
    let number = if mode == 1 {
        12
    } else if mode == 3 {
        18
    } else {
        17
    };
    match s.event(Event::Function(number)).unwrap() {
        Outcome::Function(r) => Some(r),
        Outcome::ValidationErrors(_) => None,
        other => panic!("unexpected response: {other:?}"),
    }
}
