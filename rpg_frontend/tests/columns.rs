use l400_rpg_frontend::Program;
use std::{
    collections::BTreeMap,
    io::Write,
    process::{Command, Stdio},
};
const RECORDS: &str = include_str!("../examples/column_records.rpgle");
fn c(op: &str, text: &str) -> String {
    format!("00010C{}{:10}{text}", " ".repeat(19), op)
}
fn source(op: &str, text: &str) -> String {
    format!("00001  dcl-s N int(5);\n{}\n", c(op, text))
}
#[test]
fn fixed_calculation_and_column_free_declarations_execute_exact_values() {
    let p = Program::compile_fixed(RECORDS).unwrap();
    let r = p
        .execute(&BTreeMap::from([
            ("Item.ID".into(), "A1".into()),
            ("Item.NAME".into(), "Same  ".into()),
            ("Item.QTY".into(), "9999999998".into()),
            ("Item.PRICE".into(), "999999.99".into()),
        ]))
        .unwrap();
    assert_eq!(r.text("Detail.AMOUNT").unwrap(), "9999999899000000.01");
    assert_eq!(r.text("Detail.QTY").unwrap(), "9999999999");
    assert_eq!(r.text("Detail.NAME").unwrap().len(), 64);
    assert!(Program::compile(RECORDS).is_err());
}
#[test]
fn fixed_column_coordinates_survive_lexer_parser_and_runtime_diagnostics() {
    let e = Program::compile_fixed(&source("EVAL", "Missing=1")).unwrap_err();
    assert_eq!((e.line, e.column), (2, 36));
    let e = Program::compile_fixed(&source("IF", "1")).unwrap_err();
    assert_eq!((e.line, e.column), (2, 36));
    let p = Program::compile_fixed(&source("EVAL", "N+=1")).unwrap();
    let e = p
        .execute(&BTreeMap::from([("N".into(), "32767".into())]))
        .unwrap_err();
    assert_eq!((e.line, e.column), (2, 36));
    assert!(
        p.emit_rust_module()
            .unwrap()
            .contains("native::Site::new(2, 36)")
    );
    let s = source("EVAL", "N='unterminated");
    let e = Program::compile_fixed(&s).unwrap_err();
    assert_eq!((e.line, e.column), (2, 38));
}
#[test]
fn reserved_columns_and_unimplemented_specs_are_explicit_errors() {
    for spec in ['D', 'H', 'F', 'I', 'O', 'P', 'X'] {
        let e = Program::compile_fixed(&format!("00001{spec} unsupported\n")).unwrap_err();
        assert_eq!((e.line, e.column), (1, 6));
    }
    for column in [7, 8, 9, 11, 12, 25] {
        let mut row = c("EVAL", "N=1").into_bytes();
        row[column - 1] = b'X';
        let e = Program::compile_fixed(&format!(
            "00001  dcl-s N int(5);\n{}",
            String::from_utf8(row).unwrap()
        ))
        .unwrap_err();
        assert_eq!((e.line, e.column), (2, column));
    }
    let s = format!("00001  dcl-s N int(5);\n{}", c(" EVAL", "N=1"));
    assert_eq!(Program::compile_fixed(&s).unwrap_err().column, 26);
    for op in ["CHAIN", "ADD", "CALLP", "EVAL(H)", "FOR", ""] {
        assert!(Program::compile_fixed(&source(op, "N=1")).is_err(), "{op}");
    }
}
#[test]
fn fixed_lines_never_hide_extra_statements_or_operands() {
    for (op, text) in [
        ("EVAL", "N=1;N=2"),
        ("EVAL", "RETURN"),
        ("EVAL", "N"),
        ("IF", ""),
        ("DOW", ""),
        ("ELSE", "N=1"),
        ("RETURN", "1"),
        ("ENDIF", ";"),
        ("ENDDO", "N"),
    ] {
        assert!(
            Program::compile_fixed(&source(op, text)).is_err(),
            "{op}: {text}"
        );
    }
    let s = format!(
        "00001  dcl-s S char(8);\n{}\n",
        c("EVAL", "S='a;b' // data and comment")
    );
    assert_eq!(
        Program::compile_fixed(&s)
            .unwrap()
            .execute(&BTreeMap::new())
            .unwrap()
            .text("S")
            .unwrap(),
        "a;b     "
    );
}
#[test]
fn column_width_ascii_and_source_token_limits_are_checked() {
    let row = format!("{:80}X", c("EVAL", "N=1"));
    let e = Program::compile_fixed(&row).unwrap_err();
    assert_eq!(e.column, 81);
    for (s, col) in [
        ("00001 * tab\tcomment", 12),
        ("00001  dcl-s N\tint(5);", 15),
        ("00001  dcl-s N int(5);\u{7f}", 23),
        ("00001 * á", 9),
    ] {
        let e = Program::compile_fixed(s).unwrap_err();
        assert_eq!((e.line, e.column), (1, col));
    }
    assert!(
        Program::compile_fixed(&" ".repeat(65537))
            .unwrap_err()
            .message
            .contains("65536")
    );
    let many = format!("00001  dcl-s N int(5);\n{}", "       N=1;\n".repeat(2100));
    assert!(
        Program::compile_fixed(&many)
            .unwrap_err()
            .message
            .contains("8192")
    );
    for empty in ["", "     ", "00001 * comment only"] {
        assert!(Program::compile_fixed(empty).is_err());
    }
    assert!(Program::compile_fixed("**free\ndcl-s N int(5);").is_err());
}
#[test]
fn crlf_case_comments_sequence_area_and_free_continuation_are_preserved() {
    let s = format!(
        "abcde  dcl-s N int(5);\r\n12345 * ignored; all this is a comment\r\n{}\r\n",
        c("eval", "N=1+2")
    );
    assert_eq!(
        Program::compile_fixed(&s)
            .unwrap()
            .execute(&BTreeMap::new())
            .unwrap()
            .text("N")
            .unwrap(),
        "3"
    );
    let s = "00001  dcl-s N\n00002  int(5); N=1+\n00003  2;\n";
    assert_eq!(
        Program::compile_fixed(s)
            .unwrap()
            .execute(&BTreeMap::new())
            .unwrap()
            .text("N")
            .unwrap(),
        "3"
    );
    let e = Program::compile_fixed("00001  exec sql commit;\n").unwrap_err();
    assert!(e.message.contains("EXEC SQL"));
    assert_eq!((e.line, e.column), (1, 8));
    assert!(Program::compile_fixed("00001  dcl-f Orders usage(*input);\n").is_err());
}
#[test]
fn fixed_and_free_operations_share_scopes_and_typed_procedures() {
    let s = format!(
        "00001  dcl-s N int(5);\n{}\n00003  dcl-proc Add;\n00004  dcl-pi *n int(5); A int(5) const;end-pi;\n00005  return A+1;end-proc;\n",
        c("EVAL", "N=Add(2)")
    );
    assert_eq!(
        Program::compile_fixed(&s)
            .unwrap()
            .execute(&BTreeMap::new())
            .unwrap()
            .text("N")
            .unwrap(),
        "3"
    );
}
#[test]
fn fixed_cli_requires_explicit_mode_and_emits_the_same_native_module() {
    fn run(binary: &str, args: &[&str]) -> std::process::Output {
        let mut c = Command::new(binary)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        c.stdin
            .take()
            .unwrap()
            .write_all(RECORDS.as_bytes())
            .unwrap();
        c.wait_with_output().unwrap()
    }
    let r = run(env!("CARGO_BIN_EXE_rpg-check"), &["--fixed"]);
    assert!(r.status.success());
    assert!(
        String::from_utf8(r.stdout)
            .unwrap()
            .contains("PASS RPG-COLUMN1 typed AST")
    );
    let r = run(env!("CARGO_BIN_EXE_rpg-rust"), &["--fixed"]);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    assert_eq!(
        String::from_utf8(r.stdout).unwrap(),
        Program::compile_fixed(RECORDS)
            .unwrap()
            .emit_rust_module()
            .unwrap()
    );
    for args in [
        vec![],
        vec!["--fixed", "--sql"],
        vec!["--fixed", "--input"],
        vec!["--fixed", "--fixed"],
    ] {
        let r = run(env!("CARGO_BIN_EXE_rpg-rust"), &args);
        assert!(!r.status.success());
        assert!(r.stdout.is_empty());
    }
}
