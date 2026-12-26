use l400_rpg_frontend::{
    Program,
    debug::{Command, Options, Status},
};
use std::collections::BTreeMap;
#[test]
fn inspected_reference_and_exact_decimal_values_match_actual_compiled_rpg() {
    let source = include_str!("../../examples/debug_values.rpgle");
    let program = Program::compile(source).unwrap();
    let native = l400_rpg_native_example::debug_values::program().unwrap();
    for n in ["-2", "0", "1", "32765", "32766"] {
        let inputs = BTreeMap::from([("N".into(), n.into())]);
        let mut snapshots = vec![];
        let observed = program
            .debug(&inputs, &Options::default(), |s| {
                snapshots.push(s.clone());
                Command::StepInto
            })
            .unwrap();
        let compiled = native.execute(&inputs);
        match compiled {
            Ok(execution) => {
                assert_eq!(observed.status, Status::Completed);
                for name in program.variables() {
                    assert_eq!(
                        observed.globals.text(&name).unwrap(),
                        execution.text(&name).unwrap()
                    );
                }
            }
            Err(d) => assert_eq!(observed.status, Status::Failed(d)),
        }
        assert!(snapshots.iter().any(|s| {
            s.variables
                .get("PRICE")
                .is_some_and(|v| v.text == "9007199254740992.03")
        }));
    }
}
