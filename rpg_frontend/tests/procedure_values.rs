use l400_rpg_frontend::{
    Program,
    sql::{BodyError, SqlProgram},
};
use std::collections::BTreeMap;
#[test]
fn value_parameters_are_copies_and_locals_shadow_globals_without_escaping() {
    let p=Program::compile("**free\ndcl-s N int(5) inz(3);\ndcl-s Result int(5);\nResult=Double(N);dcl-proc Double;dcl-pi *n int(5);N int(5) value;end-pi;dcl-s Local int(5) inz(2);N*=Local;return N;end-proc;").unwrap();
    let e = p.execute(&BTreeMap::new()).unwrap();
    assert_eq!(e.text("N").unwrap(), "3");
    assert_eq!(e.text("Result").unwrap(), "6");
    assert!(e.text("Local").is_err());
    assert_eq!(p.variables(), ["N", "RESULT"]);
}
#[test]
fn fresh_locals_reinitialize_each_call_and_nested_calls_keep_their_activation() {
    let p=Program::compile("**free\ndcl-s N int(5);\ndcl-s Total int(5);\nN=Counter();Total=Counter();dcl-proc Counter;dcl-pi *n int(5);end-pi;dcl-s Temp int(5) inz(7);Temp+=1;return Temp;end-proc;").unwrap();
    let e = p.execute(&BTreeMap::new()).unwrap();
    assert_eq!(e.text("N").unwrap(), "8");
    assert_eq!(e.text("Total").unwrap(), "8");
    let p=Program::compile("**free\ndcl-s Result int(5);\nResult=Sum(3);dcl-proc Sum;dcl-pi *n int(5);N int(5) value;end-pi;dcl-s Child int(5);if N=0;return 0;endif;Child=Sum(N-1);return N+Child;end-proc;").unwrap();
    assert_eq!(
        p.execute(&BTreeMap::new()).unwrap().text("Result").unwrap(),
        "6"
    );
}
#[test]
fn exact_decimal_character_and_indicator_arguments_and_results_are_typed() {
    let p=Program::compile("**free\ndcl-s Amount packed(8:2);\ndcl-s Name char(5);\ndcl-s Flag ind;\nAmount=Line(12.50:2);Name=Pad('ok');Flag=Invert(*off);dcl-proc Line;dcl-pi *n packed(8:2);Price packed(8:2) value;Qty int(5) value;end-pi;dcl-s Result packed(8:2);Result=Price*Qty;return Result;end-proc;dcl-proc Pad;dcl-pi *n char(5);Text char(5) value;end-pi;return Text;end-proc;dcl-proc Invert;dcl-pi *n ind;Value ind value;end-pi;return not Value;end-proc;").unwrap();
    let e = p.execute(&BTreeMap::new()).unwrap();
    assert_eq!(e.text("Amount").unwrap(), "25.00");
    assert_eq!(e.text("Name").unwrap(), "ok   ");
    assert_eq!(e.text("Flag").unwrap(), "*ON");
}
#[test]
fn void_parameters_can_update_globals_but_do_not_copy_out_arguments() {
    let p=Program::compile("**free\ndcl-s N int(5) inz(2);\ndcl-s Total int(5);\nAdd(N);dcl-proc Add;dcl-pi *n;Value int(5) value;end-pi;Value+=3;Total=Value;end-proc;").unwrap();
    let e = p.execute(&BTreeMap::new()).unwrap();
    assert_eq!(e.text("N").unwrap(), "2");
    assert_eq!(e.text("Total").unwrap(), "5");
}
#[test]
fn argument_and_return_coercion_errors_preserve_the_callers_assignment_target() {
    for (arg, result) in [("40000", "N"), ("1", "40000")] {
        let p=SqlProgram::precompile(&format!("**free\ndcl-s Result int(5) inz(7);\nResult=F({arg});exec sql commit;dcl-proc F;dcl-pi *n int(5);N int(5) value;end-pi;return {result};end-proc;")).unwrap();
        let mut f = p.host_frame(&BTreeMap::new()).unwrap();
        let mut calls = 0;
        assert!(matches!(
            p.execute_with(&mut f, |_, _| {
                calls += 1;
                Ok::<_, &str>(())
            }),
            Err(BodyError::Rpg(_))
        ));
        assert_eq!(calls, 0);
        assert_eq!(f.text("Result").unwrap(), "7");
    }
}
#[test]
fn malformed_interfaces_and_unsupported_call_forms_reject_before_execution() {
    for source in [
        "R=F(1);dcl-proc F;dcl-pi *n int(5);N int(5);end-pi;return N;end-proc;",
        "R=F();dcl-proc F;dcl-pi *n int(5);end-pi;end-proc;",
        "R=F('x');dcl-proc F;dcl-pi *n int(5);N int(5) value;end-pi;return N;end-proc;",
        "F();dcl-proc F;dcl-pi *n int(5);end-pi;return 1;end-proc;",
        "R=F();dcl-proc F;return;end-proc;",
        "R=F();dcl-proc F;dcl-pi *n int(5);end-pi;dcl-s F int(5);return F;end-proc;",
    ] {
        assert!(
            Program::compile(&format!("**free\ndcl-s R int(5);\n{source}")).is_err(),
            "{source}"
        );
    }
}
#[test]
fn sql_local_hosts_require_a_live_scope_instead_of_a_homonymous_global() {
    let p=SqlProgram::precompile("**free\ndcl-s N int(5) inz(100);\ndcl-s R int(5);\nR=F(7);dcl-proc F;dcl-pi *n int(5);N int(5) value;end-pi;exec sql select :N+1 into :N;return N;end-proc;").unwrap();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let plan = p.statements()[0];
    assert!(plan.bind(&f).is_err());
    let mut saved = None;
    p.execute_with(&mut f, |instruction, active| {
        let l400_rpg_frontend::sql::InstructionKind::Statement(plan) = instruction.kind() else {
            panic!()
        };
        assert_eq!(
            plan.bind(active).unwrap().parameters[0].text.as_deref(),
            Some("7")
        );
        plan.apply_row(active, &[Some("8".into())]).unwrap();
        saved = Some(active.clone());
        Ok::<_, &str>(())
    })
    .unwrap();
    assert_eq!(f.text("N").unwrap(), "100");
    assert_eq!(f.text("R").unwrap(), "8");
    assert!(plan.bind(saved.as_ref().unwrap()).is_err());
}
#[test]
fn internal_procedure_sql_contract_keeps_the_pre_import_representation() {
    let program=SqlProgram::precompile("**free\ndcl-s R int(5);R=F();exec sql commit;dcl-proc F;dcl-pi *n int(5);end-pi;return 1;end-proc;").unwrap();
    let contract = program.native_contract();
    assert!(contract.contains("Procedure { name: \"F\", body:"));
    assert!(!contract.contains("external:"));
    assert!(
        program
            .emit_rust_module()
            .unwrap()
            .contains(&format!("{contract:?}"))
    );
}
