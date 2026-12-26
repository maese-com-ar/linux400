use l400_rpg_frontend::{Diagnostic, Program};
use std::{fs, path::PathBuf, process::Command, time::SystemTime};

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "l400-rpg-diagnostic-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
fn driver_error(source: &str, profile: &str, diagnostic: Diagnostic) {
    let f = Fixture::new();
    let input = f.0.join("source with spaces.rpgle");
    fs::write(&input, source).unwrap();
    let output = f.0.join("output");
    let result = Command::new(env!("CARGO_BIN_EXE_rpg-compile"))
        .args(["--profile", profile, "--prefix", "invoice", "--source"])
        .arg(&input)
        .arg("--out-dir")
        .arg(&output)
        .arg("--runtime-rlib")
        .arg(f.0.join("absent.rlib"))
        .arg("--dependency-dir")
        .arg(&f.0)
        .arg("--rustc")
        .arg(f.0.join("must-not-run"))
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(2));
    assert!(result.stdout.is_empty() && !output.exists());
    assert_eq!(
        String::from_utf8(result.stderr).unwrap(),
        format!(
            "{}\n",
            diagnostic.compiler_output(input.to_str().unwrap()).unwrap()
        )
    );
}
#[test]
fn free_parse_and_type_failures_are_located_before_runtime_or_compiler_access() {
    for source in [
        "**free\ndcl-s Qty int(5);\nQty=;\n",
        "**free\ndcl-s Qty int(5);\nQty='bad';\n",
    ] {
        let diagnostic = Program::compile(source).unwrap_err();
        assert_eq!(diagnostic.line, 3);
        driver_error(source, "free", diagnostic);
    }
}
#[test]
fn column_failure_keeps_physical_source_coordinates_in_driver_output() {
    let source = "00001  dcl-s N int(5);\n00002C                   EVAL      N=\n";
    let diagnostic = Program::compile_fixed(source).unwrap_err();
    assert_eq!(diagnostic.line, 2);
    assert!(diagnostic.column > 20);
    driver_error(source, "column", diagnostic);
}
#[test]
fn observation_format_bounds_aliases_positions_and_utf8_messages() {
    let mut d = Diagnostic {
        line: 2,
        column: 1,
        message: "é\n".repeat(2048),
    };
    let report = d.compiler_output("source.rpgle").unwrap();
    let message = report.split_once("error: ").unwrap().1;
    assert!(message.len() <= 2048 && !message.chars().any(char::is_control));
    for alias in ["", "source\nsecond:1:1", "source\tfile"] {
        assert!(d.compiler_output(alias).is_none());
    }
    assert!(d.compiler_output(&"x".repeat(4097)).is_none());
    d.line = 0;
    assert!(d.compiler_output("source").is_none());
    d.line = 2;
    d.column = 65538;
    assert!(d.compiler_output("source").is_none());
}
