#[path = "../../examples/support/record_demo.rs"]
mod demo;
use l400_rpg_frontend::{Program, native::NativeProgram};
use l400_rpg_native_example as compiled;
use std::collections::BTreeMap;
#[test]
fn native_signed_int5_preserves_bounds_and_positioned_overflow() {
    for value in ["-32768", "-1", "0", "32766", "32767", "32768", "-32769"] {
        compare(
            include_str!("../fixtures/smallint.rpgle"),
            compiled::smallint::program().unwrap(),
            BTreeMap::from([("N".into(), value.into())]),
        );
    }
}

fn compare(source: &str, native: NativeProgram, inputs: BTreeMap<String, String>) {
    let program = Program::compile(source).unwrap();
    assert_eq!(program.variables(), native.variables());
    let before = inputs.clone();
    match (program.execute(&inputs), native.execute(&inputs)) {
        (Ok(a), Ok(b)) => {
            for name in program.variables() {
                assert_eq!(a.text(&name), b.text(&name), "{name}");
            }
        }
        (Err(a), Err(b)) => assert_eq!(a, b),
        result => panic!("Native/interpreted mismatch: {result:?}"),
    }
    assert_eq!(inputs, before);
}

#[test]
fn native_source_drives_actual_record_buffers_screens_reports_and_exact_totals() {
    let p = compiled::records::program().unwrap();
    let native = demo::run_with(
        |name, binding| p.bind_record(name, binding),
        |records| p.execute_records(records),
    )
    .unwrap();
    let interpreted = demo::run().unwrap();
    assert_eq!(native.qty, "10000000001");
    assert_eq!(native.net, "9999999899000000.21");
    assert_eq!(
        (native.qty, native.net, native.names),
        (interpreted.qty, interpreted.net, interpreted.names)
    );
    assert_eq!((native.screen_pages, native.report_pages), (2, 2));
    assert!(native.rejected);
}
#[test]
fn native_arithmetic_strings_comparisons_and_compound_assignments_match() {
    compare(
        include_str!("../fixtures/arithmetic.rpgle"),
        compiled::arithmetic::program().unwrap(),
        BTreeMap::new(),
    );
    let out = compiled::arithmetic::program()
        .unwrap()
        .execute(&BTreeMap::new())
        .unwrap();
    assert_eq!(out.text("N").unwrap(), "37");
    assert_eq!(out.text("Result").unwrap(), "9999999899000000.01");
    assert!(out.indicator("Same").unwrap());
    assert!(out.indicator("Ordered").unwrap());
}
#[test]
fn native_short_circuit_and_nested_branches_match_without_evaluating_overflow() {
    compare(
        include_str!("../fixtures/conditions.rpgle"),
        compiled::conditions::program().unwrap(),
        BTreeMap::new(),
    );
    assert_eq!(
        compiled::conditions::program()
            .unwrap()
            .execute(&BTreeMap::new())
            .unwrap()
            .text("N")
            .unwrap(),
        "7"
    );
    let inputs = BTreeMap::from([("SELECT".into(), "*OFF".into())]);
    compare(
        include_str!("../fixtures/conditions.rpgle"),
        compiled::conditions::program().unwrap(),
        inputs.clone(),
    );
    assert_eq!(
        compiled::conditions::program()
            .unwrap()
            .execute(&inputs)
            .unwrap()
            .text("N")
            .unwrap(),
        "9"
    );
}
#[test]
fn native_decimal_loss_and_intermediate_overflow_match_positioned_errors() {
    compare(
        include_str!("../fixtures/precision_error.rpgle"),
        compiled::precision_error::program().unwrap(),
        BTreeMap::new(),
    );
    compare(
        include_str!("../fixtures/arithmetic_error.rpgle"),
        compiled::arithmetic_error::program().unwrap(),
        BTreeMap::new(),
    );
}
#[test]
fn native_assignment_errors_preserve_inputs_and_exact_source_diagnostics() {
    let source = include_str!("../fixtures/overflow.rpgle");
    for value in ["0", "98", "99", "01", "-0", "bad"] {
        compare(
            source,
            compiled::overflow::program().unwrap(),
            BTreeMap::from([("N".into(), value.into())]),
        );
    }
    compare(
        include_str!("../fixtures/text_error.rpgle"),
        compiled::text_error::program().unwrap(),
        BTreeMap::new(),
    );
}
#[test]
fn native_input_validation_and_fresh_storage_match() {
    let p = compiled::overflow::program().unwrap();
    let source = include_str!("../fixtures/overflow.rpgle");
    for inputs in [
        BTreeMap::from([("N".into(), "1".into()), ("n".into(), "2".into())]),
        BTreeMap::from([("MISSING".into(), "1".into())]),
    ] {
        compare(source, p.clone(), inputs);
    }
    assert_eq!(p.execute(&BTreeMap::new()).unwrap().text("N").unwrap(), "1");
    assert_eq!(p.execute(&BTreeMap::new()).unwrap().text("N").unwrap(), "1");
    compare(
        include_str!("../fixtures/empty.rpgle"),
        compiled::empty::program().unwrap(),
        BTreeMap::new(),
    );
}
#[test]
fn native_record_schema_duplicate_and_malformed_input_checks_remain_active() {
    let p = compiled::records::program().unwrap();
    let (display, printer) = demo::files().unwrap();
    let item = p.bind_record("Item", &display.records()["ITEM"]).unwrap();
    let detail = p
        .bind_record("Detail", &printer.records()["DETAIL"])
        .unwrap();
    let mut bytes = item
        .binding()
        .encode(&demo::row("A1", "0.10", "1"))
        .unwrap();
    let before = bytes.clone();
    assert!(
        p.execute_records(&[(&item, &bytes), (&item, &bytes)])
            .is_err()
    );
    assert_eq!(bytes, before);
    bytes[6] ^= 1;
    assert!(p.execute_records(&[(&item, &bytes)]).is_err());
    assert!(p.bind_record("Detail", item.binding()).is_err());
    let wrong = compiled::empty::program()
        .unwrap()
        .execute(&BTreeMap::new())
        .unwrap();
    assert!(wrong.encode_record(&detail).is_err());
}

