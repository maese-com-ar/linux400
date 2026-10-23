#![allow(dead_code)]
use l400_dspf::{DisplayFile, DisplayPlan, Record, ScreenSize, Session, SubfilePlan, Values};
use l400_format_bindings::{ResponseBinding, ValidationBinding};
pub const SOURCE: &str = include_str!("response_native/display.dds");
pub fn binding() -> ValidationBinding {
    ValidationBinding::new(&ResponseBinding::compile(SOURCE, "FORM", Some(("ROW", 4))).unwrap())
}
pub fn session(definition: &DisplayFile) -> Session<'_> {
    Session::new(
        definition,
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
            ("AMOUNT".into(), "-1.00".into()),
        ]),
        (1..=3)
            .map(|i| Record {
                id: format!("A{i}"),
                values: Values::from([
                    ("CODE".into(), format!("A{i}")),
                    ("QTY".into(), if i == 3 { "-1" } else { "1" }.into()),
                    ("NET".into(), "0.00".into()),
                ]),
            })
            .collect(),
    )
    .unwrap()
}
