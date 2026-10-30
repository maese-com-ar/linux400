use super::*;
use imports::{Import, resources as res};
fn contract(name: &str) -> Export {
    Export {
        name: name.into(),
        native_symbol: format!("own_c_resource_{}_v1", name.to_ascii_lowercase()),
        semantic_version: 1,
        parameters: vec![
            Parameter {
                name: "MODE".into(),
                mode: Mode::Value,
                scalar: Scalar::Int16,
            },
            Parameter {
                name: "AMOUNT".into(),
                mode: Mode::CopyOut,
                scalar: Scalar::Decimal {
                    precision: 18,
                    scale: 2,
                },
            },
        ],
        result: Some(Scalar::Int16),
        context: res::CONTEXT.into(),
    }
}
fn dependency() -> Import {
    Import {
        alias: "STEP".into(),
        service: "APP/STEP".into(),
        object_id: "own-step".into(),
        artifact_sha256: "0".repeat(64),
        export: contract("STEP"),
    }
}
#[test]
fn explicit_resource_headers_never_reinterpret_abi2() {
    let e = contract("ROOT");
    let h = e.c_resources_header("own_root").unwrap();
    assert!(h.contains("l400_service_resources_v1.h"));
    assert!(h.contains("L400_SERVICE_RESOURCES_ABI"));
    assert!(e.c_header("old").is_err());
    assert!(e.c_borrowed_header("old").is_err());
    let mut old = e.clone();
    old.context = imports::CONTEXT.into();
    assert!(old.c_resources_header("old").is_err());
    assert!(old.c_borrowed_header("old").is_ok());
    assert!(
        dependency()
            .c_resources_header("own_step")
            .unwrap()
            .contains("static const uint8_t alias[]=\"STEP\"")
    );
}
#[test]
fn invalid_prefix_or_incomplete_resource_import_cannot_generate_a_binding() {
    assert!(contract("ROOT").c_resources_header("bad-prefix").is_err());
    let mut i = dependency();
    i.export.context = imports::CONTEXT.into();
    assert!(i.c_resources_header("own_step").is_err());
    let mut i = dependency();
    i.artifact_sha256 = "bad".into();
    assert!(i.c_resources_header("own_step").is_err());
}
#[test]
#[ignore = "explicit data-only own header generation, not native execution"]
fn prepare_own_resource_headers() {
    let out = std::path::PathBuf::from(
        std::env::var_os("L400_RESOURCE_HEADERS").expect("explicit private output"),
    );
    std::fs::create_dir(&out).unwrap();
    for (name, text) in [
        (
            "root.h",
            contract("ROOT").c_resources_header("own_root").unwrap(),
        ),
        (
            "step.h",
            dependency().c_resources_header("own_step").unwrap(),
        ),
    ] {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(out.join(name))
            .unwrap();
        f.write_all(text.as_bytes()).unwrap();
    }
}
#[cfg(feature = "native-service-resource-c-tests")]
#[path = "native.rs"]
mod native;

#[test]
fn registration_rejects_incomplete_declarations_without_constructing_state() {
    unsafe extern "C" fn never(_: *mut c_void, _: *const Call, _: *const Host) -> u32 {
        Status::Internal as u32
    }
    let export = contract("ROOT");
    let profile = res::profile(vec![dependency()]);
    for wrong_export in [false, true] {
        let definition = Definition {
            contract: if wrong_export {
                contract("STEP")
            } else {
                export.clone()
            },
            entry: never,
        };
        // SAFETY: this own function is never executed: invalid association must
        // reject before residence, factories or any native/provider entry.
        let result = unsafe {
            registry(
                res::descriptor(
                    "ROOT".into(),
                    "own-metadata-test".into(),
                    vec![export.clone()],
                ),
                profile.clone(),
                res::Requirements {
                    cl: false,
                    sql: true,
                    display: None,
                },
                b"own reviewed metadata fixture".to_vec(),
                vec![definition],
                if wrong_export {
                    vec![borrowed::ImportDefinition {
                        alias: "STEP".into(),
                        contract: contract("STEP"),
                    }]
                } else {
                    vec![]
                },
                || -> Result<(), String> { panic!("invalid registration constructed state") },
            )
        };
        assert!(result.is_err());
    }
}
