#[path = "../../examples/support/record_demo.rs"]
mod demo;
use l400_rpg_frontend::{ExecutionLimits, Program};
use l400_rpg_native_example::{column_control, column_invoice, column_records};
use std::collections::BTreeMap;

#[test]
fn traditional_invoice_matches_the_typed_interpreter_in_both_branches() {
    let interpreted =
        Program::compile_fixed(include_str!("../../examples/column_invoice.rpgle")).unwrap();
    let compiled = column_invoice::program().unwrap();
    for (qty, price, total, posted) in [
        ("3", "12.50", "37.00", "*ON"),
        ("1", "0.01", "-0.49", "*OFF"),
        ("2", "18.75", "37.00", "*ON"),
    ] {
        let inputs = BTreeMap::from([("Qty".into(), qty.into()), ("Price".into(), price.into())]);
        let expected = interpreted.execute(&inputs).unwrap();
        let actual = compiled.execute(&inputs).unwrap();
        for name in interpreted.variables() {
            assert_eq!(expected.text(&name), actual.text(&name), "{name}");
        }
        assert_eq!(actual.text("Total").unwrap(), total);
        assert_eq!(actual.text("Posted").unwrap(), posted);
    }
}
#[test]
fn fixed_source_compiles_to_native_control_flow_and_real_record_renderers() {
    let p = column_records::program().unwrap();
    let n = demo::run_with(
        |name, binding| p.bind_record(name, binding),
        |records| p.execute_records(records),
    )
    .unwrap();
    let i = demo::run().unwrap();
    assert_eq!(
        (
            n.qty,
            n.net,
            n.names,
            n.rejected,
            n.screen_pages,
            n.report_pages
        ),
        (
            i.qty,
            i.net,
            i.names,
            i.rejected,
            i.screen_pages,
            i.report_pages
        )
    );
}
#[test]
fn compiled_fixed_loops_and_runtime_locations_match_interpreter() {
    let s = include_str!("../fixtures/column_control.rpgle");
    let p = Program::compile_fixed(s).unwrap();
    let n = column_control::program().unwrap();
    for phase in [0, 1] {
        let input = BTreeMap::from([("Phase".into(), phase.to_string())]);
        match (p.execute(&input), n.execute(&input)) {
            (Ok(a), Ok(b)) => {
                for name in p.variables() {
                    assert_eq!(a.text(&name), b.text(&name));
                }
                assert_eq!(b.text("N").unwrap(), "6");
                assert_eq!(b.text("Total").unwrap(), "0.40");
                assert_eq!(b.text("Note").unwrap(), "A; B    ");
            }
            (Err(a), Err(b)) => {
                assert_eq!(a, b);
                assert_eq!((b.line, b.column), (22, 36));
            }
            _ => panic!("native/interpreted mismatch"),
        }
    }
}
#[test]
fn compiled_column_budgets_preserve_physical_diagnostic_sites() {
    let p = Program::compile_fixed(include_str!("../fixtures/column_control.rpgle")).unwrap();
    let n = column_control::program().unwrap();
    for steps in [1, 2, 3, 5, 8, 16, 32, 64, 128, 1000] {
        let limits = ExecutionLimits {
            steps,
            call_depth: 1,
        };
        let inputs = BTreeMap::new();
        match (
            p.execute_with_limits(&inputs, limits),
            n.execute_with_limits(&inputs, limits),
        ) {
            (Ok(a), Ok(b)) => assert_eq!(a.text("N"), b.text("N")),
            (Err(a), Err(b)) => assert_eq!(a, b),
            _ => panic!("{limits:?}"),
        }
    }
}
