#[path = "../examples/support/input_demo.rs"]
mod demo;
use l400_rpg_frontend::{
    ExecutionLimits, Program,
    io::{InputFile, InputSession, IoProgram},
    sql::{HostFrame, SqlProgram},
};
use std::{
    collections::BTreeMap,
    io::Write,
    process::{Command, Stdio},
};

fn program(body: &str, keyed: bool) -> IoProgram {
    IoProgram::compile(&format!("**free\ndcl-f Orders {} usage(*input);\ndcl-ds Row qualified;DEPT char(1);ID packed(5:0);AMOUNT packed(8:2);end-ds;\ndcl-s N int(5) inz(7);dcl-s Flag ind;dcl-s Equal ind;dcl-s Saved packed(8:2);\n{body}",if keyed{"keyed"}else{""})).unwrap()
}
fn input(p: &IoProgram, rows: &[Vec<u8>], keys: &[&str]) -> InputFile {
    let binding = p.bind_file("Orders", "Row", &demo::layout(), keys).unwrap();
    InputFile::from_records(&binding, rows).unwrap()
}
fn session(p: &IoProgram, rows: &[Vec<u8>], keys: &[&str]) -> (InputSession, HostFrame) {
    (
        p.bind_inputs(vec![input(p, rows, keys)]).unwrap(),
        p.host_frame(&BTreeMap::new()).unwrap(),
    )
}

#[test]
fn full_source_keyed_group_scan_and_actual_prtf_output_are_consistent() {
    let r = demo::run(None).unwrap();
    for (name, value) in [
        ("Summary.ROWS", "2"),
        ("Summary.ALLROWS", "4"),
        ("Summary.SUBTOTAL", "5.00"),
        ("Summary.GRAND", "17.50"),
        ("Pick", "1.25"),
        ("Found", "*ON"),
        ("Missing", "*ON"),
        ("HasLower", "*ON"),
        ("Exact", "*ON"),
        ("Row.AMOUNT", "10.00"),
    ] {
        assert_eq!(r.frame.text(name).unwrap(), value, "{name}");
    }
    assert_eq!(r.pages, 1);
    assert!(r.text.contains("5.00") && r.text.contains("17.50"));
}
#[test]
fn failed_chain_keeps_buffer_and_requires_reposition_before_read() {
    let p = program(
        "chain ('A':2) Orders Row;chain ('Z':99) Orders Row;read Orders Row;",
        true,
    );
    let (mut s, mut f) = session(&p, &demo::data(), &["DEPT", "ID"]);
    let e = s.execute(&mut f).unwrap_err();
    assert!(e.message.contains("Reposition"));
    assert_eq!(f.text("Row.AMOUNT").unwrap(), "1.25");
    let status = s.file_status("orders").unwrap();
    assert!(!status.found && !status.eof);
}
#[test]
fn numeric_keys_use_exact_order_and_setll_reports_lower_and_equal_separately() {
    let p = program(
        "setll (1+2)*1 Orders;Flag=%found(Orders);Equal=%equal(Orders);read Orders Row;",
        true,
    );
    let rows = vec![
        demo::row("A", "10", "10.00"),
        demo::row("A", "2", "2.00"),
        demo::row("A", "-3", "3.00"),
    ];
    let (mut s, mut f) = session(&p, &rows, &["ID"]);
    s.execute(&mut f).unwrap();
    assert_eq!(f.text("Row.ID").unwrap(), "10");
    assert_eq!(f.text("Flag").unwrap(), "*ON");
    assert_eq!(f.text("Equal").unwrap(), "*OFF");
    let p = program("setll (0.01+0.02)*1 Orders;read Orders Row;", true);
    let rows = vec![
        demo::row("A", "1", "0.10"),
        demo::row("A", "2", "0.02"),
        demo::row("A", "3", "-0.01"),
    ];
    let (mut s, mut f) = session(&p, &rows, &["AMOUNT"]);
    s.execute(&mut f).unwrap();
    assert_eq!(f.text("Row.ID").unwrap(), "1");
    assert_eq!(f.text("Row.AMOUNT").unwrap(), "0.10");
    let p = program(
        "chain (Sum(1:1))*1 Orders Row;dcl-proc Sum;dcl-pi *n packed(5:0);A int(5) value;B int(5) value;end-pi;return A+B;end-proc;",
        true,
    );
    let (mut s, mut f) = session(&p, &demo::data(), &["ID"]);
    s.execute(&mut f).unwrap();
    assert_eq!(f.text("Row.ID").unwrap(), "2");
    assert_eq!(f.text("Row.AMOUNT").unwrap(), "1.25");
}

