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
#[test]
fn image_cli_requires_expected_config_and_has_no_execution_or_runtime_options() {
    let args = [
        "resources",
        "build-image",
        "--input",
        "package",
        "--config",
        "config",
        "--output",
        "image",
    ];
    assert!(Cli::try_parse_from(args).is_ok());
    for flag in [
        "--load",
        "--run",
        "--install",
        "--activate",
        "--runtime",
        "--cobc",
        "--rustc",
        "--include",
    ] {
        assert!(Cli::try_parse_from(args.into_iter().chain([flag])).is_err());
    }
    assert!(
        Cli::try_parse_from([
            "resources",
            "inspect-image",
            "--input",
            "image",
            "--config",
            "expected"
        ])
        .is_ok()
    );
    assert!(Cli::try_parse_from(["resources", "inspect-image", "--input", "image"]).is_err());
}
