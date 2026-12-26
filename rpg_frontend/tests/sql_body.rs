//! Whole supported body with caller callback. No Session or database engine.
use l400_rpg_frontend::{
    Program,
    sql::{BodyError, SqlProgram},
};
use std::collections::BTreeMap;
#[test]
fn assignments_and_nested_branches_use_the_existing_typed_interpreter() {
    let source = "**free\ndcl-s N int(5) inz(2);\ndcl-s Amount packed(8:2) inz(1.20);\ndcl-s Chosen ind;\nN+=1;Amount*=N;if Amount=3.60;Chosen=*on;if N<4;N+=2;else;N=99999;endif;else;N=99999;endif;";
    let ordinary = Program::compile(source)
        .unwrap()
        .execute(&BTreeMap::new())
        .unwrap();
    let p = SqlProgram::precompile(&format!("{source}exec sql commit;")).unwrap();
    let mut frame = p.host_frame(&BTreeMap::new()).unwrap();
    let mut called = 0;
    p.execute_with(&mut frame, |_, _| {
        called += 1;
        Ok::<_, &str>(())
    })
    .unwrap();
    assert_eq!(called, 1);
    for name in ["N", "Amount", "Chosen"] {
        assert_eq!(frame.text(name).unwrap(), ordinary.text(name).unwrap());
    }
}
#[test]
fn only_reached_sql_instructions_dispatch_and_row_bindings_drive_later_branches() {
    let p=SqlProgram::precompile("**free\ndcl-s N int(5);\ndcl-s Flag ind;\nexec sql select 4 into :N;if N=4;Flag=*on;else;exec sql rollback;endif;if Flag;N*=2;exec sql commit;endif;").unwrap();
    let mut frame = p.host_frame(&BTreeMap::new()).unwrap();
    let mut calls = vec![];
    p.execute_with(&mut frame, |sql, f| {
        calls.push(sql.column());
        if calls.len() == 1 {
            let l400_rpg_frontend::sql::InstructionKind::Statement(plan) = sql.kind() else {
                panic!()
            };
            plan.apply_row(f, &[Some("4".into())]).unwrap();
        }
        Ok::<_, &str>(())
    })
    .unwrap();
    assert_eq!(calls.len(), 2);
    assert_eq!(frame.text("N").unwrap(), "8");
    assert_eq!(frame.text("Flag").unwrap(), "*ON");
}
#[test]
fn dispatcher_error_stops_before_trailing_assignments_and_preserves_prefix() {
    let p =
        SqlProgram::precompile("**free\ndcl-s N int(5);\nN=3;\nexec sql commit;\nN=8;").unwrap();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let e = p
        .execute_with(&mut f, |_, _| Err("deliberate contract failure"))
        .unwrap_err();
    assert_eq!(
        e,
        BodyError::Sql {
            line: 4,
            column: 10,
            error: "deliberate contract failure"
        }
    );
    assert_eq!(f.text("N").unwrap(), "3");
}
#[test]
fn local_assignment_failure_is_atomic_and_never_reaches_sql() {
    let p =
        SqlProgram::precompile("**free\ndcl-s N int(5) inz(7);\nN=99999;exec sql begin;").unwrap();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let mut calls = 0;
    let e = p
        .execute_with(&mut f, |_, _| {
            calls += 1;
            Ok::<_, &str>(())
        })
        .unwrap_err();
    assert!(matches!(e, BodyError::Rpg(_)));
    assert_eq!(calls, 0);
    assert_eq!(f.text("N").unwrap(), "7");
}
#[test]
fn incompatible_frames_are_rejected_before_any_body_effects() {
    let p = SqlProgram::precompile("**free\ndcl-s N int(5);\nN=4;exec sql begin;").unwrap();
    let other =
        SqlProgram::precompile("**free\ndcl-s N char(1) inz('x');\nexec sql begin;").unwrap();
    let mut f = other.host_frame(&BTreeMap::new()).unwrap();
    let mut calls = 0;
    assert!(matches!(
        p.execute_with(&mut f, |_, _| {
            calls += 1;
            Ok::<_, &str>(())
        }),
        Err(BodyError::Rpg(_))
    ));
    assert_eq!(calls, 0);
    assert_eq!(f.text("N").unwrap(), "x");
}
#[test]
fn callback_cannot_replace_schema_and_trigger_unchecked_following_assignment() {
    let p = SqlProgram::precompile("**free\ndcl-s N int(5);\nexec sql commit;N=3;").unwrap();
    let other = SqlProgram::precompile("**free\ndcl-s X char(1);\nexec sql commit;").unwrap();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    let e = p
        .execute_with(&mut f, |_, frame| {
            *frame = other.host_frame(&BTreeMap::new()).unwrap();
            Ok::<_, &str>(())
        })
        .unwrap_err();
    assert!(matches!(e, BodyError::Rpg(_)));
    assert_eq!(f.text("N").unwrap(), "0");
}