#[test]
fn failed_reposition_keeps_eof_and_successful_chain_resets_it() {
    let p = program(
        "read Orders Row;read Orders Row;setll 99 Orders;Flag=%eof(Orders);Equal=%equal(Orders);chain 1 Orders Row;",
        true,
    );
    let (mut s, mut f) = session(&p, &[demo::row("A", "1", "1.25")], &["ID"]);
    s.execute(&mut f).unwrap();
    assert_eq!(f.text("Flag").unwrap(), "*ON");
    assert_eq!(f.text("Equal").unwrap(), "*OFF");
    assert_eq!(f.text("Row.AMOUNT").unwrap(), "1.25");
    let status = s.file_status("Orders").unwrap();
    assert!(status.found && !status.eof && !status.equal);
}

#[test]
fn independent_files_keep_separate_positions_and_status() {
    let source = "**free\ndcl-f First usage(*input);dcl-f Second usage(*input);dcl-ds Row qualified;DEPT char(1);ID packed(5:0);AMOUNT packed(8:2);end-ds;dcl-s Saved packed(5:0);read First Row;read Second Row;Saved=Row.ID;read Second Row;read First Row;";
    let p = IoProgram::compile(source).unwrap();
    let first = p.bind_file("First", "Row", &demo::layout(), &[]).unwrap();
    let second = p.bind_file("Second", "Row", &demo::layout(), &[]).unwrap();
    let mut s = p
        .bind_inputs(vec![
            InputFile::from_records(
                &first,
                &[demo::row("A", "1", "1.00"), demo::row("A", "2", "2.00")],
            )
            .unwrap(),
            InputFile::from_records(&second, &[demo::row("B", "99", "99.00")]).unwrap(),
        ])
        .unwrap();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    s.execute(&mut f).unwrap();
    assert_eq!(f.text("Saved").unwrap(), "99");
    assert_eq!(f.text("Row.ID").unwrap(), "2");
    assert!(s.file_status("Second").unwrap().eof);
    assert!(!s.file_status("First").unwrap().eof);
}
#[test]
fn equal_read_duplicates_are_stable_and_boundary_does_not_replace_buffer() {
    let p = program(
        "setll ('A':2) Orders;reade ('A':2) Orders Row;N+=1;reade ('A':2) Orders Row;N+=1;reade ('A':2) Orders Row;Saved=Row.AMOUNT;Flag=%eof(Orders);setll ('B':1) Orders;read Orders Row;",
        true,
    );
    let (mut s, mut f) = session(&p, &demo::data(), &["DEPT", "ID"]);
    s.execute(&mut f).unwrap();
    assert_eq!(f.text("N").unwrap(), "9");
    assert_eq!(f.text("Saved").unwrap(), "3.75");
    assert_eq!(f.text("Flag").unwrap(), "*ON");
    assert_eq!(f.text("Row.DEPT").unwrap(), "B");
    assert_eq!(f.text("Row.AMOUNT").unwrap(), "10.00");
    assert!(!s.file_status("Orders").unwrap().eof);
}
#[test]
fn leading_component_prefix_selects_first_and_scans_the_group_without_crossing_it() {
    let p = program(
        "chain 'A' Orders Row;Saved=Row.AMOUNT;setll 'A' Orders;Equal=%equal(Orders);reade 'A' Orders Row;dow not %eof(Orders);N+=1;reade 'A' Orders Row;enddo;Flag=%eof(Orders);",
        true,
    );
    let (mut s, mut f) = session(&p, &demo::data(), &["DEPT", "ID"]);
    s.execute(&mut f).unwrap();
    assert_eq!(f.text("Saved").unwrap(), "2.50");
    assert_eq!(f.text("N").unwrap(), "10");
    assert_eq!(f.text("Equal").unwrap(), "*ON");
    assert_eq!(f.text("Flag").unwrap(), "*ON");
    assert_eq!(f.text("Row.DEPT").unwrap(), "A");
    assert_eq!(f.text("Row.AMOUNT").unwrap(), "3.75");
    assert!(s.file_status("Orders").unwrap().eof);
}
#[test]
fn two_of_three_key_components_and_numeric_prefixes_keep_typed_order() {
    let p = program("chain ('A':2) Orders Row;Saved=Row.AMOUNT;", true);
    let (mut s, mut f) = session(&p, &demo::data(), &["DEPT", "ID", "AMOUNT"]);
    s.execute(&mut f).unwrap();
    assert_eq!(f.text("Saved").unwrap(), "1.25");

    let p = program(
        "setll 2 Orders;Equal=%equal(Orders);reade 2 Orders Row;",
        true,
    );
    let rows = vec![
        demo::row("A", "10", "10.00"),
        demo::row("B", "2", "2.50"),
        demo::row("A", "2", "1.25"),
    ];
    let (mut s, mut f) = session(&p, &rows, &["ID", "DEPT"]);
    s.execute(&mut f).unwrap();
    assert_eq!(f.text("Equal").unwrap(), "*ON");
    assert_eq!(f.text("Row.DEPT").unwrap(), "A");
    assert_eq!(f.text("Row.ID").unwrap(), "2");
}
#[test]
fn component_prefix_is_not_a_character_substring_and_invalid_arity_fails_before_body() {
    let source = "**free\ndcl-f Orders keyed usage(*input);dcl-ds Row qualified;DEPT char(2);ID packed(5:0);AMOUNT packed(8:2);end-ds;dcl-s Found ind;chain 'A' Orders Row;Found=%found(Orders);";
    let p = IoProgram::compile(source).unwrap();
    let dds = demo::DDS.replace("    1A", "    2A");
    let layout = l400_format_bindings::RecordBinding::compile(
        l400_format_bindings::Kind::Printer,
        &dds,
        "LINE",
    )
    .unwrap();
    let b = p
        .bind_file("Orders", "Row", &layout, &["DEPT", "ID"])
        .unwrap();
    let row = layout
        .encode(&BTreeMap::from([
            ("DEPT".into(), "AA".into()),
            ("ID".into(), "1".into()),
            ("AMOUNT".into(), "1.00".into()),
        ]))
        .unwrap();
    let mut s = p
        .bind_inputs(vec![InputFile::from_records(&b, &[row]).unwrap()])
        .unwrap();
    let mut f = p.host_frame(&BTreeMap::new()).unwrap();
    s.execute(&mut f).unwrap();
    assert_eq!(f.text("Found").unwrap(), "*OFF");
    assert_eq!(f.text("Row.ID").unwrap(), "0");
    for body in [
        "N=99;dcl-proc Bad;chain ('A':1:2) Orders Row;end-proc;",
        "N=99;dcl-proc Bad;setll 1 Orders;end-proc;",
    ] {
        let p = program(body, true);
        assert!(
            p.bind_inputs(vec![input(&p, &[], &["DEPT", "ID"])])
                .is_err()
        );
    }
}
#[test]
fn unkeyed_input_keeps_input_order_and_execution_does_not_rewind() {
    let p = program("read Orders Row;N=Row.ID;", false);
    let (mut s, mut f) = session(&p, &demo::data(), &[]);
    s.execute(&mut f).unwrap();
    assert_eq!(f.text("N").unwrap(), "2");
    s.execute(&mut f).unwrap();
    assert_eq!(f.text("N").unwrap(), "1");
    assert!(!s.file_status("Orders").unwrap().found);
    s.rewind("Orders").unwrap();
    s.execute(&mut f).unwrap();
    assert_eq!(f.text("N").unwrap(), "2");
    assert!(s.rewind("Missing").is_err());
}
#[test]
fn empty_input_sets_eof_preserves_record_and_demands_reposition() {
    let p = program("read Orders Row;Flag=%eof(Orders);", false);
    let (mut s, mut f) = session(&p, &[], &[]);
    s.execute(&mut f).unwrap();
    assert_eq!(f.text("Flag").unwrap(), "*ON");
    assert_eq!(f.text("Row.ID").unwrap(), "0");
    assert!(
        s.execute(&mut f)
            .unwrap_err()
            .message
            .contains("Reposition")
    );
    s.rewind("Orders").unwrap();
    assert!(!s.file_status("Orders").unwrap().eof);
    s.execute(&mut f).unwrap();
    assert!(s.file_status("Orders").unwrap().eof);
}
#[test]
fn all_records_are_validated_and_the_snapshot_does_not_alias_caller_buffers() {
    let p = program("read Orders Row;", false);
    let mut rows = demo::data();
    let before = rows.clone();
    let (mut s, mut f) = session(&p, &rows, &[]);
    s.execute(&mut f).unwrap();
    assert_eq!(rows, before);
    rows[1][6] ^= 1;
    s.rewind("Orders").unwrap();
    s.execute(&mut f).unwrap();
    assert_eq!(f.text("Row.AMOUNT").unwrap(), "1.25");
    assert!(
        InputFile::from_records(
            &p.bind_file("Orders", "Row", &demo::layout(), &[]).unwrap(),
            &rows
        )
        .is_err()
    );
}
#[test]
fn every_declared_file_requires_exactly_one_input_and_valid_key_fields() {
    let p = program("N=99;", true);
    assert!(p.bind_inputs(vec![]).is_err());
    let file = input(&p, &demo::data(), &["DEPT", "ID"]);
    assert!(p.bind_inputs(vec![file.clone(), file]).is_err());
    for keys in [vec![], vec!["MISSING"], vec!["ID", "ID"]] {
        assert!(
            p.bind_file("Orders", "Row", &demo::layout(), &keys)
                .is_err()
        );
    }
    let other=IoProgram::compile("**free\ndcl-f Other keyed usage(*input);dcl-ds Row qualified;DEPT char(1);ID packed(5:0);AMOUNT packed(8:2);end-ds;").unwrap();
    let binding = other
        .bind_file("Other", "Row", &demo::layout(), &["ID"])
        .unwrap();
    assert!(
        p.bind_inputs(vec![InputFile::from_records(&binding, &[]).unwrap()])
            .is_err()
    );
}
#[test]
fn schemas_and_full_key_types_are_checked_in_unreached_procedures() {
    for body in [
        "N=99;dcl-proc Bad;chain 2 Orders Row;end-proc;",
        "N=99;dcl-proc Bad;chain (2:'A') Orders Row;end-proc;",
    ] {
        let p = program(body, true);
        assert!(
            p.bind_inputs(vec![input(&p, &[], &["DEPT", "ID"])])
                .is_err()
        );
    }
    let source = "**free\ndcl-f Orders keyed usage(*input);dcl-ds Row qualified;DEPT char(1);ID packed(5:0);AMOUNT packed(8:2);end-ds;dcl-ds Wrong qualified;DEPT char(2);ID packed(5:0);AMOUNT packed(8:2);end-ds;dcl-proc Bad;chain ('A':1) Orders Wrong;end-proc;";
    let p = IoProgram::compile(source).unwrap();
    assert!(
        p.bind_inputs(vec![input(&p, &[], &["DEPT", "ID"])])
            .is_err()
    );
}
#[test]
fn key_conversion_errors_keep_prefix_without_advancing_the_file() {
    let p = program("N=8;chain ('A':100000) Orders Row;", true);
    let (mut s, mut f) = session(&p, &demo::data(), &["DEPT", "ID"]);
    assert!(s.execute(&mut f).is_err());
    assert_eq!(f.text("N").unwrap(), "8");
    assert_eq!(f.text("Row.ID").unwrap(), "0");
    assert_eq!(s.file_status("Orders").unwrap(), Default::default());
}
#[test]
fn local_key_values_shadow_globals_and_operations_share_procedure_file_state() {
    let p = program(
        "P(2);dcl-proc P;dcl-pi *n;N packed(5:0) value;end-pi;chain ('A':N) Orders Row;Saved=Row.AMOUNT;end-proc;",
        true,
    );
    let (mut s, mut f) = session(&p, &demo::data(), &["DEPT", "ID"]);
    s.execute(&mut f).unwrap();
    assert_eq!(f.text("N").unwrap(), "7");
    assert_eq!(f.text("Saved").unwrap(), "1.25");
    assert!(s.file_status("Orders").unwrap().found);
}
#[test]
fn instruction_limits_keep_the_consumed_record_prefix_and_invalid_limits_do_nothing() {
    let p = program("read Orders Row;read Orders Row;", true);
    let (mut s, mut f) = session(&p, &demo::data(), &["DEPT", "ID"]);
    assert!(
        s.execute_with_limits(
            &mut f,
            ExecutionLimits {
                steps: 0,
                call_depth: 32
            }
        )
        .is_err()
    );
    assert_eq!(f.text("Row.ID").unwrap(), "0");
    let e = s
        .execute_with_limits(
            &mut f,
            ExecutionLimits {
                steps: 1,
                call_depth: 32,
            },
        )
        .unwrap_err();
    assert!(e.message.contains("budget"));
    assert_eq!(f.text("Row.ID").unwrap(), "1");
    assert_eq!(f.text("Row.AMOUNT").unwrap(), "2.50");
    s.execute(&mut f).unwrap();
    assert_eq!(f.text("Row.AMOUNT").unwrap(), "3.75");
}
#[test]
fn file_declarations_operations_and_backends_reject_outside_the_explicit_profile() {
    assert!(Program::compile(demo::SOURCE).is_err());
    assert!(SqlProgram::precompile(demo::SOURCE).is_err());
    let module = IoProgram::compile(demo::SOURCE)
        .unwrap()
        .emit_rust_module()
        .unwrap();
    assert!(module.contains("NativeIoProgram"));
    assert!(!module.contains("execute_input") && !module.contains("IoProgram::compile"));
    for source in [
        "dcl-f Orders;",
        "dcl-f Orders usage(*input) usage(*input);",
        "dcl-f Orders usage(*input);if %equal(Orders);endif;",
        "dcl-f Orders usage(*input);dcl-s Orders int(5);",
        "dcl-f Orders usage(*input);dcl-proc Orders;end-proc;",
        "dcl-f Orders usage(*input);dcl-proc P;dcl-s Orders int(5);end-proc;",
        "dcl-f Orders usage(*output:*output);",
        "dcl-f Orders keyed keyed usage(*input);",
        "dcl-f Orders usage(*input);chain 1 Orders Row;",
        "dcl-f Orders usage(*input);read Missing Row;",
        "dcl-f Orders usage(*input);read Orders Missing;",
        "dcl-f Orders usage(*input);write Orders Row;",
        "dcl-f Orders usage(*input);exec sql commit;",
        "dcl-f Orders usage(*input);if %eof();endif;",
        "dcl-f Orders usage(*input);if %found(Missing);endif;",
        "dcl-f Orders usage(*input);if %kds(Orders);endif;",
    ] {
        assert!(
            IoProgram::compile(&format!("**free\n{source}")).is_err(),
            "{source}"
        );
    }
    let too_many = (0..17)
        .map(|n| format!("dcl-f F{n} usage(*input);\n"))
        .collect::<String>();
    assert!(IoProgram::compile(&format!("**free\n{too_many}")).is_err());
}
#[test]
fn input_checker_cli_accepts_the_declared_profile_without_running_or_binding_files() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rpg-check"))
        .arg("--input")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(demo::SOURCE.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        String::from_utf8(output.stdout)
            .unwrap()
            .contains("PASS RPG-FREE1 typed AST")
    );
}

#[test]
fn native_input_emitter_cli_requires_explicit_profile_and_precompiled_metadata() {
    fn run(args: &[&str]) -> std::process::Output {
        let mut child = Command::new(env!("CARGO_BIN_EXE_rpg-rust"))
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(demo::SOURCE.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    }
    let output = run(&["--input"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let module = String::from_utf8(output.stdout).unwrap();
    assert_eq!(
        module,
        IoProgram::compile(demo::SOURCE)
            .unwrap()
            .emit_rust_module()
            .unwrap()
    );
    assert!(module.contains("NativeIoProgram::new") && module.contains("_scope.operate"));
    for forbidden in [
        "IoProgram::compile",
        "execute_input",
        "execute_with_limits",
        "parse_input",
    ] {
        assert!(!module.contains(forbidden), "{forbidden}");
    }
    for args in [vec![], vec!["--sql"], vec!["--sql", "--input"]] {
        let output = run(&args);
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
    }
}
