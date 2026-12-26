//! Combined parsing/emission and binding only; no SQL engine or runtime.
use l400_format_bindings::{Kind, RecordBinding};
use l400_rpg_frontend::{
    Program,
    io::{InputFile, IoProgram},
    sql::SqlProgram,
};
use std::{
    io::Write,
    process::{Command, Stdio},
};
const SOURCE: &str = include_str!("../examples/sql_records.rpgle");
const DDS: &str = include_str!("../examples/record_input.dds");

#[test]
fn combined_profile_is_explicit_and_requires_both_record_and_sql_declarations() {
    assert!(Program::compile(SOURCE).is_err());
    assert!(IoProgram::compile(SOURCE).is_err());
    assert!(SqlProgram::precompile(SOURCE).is_err());
    let program = SqlProgram::precompile_with_records(SOURCE).unwrap();
    let module = program.emit_rust_module().unwrap();
    assert!(
        module.contains("NativeSqlProgram::new")
            && module.contains("_scope.operate")
            && module.contains("_scope.dispatch")
    );
    for forbidden in [
        "parse_sql_input",
        "SqlProgram::precompile",
        "execute_sql_records",
        "execute_input",
    ] {
        assert!(!module.contains(forbidden));
    }
    assert!(
        SqlProgram::precompile_with_records(include_str!("../examples/record_input.rpgle"))
            .is_err()
    );
    assert!(SqlProgram::precompile_with_records("**free\nexec sql commit;").is_err());
    assert!(
        SqlProgram::precompile_with_records(
            &SOURCE.replace("fetch next from C", "fetch next from Missing")
        )
        .is_err()
    );
}

#[test]
fn combined_binding_rejects_missing_files_and_wrong_key_shape_before_execution() {
    let program = SqlProgram::precompile_with_records(SOURCE).unwrap();
    assert!(program.bind_records(vec![]).is_err());
    let layout = RecordBinding::compile(Kind::Printer, DDS, "LINE").unwrap();
    let binding = program
        .bind_file("Orders", "Row", &layout, &["ID"])
        .unwrap();
    let input = InputFile::from_records(&binding, &[]).unwrap();
    assert!(program.bind_records(vec![input]).is_err());
    let binding = program
        .bind_file("Orders", "Row", &layout, &["DEPT", "ID"])
        .unwrap();
    let input = InputFile::from_records(&binding, &[]).unwrap();
    assert!(program.bind_records(vec![input]).is_ok());
    assert!(
        SqlProgram::precompile("**free\nexec sql commit;")
            .unwrap()
            .bind_records(vec![])
            .is_err()
    );
}

#[test]
fn combined_cli_accepts_both_flag_orders_and_rejects_implicit_or_duplicate_profiles() {
    fn run(args: &[&str]) -> std::process::Output {
        let mut child = Command::new(env!("CARGO_BIN_EXE_rpg-rust"))
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let written = child.stdin.take().unwrap().write_all(SOURCE.as_bytes());
        let output = child.wait_with_output().unwrap();
        if let Err(error) = written {
            // Invalid flags may be rejected before stdin is read. Still reap the
            // finite CLI and require failure; a successful early close must not
            // hide truncated input, and positive cases check success below.
            assert_eq!(error.kind(), std::io::ErrorKind::BrokenPipe, "{error}");
            assert!(
                !output.status.success(),
                "CLI closed input but reported success"
            );
        }
        output
    }
    let expected = SqlProgram::precompile_with_records(SOURCE)
        .unwrap()
        .emit_rust_module()
        .unwrap();
    for args in [["--sql", "--input"], ["--input", "--sql"]] {
        let out = run(&args);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(String::from_utf8(out.stdout).unwrap(), expected);
    }
    for args in [
        vec![],
        vec!["--sql"],
        vec!["--input"],
        vec!["--sql", "--sql"],
        vec!["--input", "--input"],
        vec!["--sql", "--other"],
        vec!["--sql", "--input", "--input"],
    ] {
        let out = run(&args);
        assert!(!out.status.success(), "{args:?}");
        assert!(out.stdout.is_empty());
    }
}
