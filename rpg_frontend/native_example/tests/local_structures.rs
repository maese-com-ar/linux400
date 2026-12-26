use l400_rpg_frontend::{
    Program,
    sql::{InstructionKind, SqlProgram},
};
use l400_rpg_native_example as compiled;
use std::collections::BTreeMap;

#[test]
fn native_local_records_match_interpreted_results_errors_and_global_layout() {
    let source = include_str!("../../examples/local_structures.rpgle");
    let program = Program::compile(source).unwrap();
    let native = compiled::local_structures::program().unwrap();
    assert_eq!(program.variables(), native.variables());
    assert!(!native.variables().iter().any(|v| v.starts_with("DETAIL")));
    for input in ["-2", "0", "2", "32766", "32767", "40000"] {
        let inputs = BTreeMap::from([("Input".into(), input.into())]);
        let before = inputs.clone();
        match (program.execute(&inputs), native.execute(&inputs)) {
            (Ok(a), Ok(b)) => {
                for name in program.variables() {
                    assert_eq!(
                        a.text(&name).unwrap(),
                        b.text(&name).unwrap(),
                        "{name}/{input}"
                    );
                }
            }
            (Err(a), Err(b)) => assert_eq!(a, b, "{input}"),
            result => panic!("native/interpreted mismatch: {result:?}"),
        }
        assert_eq!(inputs, before);
    }
}

#[test]
fn compiled_local_sql_fields_have_live_scopes_and_expire_after_return() {
    let source = include_str!("../../examples/local_structure_sql.rpgle");
    let program = SqlProgram::precompile(source).unwrap();
    let native = compiled::local_structure_sql::program(&program).unwrap();
    let mut interpreted = program.host_frame(&BTreeMap::new()).unwrap();
    let mut compiled = native.host_frame(&BTreeMap::new()).unwrap();
    let mut captured = vec![];
    for native_mode in [false, true] {
        let mut calls = 0;
        let mut dispatch =
            |instruction: &l400_rpg_frontend::sql::SqlInstruction,
             scope: &mut l400_rpg_frontend::sql::HostFrame| {
                calls += 1;
                let InstructionKind::Statement(plan) = instruction.kind() else {
                    panic!("expected SELECT")
                };
                let bound = plan.bind(scope).unwrap();
                assert_eq!(bound.parameters[0].text.as_deref(), Some("7"));
                assert_eq!(scope.text("Detail.Value").unwrap(), "7");
                plan.apply_row(scope, &[Some("8".into())]).unwrap();
                captured.push(scope.clone());
                Ok::<_, ()>(())
            };
        if native_mode {
            native.execute_with(&mut compiled, &mut dispatch).unwrap();
        } else {
            program
                .execute_with(&mut interpreted, &mut dispatch)
                .unwrap();
        }
        assert_eq!(calls, 1);
    }
    for frame in [&interpreted, &compiled] {
        assert_eq!(frame.text("Result").unwrap(), "8");
        assert!(frame.text("Detail.Value").is_err());
    }
    for expired in captured {
        assert!(program.statements()[0].bind(&expired).is_err());
    }
}