#[test]
fn native_typed_value_calls_locals_and_recursive_returns_match_interpreter() {
    for (price, qty) in [("12.50", "2"), ("0.01", "100"), ("999999.99", "-2")] {
        compare(
            include_str!("../../examples/typed_procedures.rpgle"),
            compiled::typed_procedures::program().unwrap(),
            BTreeMap::from([("Price".into(), price.into()), ("Qty".into(), qty.into())]),
        );
    }
    let result = compiled::typed_procedures::program()
        .unwrap()
        .execute(&BTreeMap::new())
        .unwrap();
    assert_eq!(result.text("Total").unwrap(), "25.00");
    assert_eq!(result.text("Sum").unwrap(), "6");
    assert_eq!(result.text("Name").unwrap(), "ok   ");
    assert_eq!(result.text("Flag").unwrap(), "*ON");
    assert_eq!(result.text("Original").unwrap(), "3");
    assert_eq!(result.text("First").unwrap(), "10");
    assert_eq!(result.text("Second").unwrap(), "10");
    assert_eq!(result.text("N").unwrap(), "5");
    assert_eq!(result.text("Probe").unwrap(), "104");
}
#[test]
fn native_loops_leave_iter_until_and_main_return_match() {
    compare(
        include_str!("../fixtures/loops.rpgle"),
        compiled::loops::program().unwrap(),
        BTreeMap::new(),
    );
}
#[test]
fn native_step_and_call_limits_share_interpreted_diagnostics() {
    use l400_rpg_frontend::ExecutionLimits;
    for (source, native) in [
        (
            include_str!("../fixtures/loop_limit.rpgle"),
            compiled::loop_limit::program().unwrap(),
        ),
        (
            include_str!("../fixtures/call_limit.rpgle"),
            compiled::call_limit::program().unwrap(),
        ),
    ] {
        let program = Program::compile(source).unwrap();
        let limits = ExecutionLimits {
            steps: 16,
            call_depth: 2,
        };
        assert_eq!(
            program
                .execute_with_limits(&BTreeMap::new(), limits)
                .unwrap_err(),
            native
                .execute_with_limits(&BTreeMap::new(), limits)
                .unwrap_err()
        );
    }
}
#[test]
fn native_return_coercion_error_is_at_the_same_return_site() {
    compare(
        include_str!("../fixtures/return_error.rpgle"),
        compiled::return_error::program().unwrap(),
        BTreeMap::new(),
    );
}

#[test]
fn native_single_iteration_groups_preserve_iter_leave_return_and_step_sites() {
    compare(
        include_str!("../fixtures/once_loops.rpgle"),
        compiled::once_loops::program().unwrap(),
        BTreeMap::new(),
    );
    assert_eq!(
        compiled::once_loops::program()
            .unwrap()
            .execute(&BTreeMap::new())
            .unwrap()
            .text("N")
            .unwrap(),
        "2"
    );
}

#[test]
fn native_live_aliases_const_temporaries_and_expression_calls_match() {
    compare(
        include_str!("../../examples/reference_expressions.rpgle"),
        compiled::reference_expressions::program().unwrap(),
        BTreeMap::new(),
    );
    let e = compiled::reference_expressions::program()
        .unwrap()
        .execute(&BTreeMap::new())
        .unwrap();
    for (name, value) in [
        ("Alias", "4"),
        ("Temp", "5"),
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
        assert_eq!(e.text(name).unwrap(), value);
    }
}

#[test]
fn native_expression_calls_preserve_shared_budget_sites() {
    use l400_rpg_frontend::ExecutionLimits;
    let interpreted =
        Program::compile(include_str!("../../examples/reference_expressions.rpgle")).unwrap();
    let native = compiled::reference_expressions::program().unwrap();
    for steps in [1, 16, 32, 64, 96, 128, 192, 1000] {
        for call_depth in [1, 2, 32] {
            let limits = ExecutionLimits { steps, call_depth };
            match (
                interpreted.execute_with_limits(&BTreeMap::new(), limits),
                native.execute_with_limits(&BTreeMap::new(), limits),
            ) {
                (Err(a), Err(b)) => assert_eq!(a, b, "{limits:?}"),
                (Ok(a), Ok(b)) => {
                    for name in interpreted.variables() {
                        assert_eq!(a.text(&name), b.text(&name), "{limits:?}/{name}");
                    }
                }
                mismatch => panic!("{limits:?}: {mismatch:?}"),
            }
        }
    }
}
