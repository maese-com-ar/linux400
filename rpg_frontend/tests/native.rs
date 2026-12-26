use l400_rpg_frontend::{
    Diagnostic, Execution, Program,
    native::{self, Field, Kind, NativeProgram, Site, Structure},
};
use std::collections::BTreeMap;
fn finish(frame: native::Frame) -> Result<Execution, Diagnostic> {
    Ok(frame.finish())
}
const SITE: Site = Site::new(2, 7);

#[test]
fn native_layout_retains_canonical_inputs_and_fresh_initial_values() {
    let program = NativeProgram::new(
        &[Field {
            name: "N",
            kind: Kind::Packed(4, 2),
            initial: "1.20",
            site: SITE,
        }],
        &[],
        finish,
    )
    .unwrap();
    assert_eq!(
        program
            .execute(&BTreeMap::new())
            .unwrap()
            .text("N")
            .unwrap(),
        "1.20"
    );
    assert_eq!(
        program
            .execute(&BTreeMap::from([("n".into(), "2.00".into())]))
            .unwrap()
            .text("N")
            .unwrap(),
        "2.00"
    );
    assert_eq!(
        program
            .execute(&BTreeMap::new())
            .unwrap()
            .text("N")
            .unwrap(),
        "1.20"
    );
    for inputs in [
        BTreeMap::from([("N".into(), "01.00".into())]),
        BTreeMap::from([("N".into(), "1.00".into()), ("n".into(), "2.00".into())]),
        BTreeMap::from([("NOPE".into(), "1".into())]),
    ] {
        let before = inputs.clone();
        assert!(program.execute(&inputs).is_err());
        assert_eq!(inputs, before);
    }
}
#[test]
fn invalid_native_layouts_and_initializers_are_rejected() {
    for (name, kind, initial) in [
        ("X", Kind::Character(0), ""),
        ("X", Kind::Packed(32, 0), "0"),
        ("X", Kind::Packed(4, 5), "0"),
        ("X", Kind::Indicator, "yes"),
        ("MISSING.X", Kind::Indicator, "*OFF"),
    ] {
        let error = NativeProgram::new(
            &[Field {
                name,
                kind,
                initial,
                site: SITE,
            }],
            &[],
            finish,
        )
        .unwrap_err();
        assert_eq!(error.line, 2);
    }
    let f = Field {
        name: "N",
        kind: Kind::Indicator,
        initial: "*OFF",
        site: SITE,
    };
    assert!(NativeProgram::new(&[f, f], &[], finish).is_err());
    assert!(
        NativeProgram::new(
            &[],
            &[Structure {
                name: "EMPTY",
                site: SITE
            }],
            finish
        )
        .is_err()
    );
    assert!(
        NativeProgram::new(
            &[f],
            &[Structure {
                name: "N",
                site: SITE
            }],
            finish
        )
        .is_err()
    );
    let fields = (0..17).map(|i| format!("C{i}")).collect::<Vec<_>>();
    let fields = fields
        .iter()
        .map(|name| Field {
            name,
            kind: Kind::Character(4096),
            initial: "",
            site: SITE,
        })
        .collect::<Vec<_>>();
    assert!(NativeProgram::new(&fields, &[], finish).is_err());
}
#[test]
fn emission_is_deterministic_and_never_inserts_source_as_rust_code() {
    let program = Program::compile(
        r#"**free
dcl-s Text char(32) inz('quote \" // ;');
if *on; Text='safe'; endif;
"#,
    )
    .unwrap();
    let first = program.emit_rust_module().unwrap();
    assert_eq!(first, program.emit_rust_module().unwrap());
    assert!(first.contains("\\\""));
    assert!(first.contains("let _condition = true;"));
    assert!(first.contains("if _condition {"));
    assert!(!first.contains("Program::compile"));
    assert!(!first.contains("ExprKind"));
}
