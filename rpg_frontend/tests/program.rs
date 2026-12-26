use l400_rpg_frontend::Program;
use std::collections::BTreeMap;
fn run(source: &str) -> l400_rpg_frontend::Execution {
    Program::compile(source)
        .unwrap()
        .execute(&BTreeMap::new())
        .unwrap()
}

#[test]
fn declarations_initializers_case_and_qualified_fields_are_typed() {
    let p=Program::compile("**free\ndcl-s Count packed(10:0) inz(2);\ndcl-s Flag ind inz(*off);\ndcl-ds Row qualified;\nName char(8) inz('Same');\nend-ds;\ncount += 3;\nFLAG = *on;").unwrap();
    let out = p.execute(&BTreeMap::new()).unwrap();
    assert_eq!(out.text("cOuNt").unwrap(), "5");
    assert_eq!(out.text("row.name").unwrap(), "Same    ");
    assert!(out.indicator("FLAG").unwrap());
    assert_eq!(p.variables(), ["COUNT", "FLAG", "ROW.NAME"]);
}
#[test]
fn exact_arithmetic_and_precedence_produce_values_above_binary64_precision() {
    let out = run(
        "**free\ndcl-s Price packed(8:2) inz(999999.99);\ndcl-s Qty packed(10:0) inz(9999999999);\ndcl-s Amount packed(18:2);\nAmount = Price * Qty;\nQty = (2 + 3) * 4 - 1;\nQty *= 2;\nQty -= 1;",
    );
    assert_eq!(out.text("Amount").unwrap(), "9999999899000000.01");
    assert_eq!(out.text("Qty").unwrap(), "37");
}
#[test]
fn if_else_indicators_and_short_circuit_boolean_expressions_work() {
    let out = run(
        "**free\ndcl-s A ind;\ndcl-s B ind;\ndcl-s N packed(4:0);\nA = *off and (9999999999999999999999999999999 * 9999999999999999999999999999999 > 1);\nB = not A or *off;\nif B and (2 < 3);\nN=7;\nelse;\nN=9;\nendif;",
    );
    assert!(!out.indicator("A").unwrap());
    assert!(out.indicator("B").unwrap());
    assert_eq!(out.text("N").unwrap(), "7");
}
#[test]
fn strings_preserve_quotes_comments_and_semicolons_and_compare_with_blank_padding() {
    let out = run(
        "**free\n// comment\ndcl-s Text char(16) inz('O''Brien;//');\ndcl-s Eq ind;\nEq = Text = 'O''Brien;//';\n// Text = 'ignored';",
    );
    assert_eq!(out.text("Text").unwrap(), "O'Brien;//      ");
    assert!(out.indicator("Eq").unwrap());
}
#[test]
fn mixed_scale_comparison_does_not_overflow_by_alignment() {
    let out = run(
        "**free\ndcl-s Big packed(31:0) inz(9999999999999999999999999999999);\ndcl-s Small packed(31:31) inz(0.0000000000000000000000000000001);\ndcl-s Result ind;\nResult = Big > Small and -Big < -Small and 0 = 0.00;",
    );
    assert!(out.indicator("Result").unwrap());
}
#[test]
fn arithmetic_reduces_trailing_zero_scale_without_rounding() {
    let out = run("**free\ndcl-s X packed(31:31) inz(0.1);\nX = X * X;");
    assert_eq!(out.text("X").unwrap(), format!("0.01{}", "0".repeat(29)));
}
#[test]
fn input_and_runtime_failures_preserve_inputs_and_have_assignment_locations() {
    let p = Program::compile("**free\ndcl-s Qty packed(2:0);\nQty=1;\nQty=999;").unwrap();
    let inputs = BTreeMap::from([("QTY".into(), "42".into())]);
    let before = inputs.clone();
    let error = p.execute(&inputs).unwrap_err();
    assert_eq!(error.line, 4);
    assert_eq!(inputs, before);
    assert!(
        p.execute(&BTreeMap::from([("QTY".into(), "01".into())]))
            .is_err()
    );
    assert!(
        p.execute(&BTreeMap::from([
            ("QTY".into(), "1".into()),
            ("qty".into(), "2".into())
        ]))
        .is_err()
    );
}
#[test]
fn precision_loss_overflow_and_character_truncation_are_explicit_errors() {
    for body in [
        "dcl-s N packed(4:2); N=1.231;",
        "dcl-s N packed(31:0); N=9999999999999999999999999999999*9999999999999999999999999999999;",
        "dcl-s S char(2); S='long';",
    ] {
        let p = Program::compile(&format!("**free\n{body}")).unwrap();
        assert!(p.execute(&BTreeMap::new()).is_err());
    }
    let out = run("**free\ndcl-s N packed(4:2);\nN=1.2300;");
    assert_eq!(out.text("N").unwrap(), "1.23");
}
#[test]
fn execution_storage_is_fresh_and_conditions_can_skip_arithmetic_errors() {
    let p =
        Program::compile("**free\ndcl-s N packed(4:0) inz(1);\nN+=1;\nif *off; N=99999; endif;")
            .unwrap();
    assert_eq!(p.execute(&BTreeMap::new()).unwrap().text("N").unwrap(), "2");
    assert_eq!(p.execute(&BTreeMap::new()).unwrap().text("N").unwrap(), "2");
}
#[test]
fn diagnostics_reject_unsupported_language_and_type_mismatches() {
    for body in [
        "dcl-s N int(10);",
        "dcl-s A char(2) inz(+'x');",
        "dcl-s A packed(0:0);",
        "dcl-s A packed(4:5);",
        "dcl-s A ind; A=1;",
        "dcl-s A packed(4:0); if A; endif;",
        "dcl-s A packed(4:0); A=1/2;",
        "exec sql select 1;",
        "callp Test();",
        "chain Key File;",
        "dcl-s A packed(4:0); A=%dec('1':2:0);",
        "dcl-s A char(1); dcl-s a char(2);",
        "dcl-ds R qualified; end-ds;",
    ] {
        let error = Program::compile(&format!("**free\n{body}")).unwrap_err();
        assert!(error.line >= 2 && error.column >= 1);
        assert!(!error.message.is_empty());
    }
    assert!(Program::compile("     C     EVAL X = 1").is_err());
    assert!(Program::compile("**free\ndcl-s X char(2) inz('é');").is_err());
}
#[test]
fn parser_limits_apply_before_unbounded_trees_or_storage() {
    assert!(Program::compile(&" ".repeat(65537)).is_err());
    let deep = format!(
        "**free\ndcl-s X packed(4:0); X={}1{};",
        "(".repeat(100),
        ")".repeat(100)
    );
    assert!(Program::compile(&deep).is_err());
    let chain = format!(
        "**free\ndcl-s X packed(4:0); X={};",
        vec!["1"; 100].join("+")
    );
    assert!(Program::compile(&chain).is_err());
    let storage = format!(
        "**free\n{}",
        (0..17)
            .map(|n| format!("dcl-s C{n} char(4096);\n"))
            .collect::<String>()
    );
    assert!(Program::compile(&storage).is_err());
    let variables = format!(
        "**free\n{}",
        (0..257)
            .map(|n| format!("dcl-s C{n} ind;\n"))
            .collect::<String>()
    );
    assert!(Program::compile(&variables).is_err());
}
