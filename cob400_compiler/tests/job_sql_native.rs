#![cfg(feature = "native-sql-tests")]
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
fn compiler(source: &Path, output: &Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_cob400c"));
    c.arg("--input")
        .arg(source)
        .arg("--output")
        .arg(output)
        .args(["--sql-prefix", "CPROD"])
        .env("L400_TOOLCHAIN_ARTIFACT_ONLY", "1")
        .env(
            "COBC",
            std::env::var_os("L400_COBOL_COMPILER").expect("existing GnuCOBOL"),
        );
    c
}
fn checked(c: &mut Command) {
    let r = c.output().unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
}
#[test]
fn native_cobol_uses_actual_job_driver_and_compiled_program_refuses_missing_context() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("source.cob");
    let module = dir.path().join("module.o");
    fs::write(
        &source,
        include_str!("../../rpg_frontend/examples/sql_producer.cob"),
    )
    .unwrap();
    checked(compiler(&source, &module).arg("--module"));
    let runtime = PathBuf::from(
        std::env::var_os("L400_SQL_TEST_RUNTIME_RLIB").expect("explicit current runtime rlib"),
    );
    let library = PathBuf::from(
        std::env::var_os("L400_SQL_TEST_RUNTIME_LIBDIR").expect("explicit current runtime libdir"),
    );
    let deps = PathBuf::from(
        std::env::var_os("L400_SQL_TEST_RUNTIME_DEPS").expect("explicit matching deps"),
    );
    assert!(runtime.is_file() && library.join("libl400.a").is_file() && deps.is_dir());
    let caller = dir.path().join("caller");
    let mut rustc = Command::new("rustc");
    rustc
        .args([
            "--edition=2024",
            "--crate-name",
            "l400_job_sql_native_fixture",
            "-C",
            "debuginfo=0",
            "-C",
            "panic=abort",
            "--extern",
        ])
        .arg(format!("l400={}", runtime.display()))
        .arg("-L")
        .arg(format!("dependency={}", deps.display()))
        .arg("-L")
        .arg(format!(
            "native={}",
            std::env::var("L400_COBOL_LIBDIR").unwrap()
        ))
        .args(["-l", "dylib=cob", "-C"])
        .arg(format!("link-arg={}", module.display()))
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/job_sql_caller.rs"))
        .arg("-o")
        .arg(&caller);
    checked(&mut rustc);
    let r = Command::new(&caller)
        .env_remove("L400_RUNTIME_FD")
        .env_remove("L400_RUNTIME_SOCKET")
        .output()
        .unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    println!("{}", String::from_utf8_lossy(&r.stdout));
    eprint!("{}", String::from_utf8_lossy(&r.stderr));
    assert!(String::from_utf8_lossy(&r.stdout).contains("COBSQL_JOB_DRIVER_NATIVE_OK"));
    let program = dir.path().join("program");
    checked(compiler(&source, &program).env("L400_LIB_PATH", &library));
    assert!(l400::compiler::native_elf(
        &fs::read(&program).unwrap(),
        l400::compiler::NativeArtifact::Program
    ));
    // This negative entry test has no inherited channel or endpoint and cannot reach a job/history.
    let r = Command::new(&program)
        .env_remove("L400_RUNTIME_FD")
        .env_remove("L400_RUNTIME_SOCKET")
        .output()
        .unwrap();
    assert_eq!(r.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&r.stderr)
            .contains("requires the inherited authenticated job channel")
    );
}
