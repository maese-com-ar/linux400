use l400_rpg_frontend::service_producer::BorrowedProgram;
#[test]
fn borrowed_emission_preserves_source_literals_instead_of_rewriting_rust_text() {
    let p=BorrowedProgram::compile("**free\ndcl-s Label char(13) inz('NativeService');dcl-proc Read;dcl-pi *n char(13);end-pi;return Label;end-proc;").unwrap();
    let code = p.emit_rust_module(&["READ"]).unwrap();
    assert!(
        code.contains("\"NativeService\""),
        "User character literal was rewritten"
    );
    assert!(code.contains("impl BorrowedService"));
    assert!(!code.contains("ControlBudget::new"));
}
