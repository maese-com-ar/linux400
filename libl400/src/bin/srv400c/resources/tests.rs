use super::*;
#[test]
fn resource_cli_has_only_explicit_data_operations() {
    let base = [
        "resources",
        "compile",
        "--input",
        "source",
        "--config",
        "config",
        "--output",
        "out",
    ];
    assert!(Cli::try_parse_from(base).is_ok());
    for extra in [
        "--activate",
        "--install",
        "--run",
        "--emit",
        "--cobc",
        "--rustc",
        "--language",
    ] {
        assert!(Cli::try_parse_from(base.into_iter().chain([extra])).is_err());
    }
    assert!(
        Cli::try_parse_from([
            "resources",
            "inspect",
            "--input",
            "p",
            "--config",
            "expected"
        ])
        .is_ok()
    );
    assert!(
        Cli::try_parse_from(["resources", "inspect", "--input", "p", "--output", "q"]).is_err()
    );
    assert!(
        Cli::try_parse_from([
            "resources",
            "check-config",
            "--config",
            "c",
            "--include",
            "headers"
        ])
        .is_err()
    );
}
