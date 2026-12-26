//! Pure transport/schema tests. No service, worker, object or generated ELF runs.
use l400::{
    cl, cmd,
    compiler::{
        rpg,
        rpg_descriptor::{EntryDescriptor, MAX_BINDINGS},
    },
};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

fn fields(s: &str) -> BTreeMap<String, String> {
    cl::parse_fields(s).unwrap()
}
fn config() -> serde_json::Value {
    serde_json::json!({"compiler":"/tools with spaces/rpg400c", "rustc":"/tools/rustc",
        "frontend_rlib":"/tools/frontend.rlib", "frontend_dependencies":"/tools/frontend deps",
        "frontend_sha256":"a".repeat(64), "runtime_rlib":"/tools/runtime.rlib",
        "runtime_dependencies":"/tools/runtime deps", "runtime_sha256":"b".repeat(64)})
}
#[test]
fn exact_order_revision_and_worker_options_share_canonical_descriptor() {
    let f = fields("SRCFMT(*COLUMN) PARMVAR(qty price ROW.VALUE) RESULTVAR(total)");
    rpg::validate_options(rpg::COMMAND, &f).unwrap();
    let d = rpg::descriptor(&f, &"a".repeat(64)).unwrap();
    assert_eq!(d.profile, "column");
    assert_eq!(d.prefix, "rpgentry");
    assert_eq!(d.parameters, ["QTY", "PRICE", "ROW.VALUE"]);
    assert_eq!(d.results, ["TOTAL"]);
    assert_eq!(EntryDescriptor::from_manifest(&d.manifest()).unwrap(), d);
    assert_ne!(
        rpg::descriptor(&f, &"b".repeat(64)).unwrap().manifest(),
        d.manifest()
    );
    let empty =
        rpg::descriptor(&fields("PARMVAR(*NONE) RESULTVAR(*NONE)"), &"0".repeat(64)).unwrap();
    assert!(empty.parameters.is_empty() && empty.results.is_empty());
    assert_eq!(empty.profile, "free");
}
#[test]
fn unsupported_cross_language_features_and_ambiguous_bindings_are_rejected() {
    for s in [
        "SRCFMT(*FIXED)",
        "SRCFMT(GUESS)",
        "PARMVAR(A A)",
        "PARMVAR(A,B)",
        "PARMVAR()",
        "RESULTVAR(../P)",
        "MODULE(QGPL/M)",
        "INCSRCFILE(QGPL/S)",
        "INCSRCMBR(H)",
        "ENTRY(MAIN)",
    ] {
        assert!(
            rpg::validate_options(rpg::COMMAND, &fields(s)).is_err(),
            "{s}"
        );
    }
    for command in ["CRTPGM", "CRTCLPGM", "CRTCBLPGM"] {
        assert!(rpg::validate_options(command, &fields("PARMVAR(A)")).is_err());
        rpg::validate_options(command, &fields("TEXT('unchanged')")).unwrap();
    }
    let s = format!(
        "PARMVAR({})",
        (0..65)
            .map(|n| format!("A{n}"))
            .collect::<Vec<_>>()
            .join(" ")
    );
    assert!(rpg::validate_options(rpg::COMMAND, &fields(&s)).is_err());
}
#[test]
fn malformed_or_extra_descriptor_bytes_never_become_worker_options() {
    let d = rpg::descriptor(&BTreeMap::new(), &"0".repeat(64))
        .unwrap()
        .manifest();
    for s in [
        d.clone() + "EXTRA\n",
        d.replace("PROFILE free", "PROFILE free\nPATH /tmp"),
        d.replace("RESULTS -", "RESULTS a"),
        d.replace(
            "SOURCE_SHA256 ",
            &format!("SOURCE_SHA256 {}", "0".repeat(64)),
        ),
        d.replace("END\n", "END"),
    ] {
        assert!(EntryDescriptor::from_manifest(&s).is_err());
    }
    assert!(EntryDescriptor::from_manifest(&"x".repeat(MAX_BINDINGS + 1)).is_err());
}
#[test]
fn toolchain_schema_is_explicit_complete_and_fail_closed() {
    serde_json::from_value::<rpg::Toolchain>(config()).unwrap();
    for name in [
        "compiler",
        "rustc",
        "frontend_rlib",
        "frontend_dependencies",
        "frontend_sha256",
        "runtime_rlib",
        "runtime_dependencies",
        "runtime_sha256",
    ] {
        let mut value = config();
        value.as_object_mut().unwrap().remove(name);
        assert!(
            serde_json::from_value::<rpg::Toolchain>(value).is_err(),
            "{name}"
        );
    }
    let mut value = config();
    value["guess_runtime"] = true.into();
    assert!(serde_json::from_value::<rpg::Toolchain>(value).is_err());
    for pin in ["BAD", &"A".repeat(64)] {
        let mut value = config();
        value["runtime_sha256"] = pin.into();
        let tools = serde_json::from_value::<rpg::Toolchain>(value).unwrap();
        let mut calls = 0;
        assert!(
            tools
                .canonicalize(|_, _| {
                    calls += 1;
                    Ok(PathBuf::new())
                })
                .is_err()
        );
        assert_eq!(calls, 0);
    }
}
#[test]
fn every_configured_path_uses_the_existing_caller_policy_without_bypass() {
    let tools: rpg::Toolchain = serde_json::from_value(config()).unwrap();
    let mut calls = vec![];
    let tools = tools
        .canonicalize(|p, d| {
            calls.push((p.to_owned(), d));
            Ok(p.to_owned())
        })
        .unwrap();
    assert_eq!(calls.len(), 6);
    assert_eq!(calls.iter().filter(|(_, d)| *d).count(), 2);
    assert_eq!(tools.runtime_rlib, Path::new("/tools/runtime.rlib"));
    for denied in 0..6 {
        let tools: rpg::Toolchain = serde_json::from_value(config()).unwrap();
        let mut count = 0;
        let result = tools.canonicalize(|p, _| {
            let i = count;
            count += 1;
            if i == denied {
                Err(std::io::Error::other("existing policy denied path"))
            } else {
                Ok(p.to_owned())
            }
        });
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("existing policy denied path")
        );
        assert_eq!(count, denied + 1);
    }
}
#[test]
fn producer_paths_remain_single_argv_values_never_shell_or_environment() {
    let tools: rpg::Toolchain = serde_json::from_value(config()).unwrap();
    let argv = tools.arguments();
    assert_eq!(argv.len(), 16);
    assert_eq!(argv[0], "--bindings");
    assert_eq!(argv[1], rpg::BINDINGS_FILE);
    assert_eq!(argv[5], "/tools/frontend deps");
    assert_eq!(argv[11], "/tools/runtime deps");
    assert_eq!(argv[14], "--rustc");
    assert_eq!(argv[15], "/tools/rustc");
    assert!(
        !argv
            .iter()
            .any(|v| v == "--module" || v == "--entry" || v == "--link")
    );
}
#[test]
fn metadata_exposes_only_the_supported_program_contract_and_existing_authority() {
    let m = cmd::runtime_command_metadata(rpg::COMMAND).unwrap();
    assert_eq!(cmd::COMMAND_METADATA_SCHEMA_VERSION, 130);
    assert_eq!(m.authority, "*CHANGE");
    assert_eq!(m.status(), "partial");
    let names = m.parameters.iter().map(|p| p.name).collect::<Vec<_>>();
    assert_eq!(
        names,
        [
            "PGM",
            "SRCFILE",
            "SRCMBR",
            "REPLACE",
            "TEXT",
            "OUTPUT",
            "OUTQ",
            "SRCFMT",
            "PARMVAR",
            "RESULTVAR",
            "RCDSRCFILE",
            "RCDSRCMBR",
            "RPTSRCFILE",
            "RPTSRCMBR"
        ]
    );
    let required: Vec<_> = m
        .parameters
        .iter()
        .filter(|p| p.required)
        .map(|p| p.name)
        .collect();
    assert_eq!(required, ["PGM", "SRCFILE", "SRCMBR"]);
    let format = m.parameters.iter().find(|p| p.name == "SRCFMT").unwrap();
    assert_eq!(format.default, "*FREE");
    let source = "a".repeat(64);
    for (choice, profile) in [(format.default, "free"), ("*COLUMN", "column")] {
        assert!(format.values.split_whitespace().any(|word| word == choice));
        let selected = fields(&format!("SRCFMT({choice})"));
        assert_eq!(
            rpg::descriptor(&selected, &source).unwrap().profile,
            profile
        );
    }
    assert_eq!(
        rpg::descriptor(&BTreeMap::new(), &source).unwrap().profile,
        "free"
    );
    assert!(
        m.examples()
            .iter()
            .any(|e| e.contains("PARMVAR(PRICE QTY)"))
    );
    assert!(cmd::command_metadata("CRTRPGMOD").is_none());
}
