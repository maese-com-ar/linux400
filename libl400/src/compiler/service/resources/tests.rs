use super::*;
use crate::service::activation::binder::{Export, Mode, Parameter, Scalar, imports};
use std::path::PathBuf;
pub(crate) fn config() -> Config {
    let e = |name: &str, symbol: &str| Export {
        name: name.into(),
        native_symbol: symbol.into(),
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
        context: resource::CONTEXT.into(),
    };
    Config {
        config_version: 1,
        language: "c".into(),
        descriptor: resource::descriptor(
            "CROOT".into(),
            "own-resource-artifact-test".into(),
            vec![e("ROOT", "resource_root")],
        ),
        profile: resource::profile(vec![imports::Import {
            alias: "STEP".into(),
            service: "APP/STEP".into(),
            object_id: "own-resource-step".into(),
            artifact_sha256: "a".repeat(64),
            export: e("STEP", "resource_step"),
        }]),
        requirements: resource::Requirements {
            cl: false,
            sql: true,
            display: Some(resource::DisplayContract {
                alias: "SCREEN".into(),
                reference: "APP/DISPLAY".into(),
                object_id: "own-display".into(),
                manifest_sha256: "b".repeat(64),
            }),
        },
        state: image::Plan {
            state_bytes: 4,
            state_alignment: 4,
        },
    }
}
fn compile() -> (tempfile::TempDir, Config, Vec<u8>) {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("own.c");
    fs::write(&source, include_str!("fixture.c")).unwrap();
    let work = root.path().join("build");
    fs::create_dir(&work).unwrap();
    let c = config();
    let bytes = compile_c(&c, &source, &[], &work).unwrap();
    (root, c, bytes)
}
#[test]
fn real_c_package_roundtrips_and_exact_expectation_checks_every_contract() {
    let (_root, c, bytes) = compile();
    let p = Package::decode(&bytes).unwrap();
    assert_eq!(p.config(), &c);
    assert_eq!(p.bytes(), bytes);
    assert!(p.report()["resources_resolved"].as_bool() == Some(false));
    assert_eq!(p.report()["module_executed"], false);
    p.validate_against(&c).unwrap();
    let mut changed = c.clone();
    changed.requirements.sql = false;
    assert!(p.validate_against(&changed).is_err());
    let mut changed = c.clone();
    changed.profile.imports[0].artifact_sha256 = "0".repeat(64);
    assert!(p.validate_against(&changed).is_err());
    let mut changed = c.clone();
    changed.state.state_bytes = 8;
    assert!(p.validate_against(&changed).is_err());
    let mut changed = c.clone();
    changed.descriptor.exports[0].semantic_version += 1;
    assert!(p.validate_against(&changed).is_err());
}
#[test]
fn config_rejects_cross_profile_missing_resources_unknown_fields_and_reserved_symbols() {
    let c = config();
    let mut bad = c.clone();
    bad.config_version = 2;
    assert!(bad.validate().is_err());
    let mut bad = c.clone();
    bad.language = "cobol".into();
    assert!(bad.validate().is_err());
    let mut bad = c.clone();
    bad.profile = imports::Profile {
        profile_version: 1,
        context: imports::CONTEXT.into(),
        imports: vec![],
    };
    assert!(bad.validate().is_err());
    let mut bad = c.clone();
    bad.requirements = resource::Requirements {
        cl: false,
        sql: false,
        display: None,
    };
    assert!(bad.validate().is_err());
    let mut bad = c.clone();
    bad.requirements.display.as_mut().unwrap().manifest_sha256 = "invalid".into();
    assert!(bad.validate().is_err());
    let mut bad = c.clone();
    bad.descriptor.exports[0].native_symbol = image::INIT.into();
    assert!(bad.validate().is_err());
    let mut value = serde_json::to_value(c).unwrap();
    value["activate"] = true.into();
    assert!(Config::decode(&serde_json::to_vec(&value).unwrap()).is_err());
}
#[test]
fn corrupted_or_noncanonical_packages_never_decode() {
    let (_root, c, bytes) = compile();
    for length in [0, 1, 12, bytes.len() - 1] {
        assert!(Package::decode(&bytes[..length]).is_err());
    }
    let mut corrupt = bytes.clone();
    *corrupt.last_mut().unwrap() ^= 1;
    assert!(Package::decode(&corrupt).is_err());
    let a = Artifact::decode(&bytes).unwrap();
    let start = MAGIC.len() + 4;
    let len = u32::from_le_bytes(a.payload()[MAGIC.len()..start].try_into().unwrap()) as usize;
    let recipe: Recipe = serde_json::from_slice(&a.payload()[start..start + len]).unwrap();
    let pretty = serde_json::to_vec_pretty(&recipe).unwrap();
    let mut payload = MAGIC.to_vec();
    payload.extend((pretty.len() as u32).to_le_bytes());
    payload.extend(pretty);
    payload.extend(&a.payload()[start + len..]);
    let bad = Artifact::encode(&c.descriptor, &payload).unwrap();
    assert!(Package::decode(&bad).is_err());
}
#[test]
fn full_symbol_and_section_validation_rejects_forged_elf_with_matching_digest() {
    let (_root, c, bytes) = compile();
    let p = Package::decode(&bytes).unwrap();
    assert!(Package::encode(&c, &p.module()[..64], &"0".repeat(64)).is_err());
    let mut module = p.module().to_vec();
    let sh = u64::from_le_bytes(module[40..48].try_into().unwrap()) as usize;
    let count = u16::from_le_bytes(module[60..62].try_into().unwrap()) as usize;
    let mut changed = false;
    for i in 0..count {
        let s = sh + i * 64;
        if u32::from_le_bytes(module[s + 4..s + 8].try_into().unwrap()) != 2 {
            continue;
        }
        let off = u64::from_le_bytes(module[s + 24..s + 32].try_into().unwrap()) as usize;
        let size = u64::from_le_bytes(module[s + 32..s + 40].try_into().unwrap()) as usize;
        for at in (off..off + size).step_by(24) {
            if module[at + 4] == 0x12 {
                module[at + 4] = 0x11;
                changed = true;
                break;
            }
        }
        if changed {
            break;
        }
    }
    assert!(changed);
    assert!(Package::encode(&c, &module, &"0".repeat(64)).is_err());
}
#[test]
fn abi2_configuration_and_package_reject_resource_profile_instead_of_retagging() {
    let (_root, c, bytes) = compile();
    let module = Package::decode(&bytes).unwrap().module;
    let mut d = c.descriptor.clone();
    d.descriptor_version = 2;
    d.abi = "l400-service-borrowed-imports-v1".into();
    for e in &mut d.exports {
        e.context = imports::CONTEXT.into();
    }
    let foreign = resource::profile(vec![]);
    let old = borrowed::tool::Config {
        config_version: 1,
        construction: borrowed::tool::Construction::C(borrowed::tool::CPlan {
            descriptor: d.clone(),
            profile: foreign.clone(),
            state: c.state.clone(),
        }),
    };
    assert!(old.validate().is_err());
    assert!(
        borrowed::Package::encode(&d, &foreign, c.state.clone(), &module, &"0".repeat(64)).is_err()
    );
    let mut old = old;
    let borrowed::tool::Construction::C(ref mut old_c) = old.construction else {
        unreachable!()
    };
    old_c.profile = imports::Profile {
        profile_version: 1,
        context: imports::CONTEXT.into(),
        imports: vec![],
    };
    assert!(old.validate().is_ok());
}
#[test]
#[ignore = "Explicit own data-only preparation for the real CLI matrix"]
fn prepare_resource_cli_sources() {
    let out = PathBuf::from(std::env::var_os("L400_RESOURCE_CLI_FIXTURES").unwrap());
    assert!(!out.exists());
    fs::create_dir(&out).unwrap();
    fs::write(out.join("config.json"), config().bytes().unwrap()).unwrap();
    fs::write(out.join("own.c"), include_str!("fixture.c")).unwrap();
}
