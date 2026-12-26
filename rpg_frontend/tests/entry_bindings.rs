use l400_rpg_frontend::{Program, native::entry::Bindings};
use std::{collections::BTreeMap, ffi::OsString};
const SOURCE: &str = include_str!("../examples/compiler_invoice.rpgle");
fn args(values: &[&str]) -> Vec<OsString> {
    values.iter().map(|value| OsString::from(*value)).collect()
}
#[test]
fn explicit_argument_order_defaults_and_exact_results_use_existing_program_types() {
    let program = Program::compile(SOURCE).unwrap();
    let bindings = Bindings::for_program(&program, &["price", "Qty"], &["Total"]).unwrap();
    assert_eq!(
        bindings.parameter_names().collect::<Vec<_>>(),
        ["PRICE", "QTY"]
    );
    assert_eq!(
        bindings
            .messages(
                &program
                    .execute(&bindings.arguments(args(&[])).unwrap())
                    .unwrap()
            )
            .unwrap(),
        ["TOTAL=25.00"]
    );
    let inputs = bindings
        .arguments(args(&["9007199254740992.03", "2"]))
        .unwrap();
    assert_eq!(
        bindings
            .messages(&program.execute(&inputs).unwrap())
            .unwrap(),
        ["TOTAL=18014398509481984.06"]
    );
    let reverse = Bindings::for_program(&program, &["QTY", "PRICE"], &["TOTAL"]).unwrap();
    let inputs = reverse.arguments(args(&["3", "1.25"])).unwrap();
    assert_eq!(
        reverse
            .messages(&program.execute(&inputs).unwrap())
            .unwrap(),
        ["TOTAL=3.75"]
    );
}
#[test]
fn invalid_argument_or_binding_fails_before_any_body_execution_or_partial_values() {
    let program = Program::compile(SOURCE).unwrap();
    let bindings = Bindings::for_program(&program, &["PRICE", "QTY"], &["TOTAL"]).unwrap();
    for values in [
        &["1.00", "02"][..],
        &["1.00", ""][..],
        &["1.00", "2", "extra"][..],
        &["NaN"][..],
        &["1\0"][..],
    ] {
        assert!(bindings.arguments(args(values)).is_err(), "{values:?}");
    }
    for names in [
        &["PRICE", "price"][..],
        &["Amount.Unit"][..],
        &["TOTAL;OTHER"][..],
        &[""][..],
    ] {
        assert!(Bindings::for_program(&program, names, &[]).is_err());
    }
    assert!(Bindings::for_program(&program, &[], &["TOTAL", "total"]).is_err());
    assert!(Bindings::for_program(&program, &vec!["TOTAL"; 65], &[]).is_err());
    let wrong = Program::compile("**free\ndcl-s Total char(24);\n")
        .unwrap()
        .execute(&BTreeMap::new())
        .unwrap();
    assert!(bindings.messages(&wrong).is_err());
}
#[test]
fn qualified_fields_and_explicit_empty_character_arguments_do_not_infer_formal_parameters() {
    let p =
        Program::compile("**free\ndcl-ds Item qualified;\nName char(4) inz('BASE');\nend-ds;\n")
            .unwrap();
    let b = Bindings::for_program(&p, &["ITEM.NAME"], &["ITEM.NAME"]).unwrap();
    assert_eq!(
        b.messages(&p.execute(&b.arguments(args(&[])).unwrap()).unwrap())
            .unwrap(),
        ["ITEM.NAME=BASE"]
    );
    assert_eq!(
        b.messages(&p.execute(&b.arguments(args(&[""])).unwrap()).unwrap())
            .unwrap(),
        ["ITEM.NAME=    "]
    );
}
#[test]
fn individual_aggregate_and_count_limits_apply_before_execution_and_output() {
    let source = format!(
        "**free\n{}",
        (0..16)
            .map(|i| format!("dcl-s A{i} char(4096);\n"))
            .collect::<String>()
    );
    let p = Program::compile(&(source + "dcl-s N int(5);\n")).unwrap();
    let mut names = (0..16).map(|i| format!("A{i}")).collect::<Vec<_>>();
    names.push("N".into());
    let refs = names.iter().map(String::as_str).collect::<Vec<_>>();
    let b = Bindings::for_program(&p, &refs, &refs).unwrap();
    assert!(
        b.arguments([OsString::from("x".repeat(4097))])
            .unwrap_err()
            .message
            .contains("4096")
    );
    assert!(
        b.arguments(
            (0..16)
                .map(|_| OsString::from("x".repeat(4096)))
                .chain([OsString::from("1")])
        )
        .unwrap_err()
        .message
        .contains("65536")
    );
    assert_eq!(
        b.arguments((0..16).map(|_| OsString::from("x".repeat(4096))))
            .unwrap()
            .len(),
        16
    );
    assert!(b.messages(&p.execute(&BTreeMap::new()).unwrap()).is_err());
    let small_source = format!(
        "**free\n{}",
        (0..64)
            .map(|i| format!("dcl-s A{i} char(1);\n"))
            .collect::<String>()
    );
    let small = Program::compile(&small_source).unwrap();
    let names = (0..64).map(|i| format!("A{i}")).collect::<Vec<_>>();
    let refs = names.iter().map(String::as_str).collect::<Vec<_>>();
    let count = Bindings::for_program(&small, &refs, &[]).unwrap();
    assert_eq!(
        count
            .arguments((0..64).map(|_| OsString::from("")))
            .unwrap()
            .len(),
        64
    );
    assert!(
        count
            .arguments((0..65).map(|_| OsString::from("")))
            .unwrap_err()
            .message
            .contains("Too many")
    );
}
#[cfg(unix)]
#[test]
fn non_utf8_os_argument_is_rejected_without_conversion() {
    use std::os::unix::ffi::OsStringExt;
    let p = Program::compile(SOURCE).unwrap();
    let b = Bindings::for_program(&p, &["PRICE"], &[]).unwrap();
    assert!(b.arguments([OsString::from_vec(vec![0xff])]).is_err());
}
#[test]
fn entry_emission_preserves_native_body_and_uses_only_existing_context_functions() {
    let p = Program::compile(SOURCE).unwrap();
    let module = p
        .emit_entry_module("invoice", &["PRICE", "QTY"], &["TOTAL"])
        .unwrap();
    assert!(module.starts_with(&p.emit_c_module("invoice").unwrap()));
    assert!(module.contains("fn main() -> std::process::ExitCode"));
    assert!(module.contains("const ENTRY_PARAMETERS: &[&str] = &[\"PRICE\", \"QTY\"]"));
    assert!(
        !module.contains("Program::compile(")
            && !module.contains("RuntimeSession")
            && !module.contains("L400_RUNTIME_FD")
            && !module.contains("L400_RUNTIME_SOCKET")
    );
    assert!(
        p.emit_entry_module("invoice", &["UNDECLARED"], &[])
            .is_err()
    );
}
