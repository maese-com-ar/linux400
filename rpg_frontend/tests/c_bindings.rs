use l400_rpg_frontend::Program;
use std::{
    io::Write,
    process::{Command, Stdio},
};
fn cli(args: &[&str], source: &str) -> std::process::Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rpg-c-bindgen"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let write = child.stdin.take().unwrap().write_all(source.as_bytes());
    let output = child.wait_with_output().unwrap();
    if let Err(error) = write {
        // An option rejected before reading stdin may close the pipe first.
        // Never hide another I/O error or a truncated successful invocation.
        assert_eq!(error.kind(), std::io::ErrorKind::BrokenPipe);
        assert!(!output.status.success());
    }
    output
}
#[test]
fn exported_names_require_valid_c_namespace_and_layout_contract_is_explicit() {
    let program = Program::compile(
        "**free\ndcl-s N packed(31:31);\ndcl-s A_B char(2);\ndcl-ds A qualified; B ind; end-ds;",
    )
    .unwrap();
    for prefix in ["", "l400", "l400_test", "Bad", "a__b", "bad;code", "a_"] {
        assert!(program.c_header(prefix).is_err());
        assert!(program.emit_c_module(prefix).is_err());
    }
    let header = program.c_header("ordmath").unwrap();
    assert!(header.contains("\"A.B\""));
    assert!(header.contains("\"A_B\""));
    assert!(header.contains("L400RPGCALL1|0:A.B:I|1:A_B:C2|2:N:D31,31"));
    let exported = program.emit_c_module("ordmath").unwrap();
    assert!(exported.contains("extern \"C\" fn ordmath_invoke"));
    assert!(!exported.contains("Program::compile"));
}
#[test]
fn cli_output_equals_api_for_both_artifacts_and_empty_program() {
    for source in [
        "**free\ndcl-s N packed(4:2) inz(1.20); N+=0.10;",
        "**free\n",
    ] {
        let program = Program::compile(source).unwrap();
        for (part, expected) in [
            ("header", program.c_header("sample").unwrap()),
            ("rust", program.emit_c_module("sample").unwrap()),
        ] {
            let out = cli(&["--prefix", "sample", "--part", part], source);
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            assert_eq!(out.stdout, expected.as_bytes());
        }
    }
}
#[test]
fn cli_rejects_bad_options_prefix_source_and_oversize_without_output() {
    for (args, source) in [
        (
            vec!["--prefix", "sample", "--part", "other"],
            "**free".into(),
        ),
        (
            vec!["--prefix", "l400", "--part", "header"],
            "**free".into(),
        ),
        (
            vec!["--prefix", "sample", "--part", "rust"],
            "**free\nexec sql select 1;".into(),
        ),
        (
            vec!["--prefix", "sample", "--part", "rust"],
            " ".repeat(65537),
        ),
    ] {
        let out = cli(&args, &source);
        assert_eq!(out.status.code(), Some(2));
        assert!(out.stdout.is_empty());
        assert!(!out.stderr.is_empty());
    }
}
