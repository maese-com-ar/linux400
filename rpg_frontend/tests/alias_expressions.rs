use l400_rpg_frontend::{
    ExecutionLimits, Program,
    sql::{BodyError, SqlProgram},
};
use std::collections::BTreeMap;
fn run(source: &str) -> l400_rpg_frontend::Execution {
    Program::compile(source)
        .unwrap()
        .execute(&BTreeMap::new())
        .unwrap()
}
#[test]
fn aliasing_const_temporaries_and_nested_short_circuit_calls_execute_in_order() {
    let e = run(include_str!("../examples/reference_expressions.rpgle"));
    for (name, value) in [
        ("Alias", "4"),
        ("Temp", "5"),
        ("Observe", "5"),
        ("Expr", "4"),
        ("Nested", "7"),
        ("N", "6"),
        ("Calls", "0"),
        ("Recursive", "4"),
        ("Compound", "22"),
        ("LoopCount", "5"),
        ("Label", "B  "),
        ("Saw", "B  "),
        ("Ready", "*ON"),
    ] {
        assert_eq!(e.text(name).unwrap(), value, "{name}");
    }
}
#[test]
fn const_reference_observes_live_changes_through_another_alias() {
    let e = run(
        "**free\ndcl-s N int(5) inz(1);\ndcl-s R int(5);\nF(N:N);dcl-proc F;dcl-pi *n;A int(5);B int(5) const;end-pi;A+=1;R=B;end-proc;",
    );
    assert_eq!(e.text("R").unwrap(), "2");
}
#[test]
fn reference_forwarding_and_lexical_globals_keep_the_same_storage() {
    let e = run(
        "**free\ndcl-s N int(5) inz(1);\ndcl-s Seen int(5);\nOuter(N);dcl-proc Outer;dcl-pi *n;A int(5);end-pi;Inner(A);A+=1;end-proc;dcl-proc Inner;dcl-pi *n;B int(5);end-pi;B+=1;Seen=N;end-proc;",
    );
    assert_eq!(e.text("N").unwrap(), "3");
    assert_eq!(e.text("Seen").unwrap(), "2");
}
#[test]
fn const_conversion_creates_a_readonly_temporary_instead_of_a_live_alias() {
    let e = run(
        "**free\ndcl-s N int(5) inz(1);\ndcl-s Seen packed(6:2);\nF(N:N);dcl-proc F;dcl-pi *n;A int(5);B packed(6:2) const;end-pi;A+=1;Seen=B;end-proc;",
    );
    assert_eq!(e.text("N").unwrap(), "2");
    assert_eq!(e.text("Seen").unwrap(), "1.00");
}
#[test]
fn constants_cannot_be_written_or_forwarded_as_mutable_references() {
    for body in ["C+=1;", "Set(C);", "exec sql select 1 into :C;"] {
        assert!(SqlProgram::precompile(&format!("**free\ndcl-s N int(5);\nP(N);exec sql commit;dcl-proc P;dcl-pi *n;C int(5) const;end-pi;{body}end-proc;dcl-proc Set;dcl-pi *n;X int(5);end-pi;X=1;end-proc;")).is_err(),"{body}");
    }
    for arg in ["1", "N+1", "Text"] {
        assert!(Program::compile(&format!("**free\ndcl-s N int(5);\ndcl-s Text char(1);\nP({arg});dcl-proc P;dcl-pi *n;A int(5);end-pi;end-proc;")).is_err());
    }
}
#[test]
fn calls_work_in_returns_conditions_arguments_and_recursive_expressions() {
    let e = run(
        "**free\ndcl-s N int(5);\nif Positive(Sum(3));N=Sum(2)+Sum(1);endif;dcl-proc Sum;dcl-pi *n int(5);X int(5) value;end-pi;if X=0;return 0;endif;return Sum(X-1)+X;end-proc;dcl-proc Positive;dcl-pi *n ind;X int(5) value;end-pi;return X>0;end-proc;",
    );
    assert_eq!(e.text("N").unwrap(), "4");
}
#[test]
fn argument_effects_and_compound_assignment_use_the_published_profile_order() {
    let e = run(
        "**free\ndcl-s N int(5) inz(1);\ndcl-s R int(5);\nR=Pair(Bump(N):N);N+=Bump(N);dcl-proc Bump;dcl-pi *n int(5);A int(5);end-pi;A+=1;return A;end-proc;dcl-proc Pair;dcl-pi *n int(5);A int(5) value;B int(5) value;end-pi;return A*10+B;end-proc;",
    );
    assert_eq!(e.text("R").unwrap(), "22");
    assert_eq!(e.text("N").unwrap(), "6");
}
#[test]
fn nested_expression_budget_and_depth_are_bounded_before_stack_exhaustion() {
    let p = Program::compile(
        "**free\ndcl-s N int(5);\nN=F();dcl-proc F;dcl-pi *n int(5);end-pi;return F();end-proc;",
    )
    .unwrap();
    assert!(
        p.execute_with_limits(
            &BTreeMap::new(),
            ExecutionLimits {
                steps: 16,
                call_depth: 2
            }
        )
        .unwrap_err()
        .message
        .contains("depth")
    );
    let source = format!(
        "**free\ndcl-s N int(5);\nN={}1{};dcl-proc F;dcl-pi *n int(5);X int(5) value;end-pi;return X;end-proc;",
        "F(".repeat(40),
        ")".repeat(40)
    );
    assert!(Program::compile(&source).is_err());
    assert!(Program::compile("**free\ndcl-proc F;dcl-pi").is_err());
}
#[test]
fn sql_activation_merge_keeps_reference_aliases_live_and_rejects_expired_views() {
    let p=SqlProgram::precompile("**free\ndcl-s N int(5) inz(1);\nF(N);dcl-proc F;dcl-pi *n;A int(5);end-pi;exec sql select 9 into :A;end-proc;").unwrap();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let mut saved = None;
    p.execute_with(&mut f, |i, active| {
        let l400_rpg_frontend::sql::InstructionKind::Statement(plan) = i.kind() else {
            panic!()
        };
        plan.apply_row(active, &[Some("9".into())]).unwrap();
        assert_eq!(active.text("N").unwrap(), "9");
        saved = Some(active.clone());
        Ok::<_, &str>(())
    })
    .unwrap();
    assert_eq!(f.text("N").unwrap(), "9");
    assert!(
        p.statements()[0]
            .validate_frame(saved.as_ref().unwrap())
            .is_err()
    );
}
#[test]
fn invalid_sql_callback_context_does_not_corrupt_the_real_frame() {
    let p = SqlProgram::precompile("**free\ndcl-s N int(5) inz(7);\nexec sql select 1 into :N;")
        .unwrap();
    let other =
        SqlProgram::precompile("**free\ndcl-s X int(5);\nexec sql select 1 into :X;").unwrap();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    assert!(matches!(
        p.execute_with(&mut f, |_, view| {
            *view = other.host_frame(&BTreeMap::new()).unwrap();
            Ok::<_, &str>(())
        }),
        Err(BodyError::Rpg(_))
    ));
    assert_eq!(f.text("N").unwrap(), "7");
}
