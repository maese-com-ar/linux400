//! Isolate tests that change process-wide configuration without serializing
//! the surrounding test suite or changing runtime authorization behavior.
pub(crate) fn isolated_environment_test(qualified_name: &str, test: impl FnOnce()) {
    let (_, name) = qualified_name
        .split_once("::")
        .expect("test name includes its crate module");
    if std::env::var("L400_TUI_TEST_PROCESS").as_deref() == Ok(name) {
        test();
        return;
    }
    let output = std::process::Command::new(std::env::current_exe().expect("test executable"))
        .args(["--exact", name, "--nocapture"])
        .env("L400_TUI_TEST_PROCESS", name)
        .output()
        .expect("start isolated environment test");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success() && stdout.contains("1 passed; 0 failed;"),
        "isolated test {name} must execute and pass exactly once:\n{stdout}\n{stderr}"
    );
}
