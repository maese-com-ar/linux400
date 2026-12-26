use l400_format_bindings::response::validation::{DisplayError, Outcome};
use l400_rpg_frontend::Program;
#[path = "../../format_bindings/tests/validation_model.rs"]
mod model;
const SOURCE: &str = include_str!("../examples/dds_validation.rpgle");
#[test]
fn invalid_later_verdict_leaves_form_unchanged() {
    let source = SOURCE
        .replace("Verdict.FIELD='QTY';", "Verdict.FIELD='CODE';")
        .replace("Verdict.FIELDLEN=3;", "Verdict.FIELDLEN=4;");
    let program = Program::compile(&source).unwrap();
    let b = model::binding();
    let response = program
        .bind_response(b.response(), "Reply", "Main", Some("Line"))
        .unwrap();
    let adapter = program.bind_validation(&response, "Verdict").unwrap();
    let d = l400_dspf::parse(model::SOURCE).unwrap();
    let mut s = model::session(&d);
    let before = s.render();
    assert!(program.validate_function(&adapter, &mut s, 17).is_err());
    assert_eq!(s.render(), before);
}
#[test]
fn application_error_after_principal_rejection_is_not_partial() {
    let source =
        SOURCE.to_owned() + "\nif Reply.ROWINDEX=2; Main.AMOUNT=9999999999999999.99+1; endif;\n";
    let program = Program::compile(&source).unwrap();
    let b = model::binding();
    let response = program
        .bind_response(b.response(), "Reply", "Main", Some("Line"))
        .unwrap();
    let adapter = program.bind_validation(&response, "Verdict").unwrap();
    let d = l400_dspf::parse(model::SOURCE).unwrap();
    let mut s = model::session(&d);
    let before = s.render();
    assert!(program.validate_function(&adapter, &mut s, 17).is_err());
    assert_eq!(s.render(), before);
    assert!(matches!(
        program.validate_function(&adapter, &mut s, 12).unwrap(),
        Outcome::Function(_)
    ));
}
#[test]
fn result_shape_and_alias_mismatch_are_rejected() {
    let p = Program::compile(SOURCE).unwrap();
    let b = model::binding();
    let response = p
        .bind_response(b.response(), "Reply", "Main", Some("Line"))
        .unwrap();
    for output in ["Reply", "Main", "Line", "Missing"] {
        assert!(p.bind_validation(&response, output).is_err());
    }
    let wrong =
        Program::compile(&SOURCE.replace("MSGLEN packed(3:0)", "MSGLEN packed(2:0)")).unwrap();
    assert!(wrong.bind_validation(&response, "Verdict").is_err());
}
#[test]
fn all_drafts_survive_later_failure() {
    let p = Program::compile(
        &(SOURCE.to_string()
            + "\nif Reply.ROWINDEX=2; Main.AMOUNT=9999999999999999.99+1; endif;\n"),
    )
    .unwrap();
    let b = model::binding();
    let response = p
        .bind_response(b.response(), "Reply", "Main", Some("Line"))
        .unwrap();
    let adapter = p.bind_validation(&response, "Verdict").unwrap();
    let d = l400_dspf::parse(model::SOURCE).unwrap();
    let mut s = model::session(&d);
    fn snapshot(
        b: &l400_format_bindings::ValidationBinding,
        s: &mut l400_dspf::Session<'_>,
    ) -> Vec<u8> {
        let mut result = vec![];
        assert!(
            b.function_with(s, 17, |wire, _| {
                result = wire.to_vec();
                Err(l400_format_bindings::BindingError {
                    status: l400_format_bindings::Status::Internal,
                    field: None,
                    message: "snapshot only".into(),
                })
            })
            .is_err()
        );
        result
    }
    let before = snapshot(&b, &mut s);
    let frame = s.render();
    let Err(DisplayError(message)) = p.validate_function(&adapter, &mut s, 17) else {
        panic!()
    };
    assert!(message.contains("row A3"));
    assert_eq!(frame, s.render());
    assert_eq!(before, snapshot(&b, &mut s));
}
