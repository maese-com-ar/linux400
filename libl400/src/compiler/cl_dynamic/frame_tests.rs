use super::*;
fn declaration(name: &str, width: Width, initial: Option<i64>) -> Declaration {
    Declaration {
        name: name.into(),
        width,
        initial,
    }
}
#[test]
fn two_parameters_preserve_the_same_caller_cell_alias() {
    let owner = Scope::new();
    let mut caller = CallerFrame::new(owner.clone());
    caller.define("&X", Width::Int4, 3).unwrap();
    let mut frame = Frame::bind(
        &[
            declaration("&A", Width::Int4, None),
            declaration("&B", Width::Int4, None),
        ],
        &["&A".into(), "&B".into()],
        &arguments("&X &X").unwrap(),
        &mut caller,
        &owner,
    )
    .unwrap();
    frame.write("&A", 9).unwrap();
    assert_eq!(frame.read("&B").unwrap(), 9);
    assert_eq!(frame.width("&A").unwrap(), Width::Int4);
    drop(frame);
    assert_eq!(caller.value("&X").unwrap(), 9);
}
#[test]
fn copies_and_literal_parameter_temporaries_are_independent() {
    let owner = Scope::new();
    let mut caller = CallerFrame::new(owner.clone());
    caller.define("&X", Width::Int2, 7).unwrap();
    let defs = [
        declaration("&A", Width::Int2, None),
        declaration("&L", Width::Int4, None),
    ];
    {
        let mut frame = Frame::bind(
            &defs,
            &["&A".into()],
            &arguments("&X").unwrap(),
            &mut caller,
            &owner,
        )
        .unwrap();
        let value = frame.read("&A").unwrap();
        frame.write("&L", value).unwrap();
        frame.write("&A", 8).unwrap();
        assert_eq!(frame.read("&L").unwrap(), 7);
    }
    {
        let mut frame = Frame::bind(
            &defs,
            &["&A".into()],
            &arguments("(3 (*INT 2))").unwrap(),
            &mut caller,
            &owner,
        )
        .unwrap();
        frame.write("&A", 12).unwrap();
        assert_eq!(frame.read("&L").unwrap(), 0);
    }
    assert_eq!(caller.value("&X").unwrap(), 8);
}
#[test]
fn foreign_scope_and_unbound_references_never_mutate_the_caller() {
    let owner = Scope::new();
    let mut caller = CallerFrame::new(owner.clone());
    caller.define("&X", Width::Int4, 7).unwrap();
    let defs = [declaration("&A", Width::Int4, None)];
    let params = ["&A".into()];
    assert_eq!(
        Frame::bind(
            &defs,
            &params,
            &arguments("&X").unwrap(),
            &mut caller,
            &Scope::new()
        )
        .err(),
        Some(Fault::ForeignScope)
    );
    assert_eq!(
        Frame::bind(
            &defs,
            &params,
            &arguments("&MISSING").unwrap(),
            &mut caller,
            &owner
        )
        .err(),
        Some(Fault::UnknownVariable)
    );
    assert_eq!(caller.value("&X").unwrap(), 7);
}
#[test]
fn arity_types_widths_and_parameter_initializers_fail_before_execution() {
    let owner = Scope::new();
    let mut caller = CallerFrame::new(owner.clone());
    caller.define("&X", Width::Int2, 7).unwrap();
    let defs = [declaration("&A", Width::Int4, None)];
    let params = ["&A".into()];
    for raw in [
        "",
        "'3'",
        "3",
        "(3 (*INT 2))",
        "&X",
        "(3 (*INT 4)) (4 (*INT 4))",
    ] {
        assert!(
            Frame::bind(
                &defs,
                &params,
                &arguments(raw).unwrap(),
                &mut caller,
                &owner
            )
            .is_err(),
            "{raw}"
        );
    }
    assert!(
        Frame::bind(
            &[declaration("&A", Width::Int4, Some(0))],
            &params,
            &arguments("(3 (*INT 4))").unwrap(),
            &mut caller,
            &owner
        )
        .is_err()
    );
    assert!(
        Frame::bind(
            &defs,
            &["&A".into(), "&A".into()],
            &arguments("(3 (*INT 4)) (4 (*INT 4))").unwrap(),
            &mut caller,
            &owner
        )
        .is_err()
    );
    assert_eq!(caller.value("&X").unwrap(), 7);
}
#[test]
fn a_failed_write_keeps_the_prior_referenced_value() {
    let owner = Scope::new();
    let mut caller = CallerFrame::new(owner.clone());
    caller.define("&X", Width::Int2, 32767).unwrap();
    let mut frame = Frame::bind(
        &[declaration("&A", Width::Int2, None)],
        &["&A".into()],
        &arguments("&X").unwrap(),
        &mut caller,
        &owner,
    )
    .unwrap();
    assert_eq!(frame.write("&A", 32768), Err(Fault::Overflow));
    assert_eq!(frame.read("&A").unwrap(), 32767);
    assert_eq!(frame.read("&UNKNOWN"), Err(Fault::UnknownVariable));
}
#[test]
fn declaration_and_cell_capacities_and_names_are_bounded() {
    let owner = Scope::new();
    let mut caller = CallerFrame::new(owner.clone());
    caller.define("&X", Width::Int4, 0).unwrap();
    assert_eq!(
        caller.define("&x", Width::Int4, 0),
        Err(Fault::DuplicateName)
    );
    assert_eq!(
        caller.define("&1BAD", Width::Int4, 0),
        Err(Fault::InvalidName)
    );
    let defs = (0..129)
        .map(|i| declaration(&format!("&N{i}"), Width::Int4, None))
        .collect::<Vec<_>>();
    assert!(Frame::bind(&defs, &[], &[], &mut caller, &owner).is_err());
    assert!(
        Frame::bind(
            &[
                declaration("&A", Width::Int4, None),
                declaration("&a", Width::Int4, None)
            ],
            &[],
            &[],
            &mut caller,
            &owner
        )
        .is_err()
    );
}
