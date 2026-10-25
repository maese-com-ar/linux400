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

#[test]
fn resource_languages_accept_only_complete_existing_tool_options() {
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
    assert!(
        Cli::try_parse_from(base.into_iter().chain([
            "--cobc",
            "existing-cobc",
            "-I",
            "own-includes"
        ]))
        .is_ok()
    );
    let native = [
        "--rustc",
        "existing-rustc",
        "--frontend-rlib",
        "own-frontend",
        "--frontend-dependencies",
        "deps",
        "--frontend-sha256",
        "digest",
    ];
    assert!(Cli::try_parse_from(base.into_iter().chain(native)).is_ok());
    let image = [
        "resources",
        "build-image",
        "--input",
        "p",
        "--config",
        "c",
        "--output",
        "i",
    ];
    assert!(Cli::try_parse_from(image.into_iter().chain(native)).is_ok());
    for args in [
        vec!["--rustc", "existing"],
        vec!["--frontend-rlib", "own"],
        vec!["--frontend-dependencies", "deps"],
        vec!["--frontend-sha256", "sha"],
    ] {
        assert!(Cli::try_parse_from(base.into_iter().chain(args)).is_err());
    }
    for flag in ["--run", "--load", "--install", "--activate", "--runtime"] {
        assert!(Cli::try_parse_from(base.into_iter().chain([flag])).is_err());
        assert!(Cli::try_parse_from(image.into_iter().chain([flag])).is_err());
    }
}
