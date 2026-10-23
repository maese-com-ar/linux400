use l400_rpg_frontend::{
    ExecutionLimits, Program,
    sql::{BodyError, SqlProgram},
};
use std::collections::BTreeMap;
fn execute(body: &str) -> l400_rpg_frontend::Execution {
    Program::compile(&format!(
        "**free\ndcl-s N int(5);\ndcl-s Total int(5);\ndcl-s Flag ind;\n{body}"
    ))
    .unwrap()
    .execute(&BTreeMap::new())
    .unwrap()
}
#[test]
fn while_pretests_and_until_posttests_the_condition() {
    assert_eq!(execute("dow N>0;N+=1;enddo;").text("N").unwrap(), "0");
    assert_eq!(execute("dou N>=0;N+=1;enddo;").text("N").unwrap(), "1");
    assert_eq!(execute("dow N<4;N+=1;enddo;").text("N").unwrap(), "4");
}
#[test]
fn iterate_until_still_tests_bottom_condition_and_leave_targets_innermost_loop() {
    let e = execute(
        "dou N>=2;N+=1;iter;N=99999;enddo;dow N<4;N+=1;dou *off;Total+=1;leave;enddo;enddo;",
    );
    assert_eq!(e.text("N").unwrap(), "4");
    assert_eq!(e.text("Total").unwrap(), "2");
}
#[test]
fn nested_if_leave_and_iter_propagate_to_the_correct_loop() {
    let e = execute("dow N<5;N+=1;if N=2;iter;endif;if N=4;leave;endif;Total+=N;enddo;");
    assert_eq!(e.text("N").unwrap(), "4");
    assert_eq!(e.text("Total").unwrap(), "4");
}
#[test]
fn internal_forward_calls_share_typed_globals_and_return_only_from_the_procedure() {
    let e = execute(
        "First();Total=N;return;N=99999;dcl-proc First;dcl-pi *n;end-pi;Second();N+=10;return;N=99999;end-proc;dcl-proc Second;N+=1;end-proc;",
    );
    assert_eq!(e.text("N").unwrap(), "11");
    assert_eq!(e.text("Total").unwrap(), "11");
}
#[test]
fn until_runs_procedures_and_preserves_decimal_semantics() {
    let p=Program::compile("**free\ndcl-s N int(5);\ndcl-s Amount packed(8:2);\ndcl-s Price packed(5:2) inz(1.25);\ndou N>=3;AddPrice();N+=1;enddo;dcl-proc AddPrice;Amount+=Price*2;end-proc;").unwrap();
    assert_eq!(
        p.execute(&BTreeMap::new()).unwrap().text("Amount").unwrap(),
        "7.50"
    );
}
#[test]
fn malformed_loops_calls_interfaces_and_unsupported_scope_are_diagnosed() {
    for body in [
        "leave;",
        "iter;",
        "dow 1;enddo;",
        "dou *on;endif;",
        "dow *on;",
        "enddo;",
        "Missing();",
        "P(1);dcl-proc P;end-proc;",
        "dcl-proc P export;end-proc;",
        "dcl-proc P;dcl-pi *n int(5);end-pi;end-proc;",
        "dcl-proc P;dcl-pi *n;N int(5);end-pi;end-proc;",
        "dcl-proc P;dcl-s Local int(5);end-proc;",
        "dcl-proc P;return 1;end-proc;",
        "dcl-proc P;leave;end-proc;",
        "dcl-proc P;end-proc;dcl-proc p;end-proc;",
        "dcl-proc N;end-proc;",
        "dcl-proc P;dcl-proc Q;end-proc;end-proc;",
        "dcl-proc P;end-proc;N=3;",
    ] {
        assert!(
            Program::compile(&format!("**free\ndcl-s N int(5);\n{body}")).is_err(),
            "{body}"
        );
    }
}
#[test]
fn instruction_and_call_depth_budgets_stop_without_hanging_or_extra_effects() {
    let p =
        SqlProgram::precompile("**free\ndcl-s N int(5);\ndow *on;enddo;exec sql commit;").unwrap();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let e = p
        .execute_with_limits(
            &mut f,
            ExecutionLimits {
                steps: 8,
                call_depth: 2,
            },
            |_, _| Ok::<_, &str>(()),
        )
        .unwrap_err();
    assert!(matches!(e,BodyError::Rpg(ref d) if d.message.contains("budget")));
    let p = SqlProgram::precompile(
        "**free\ndcl-s N int(5);\nP();exec sql commit;dcl-proc P;N+=1;P();end-proc;",
    )
    .unwrap();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let e = p
        .execute_with_limits(
            &mut f,
            ExecutionLimits {
                steps: 100,
                call_depth: 2,
            },
            |_, _| Ok::<_, &str>(()),
        )
        .unwrap_err();
    assert!(matches!(e,BodyError::Rpg(ref d) if d.message.contains("depth")));
    assert_eq!(f.text("N").unwrap(), "2");
}
#[test]
fn invalid_limits_and_procedure_count_are_rejected() {
    let p = Program::compile("**free\ndcl-s N int(5);\nN=3;").unwrap();
    for limits in [
        ExecutionLimits {
            steps: 0,
            call_depth: 1,
        },
        ExecutionLimits {
            steps: 100001,
            call_depth: 1,
        },
        ExecutionLimits {
            steps: 1,
            call_depth: 0,
        },
        ExecutionLimits {
            steps: 1,
            call_depth: 33,
        },
    ] {
        assert!(p.execute_with_limits(&BTreeMap::new(), limits).is_err());
    }
    let defs = (0..33)
        .map(|n| format!("dcl-proc P{n};end-proc;"))
        .collect::<String>();
    assert!(
        Program::compile(&format!("**free\n{defs}"))
            .unwrap_err()
            .message
            .contains("32")
    );
}
#[test]
fn native_backend_rejects_unimplemented_control_flow_instead_of_dropping_it() {
    for body in [
        "dow *off;enddo;",
        "if *off;return;endif;",
        "dcl-proc P;end-proc;",
        "P();dcl-proc P;end-proc;",
    ] {
        let p = Program::compile(&format!("**free\n{body}")).unwrap();
        assert!(
            p.emit_rust_module()
                .unwrap_err()
                .message
                .contains("interpreted")
        );
        assert!(p.emit_c_module("sample").is_err());
    }
}
#[test]
fn sql_in_loops_and_unused_procedures_is_discovered_before_ordinary_or_native_execution() {
    let p=SqlProgram::precompile("**free\ndcl-s N int(5);\nN=99999;dow *off;exec sql begin;enddo;dcl-proc P;exec sql rollback;end-proc;").unwrap();
    assert_eq!(p.instructions().len(), 2);
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let mut calls = 0;
    let error = p
        .execute_with(&mut f, |_, _| {
            calls += 1;
            Ok::<_, &str>(())
        })
        .unwrap_err();
    assert!(matches!(error, BodyError::Rpg(_)));
    assert_eq!(calls, 0);
    assert!(Program::compile("**free\ndcl-proc P;exec sql rollback;end-proc;").is_err());
}
