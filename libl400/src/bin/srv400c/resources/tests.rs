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

#[test]
fn catalog_image_command_exports_only_metadata_and_preserves_destinations_on_error() {
    let root = tempfile::tempdir().unwrap();
    let raw = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../scripts/test/fixtures/resource_cli/c.json"
    ));
    // The checked-in C fixture targets x86_64 GNU. Decode validates the host ABI.
    let mut fixture: service::resources::Config = serde_json::from_slice(raw).unwrap();
    fixture.descriptor.target = l400::service::activation::binder::Target::current();
    let Config::C(mut c) = Config::decode(&fixture.bytes().unwrap()).unwrap() else {
        panic!("C fixture")
    };
    let source = root.path().join("own.c");
    fs::write(
        &source,
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/compiler/service/resources/fixture.c"
        )),
    )
    .unwrap();
    let compile = root.path().join("compile");
    let link = root.path().join("link");
    fs::create_dir(&compile).unwrap();
    fs::create_dir(&link).unwrap();
    let package = service::resources::compile_c(&c, &source, &[], &compile).unwrap();
    let bundle = service::resources::native_image::Bundle::new(
        &package,
        service::resources::native_image::build(&package, &link).unwrap(),
    )
    .unwrap();
    let input = root.path().join("image");
    let config = root.path().join("config");
    let output = root.path().join("catalog");
    fs::write(&input, bundle.bytes().unwrap()).unwrap();
    fs::write(&config, c.bytes().unwrap()).unwrap();
    let parse = |output: &Path| {
        Cli::try_parse_from([
            "resources",
            "catalog-image",
            "--input",
            input.to_str().unwrap(),
            "--config",
            config.to_str().unwrap(),
            "--output",
            output.to_str().unwrap(),
        ])
        .unwrap()
        .command
    };
    run(parse(&output)).unwrap();
    let original = fs::read(&output).unwrap();
    let m =
        l400::service::activation::binder::imports::resources::mixed::Manifest::decode(&original)
            .unwrap();
    assert_eq!(m.descriptor, c.descriptor);
    assert!(run(parse(&output)).is_err());
    assert_eq!(fs::read(&output).unwrap(), original);
    c.state.state_bytes = 8;
    fs::write(&config, c.bytes().unwrap()).unwrap();
    let bad = root.path().join("bad");
    assert!(run(parse(&bad)).is_err());
    assert!(!bad.exists());
    assert!(
        Cli::try_parse_from([
            "resources",
            "catalog-image",
            "--input",
            "x",
            "--config",
            "y",
            "--output",
            "z",
            "--activate"
        ])
        .is_err()
    );
}
