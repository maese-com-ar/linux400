use super::*;
use crate::{auth::L400Authority, object, service::activation::tests::Fixture};
use imports::{Graph, Import, Limits};
use l400_rpg_frontend::service_producer::BorrowedProgram;
use std::{fs, sync::RwLock};
mod root {
    include!("root_native.inc");
}
mod leaf {
    include!("leaf_native.inc");
}
fn descriptor<N: BorrowedService>(name: &str) -> Descriptor {
    imports::descriptor(
        name.into(),
        "rpg-free1-borrowed-native-v1".into(),
        N::signatures()
            .iter()
            .map(|s| Export {
                name: s.name.clone(),
                native_symbol: format!("rpg_{}_v1", s.name.to_ascii_lowercase()),
                semantic_version: 1,
                parameters: s
                    .parameters
                    .iter()
                    .map(|p| Parameter {
                        name: p.name.clone(),
                        scalar: scalar(p.kind),
                        mode: match p.passing {
                            Passing::Reference => Mode::CopyInOut,
                            _ => Mode::Value,
                        },
                    })
                    .collect(),
                result: s.result.map(scalar),
                context: imports::CONTEXT.into(),
            })
            .collect(),
    )
}
fn profile(imports: Vec<Import>) -> Profile {
    Profile {
        profile_version: 1,
        context: imports::CONTEXT.into(),
        imports,
    }
}
fn leaf_registry() -> Registry<Provider> {
    let mut payload = include_bytes!("../provider.rpgle").to_vec();
    payload.extend(include_bytes!("leaf_native.inc"));
    registry::<leaf::Service>(
        descriptor::<leaf::Service>("RPGLEAF"),
        profile(vec![]),
        payload,
    )
    .unwrap()
}
fn root_profile(leaf: &Registry<Provider>) -> Profile {
    profile(
        root::Service::imports()
            .iter()
            .map(|s| Import {
                alias: s.name.clone(),
                service: "APP/LEAF".into(),
                object_id: "rpg-leaf-id".into(),
                artifact_sha256: crate::spool::digest(&leaf.artifact().unwrap()),
                export: leaf
                    .descriptor()
                    .exports
                    .iter()
                    .find(|e| e.name == s.name)
                    .unwrap()
                    .clone(),
            })
            .collect(),
    )
}
fn install(f: &Fixture, name: &str, r: &Registry<Provider>, id: &str) {
    let source = f.root.path().join("APP/COUNTER");
    let path = f.root.path().join("APP").join(name);
    fs::write(&path, r.artifact().unwrap()).unwrap();
    for a in xattr::list(&source).unwrap() {
        xattr::set(&path, &a, &xattr::get(&source, &a).unwrap().unwrap()).unwrap();
    }
    xattr::set(path, object::L400_ID_ATTR, id.as_bytes()).unwrap();
}
fn setup(edit: impl FnOnce(&mut Profile)) -> (Fixture, Binder<Provider>, Descriptor, Descriptor) {
    let f = Fixture::new();
    let leaf = leaf_registry();
    let mut p = root_profile(&leaf);
    edit(&mut p);
    let mut payload = include_bytes!("root.rpgle").to_vec();
    payload.extend(include_bytes!("root_native.inc"));
    let root =
        registry::<root::Service>(descriptor::<root::Service>("RPGROOT"), p, payload).unwrap();
    install(&f, "LEAF", &leaf, "rpg-leaf-id");
    install(&f, "ROOT", &root, "rpg-root-id");
    let rd = root.descriptor().clone();
    let ld = leaf.descriptor().clone();
    (f, Binder::new(2, 4, vec![root, leaf]).unwrap(), rd, ld)
}
fn limits() -> Limits {
    Limits {
        work: 200,
        calls: 20,
        depth: 8,
    }
}
fn input(policy: &str) -> [&str; 5] {
    ["0.01", "before  ", "0", "*OFF", policy]
}
fn call(g: &Graph<'_, Provider>, e: &Export, inputs: &[&str]) -> Reply {
    let mut out = [165; 2048];
    let n = g.invoke(e, inputs, limits(), &mut out).unwrap();
    assert!(out[n..].iter().all(|b| *b == 165));
    serde_json::from_slice(&out[..n]).unwrap()
}
#[test]
fn compiled_borrowed_rpg_modules_are_reproducible_and_profile_is_explicit() {
    for (source, exports, output) in [
        (
            include_str!("root.rpgle"),
            vec!["RUN", "OBSERVE", "LOCALCOUNT"],
            include_str!("root_native.inc"),
        ),
        (
            include_str!("../provider.rpgle"),
            vec!["POST", "READ", "COUNTER", "SPIN"],
            include_str!("leaf_native.inc"),
        ),
    ] {
        let p = BorrowedProgram::compile(source).unwrap();
        assert_eq!(p.emit_rust_module(&exports).unwrap(), output);
        assert!(!output.contains("ControlBudget::new"));
        assert!(!output.contains("main_body"));
        assert!(p.emit_rust_module(&[]).is_err());
        assert!(p.emit_rust_module(&[exports[0], exports[0]]).is_err());
    }
    assert!(l400_rpg_frontend::Program::compile(include_str!("root.rpgle")).is_err());
    let p = BorrowedProgram::compile(include_str!("root.rpgle")).unwrap();
    assert!(p.emit_rust_module(&["POST"]).is_err());
    let main = BorrowedProgram::compile("**free\ndcl-s N int(5);N=1;dcl-proc P;end-proc;").unwrap();
    assert!(main.emit_rust_module(&["P"]).is_err());
    let cycle = BorrowedProgram::compile("**free\ndcl-proc P; P();end-proc;").unwrap();
    assert!(cycle.emit_rust_module(&["P"]).is_err());
    let cycle=BorrowedProgram::compile("**free\ndcl-proc P; dcl-pi *n int(5);end-pi;return Q();end-proc;dcl-proc Q;dcl-pi *n int(5);end-pi;return P();end-proc;").unwrap();
    assert!(cycle.emit_rust_module(&["P"]).is_err());
}
#[test]
fn actual_native_rpg_producer_imports_preserve_exact_values_and_private_job_state() {
    let (f, b, rd, _) = setup(|_| {});
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let lock = RwLock::new(());
    let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &rd).unwrap();
    for expected in ["9007199254740992.05", "9007199254740992.07"] {
        let r = call(&g, &rd.exports[0], &input("0"));
        assert_eq!(r.result.as_deref(), Some(expected));
        assert_eq!(
            r.values,
            vec![(1, "POSTED  ".into()), (2, "8".into()), (3, "*OFF".into())]
        );
    }
    assert_eq!(call(&g, &rd.exports[1], &[]).result.as_deref(), Some("4"));
    assert_eq!(call(&g, &rd.exports[2], &[]).result.as_deref(), Some("2"));
    let other = f.owner(1);
    let oj = b.open(&other).unwrap();
    let og = Graph::link(&b, &other, &oj, &lock, "APP/ROOT", &rd).unwrap();
    assert_eq!(
        call(&og, &rd.exports[0], &input("0")).result.as_deref(),
        Some("9007199254740992.05")
    );
    b.close(&o, &j).unwrap();
    assert!(
        g.invoke(&rd.exports[0], &input("0"), limits(), &mut [165; 2048])
            .is_err()
    );
    b.close(&other, &oj).unwrap();
}
#[test]
fn shared_work_calls_and_local_depth_are_not_reset_by_native_rpg_imports() {
    for (l, expected_effects) in [
        (
            Limits {
                work: 200,
                calls: 2,
                depth: 8,
            },
            "1",
        ),
        (
            Limits {
                work: 200,
                calls: 20,
                depth: 5,
            },
            "1",
        ),
        (
            Limits {
                work: 20,
                calls: 20,
                depth: 8,
            },
            "1",
        ),
    ] {
        let (f, b, rd, ld) = setup(|_| {});
        let o = f.owner(0);
        let j = b.open(&o).unwrap();
        let lock = RwLock::new(());
        let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &rd).unwrap();
        let mut out = [165; 2048];
        assert!(g.invoke(&rd.exports[0], &input("0"), l, &mut out).is_err());
        assert!(out.iter().all(|v| *v == 165));
        // Prior native effects survive; failure never promises transaction rollback.
        let leaf = Graph::link(&b, &o, &j, &lock, "APP/LEAF", &ld).unwrap();
        assert_eq!(
            call(&leaf, &ld.exports[2], &[]).result.as_deref(),
            Some(expected_effects)
        );
        assert!(call(&g, &rd.exports[0], &input("0")).result.is_some());
        b.close(&o, &j).unwrap();
    }
    // Root graph + root PI + external frame + leaf graph + leaf PI + local Fresh.
    let (f, b, rd, _) = setup(|_| {});
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let lock = RwLock::new(());
    let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &rd).unwrap();
    assert!(
        g.invoke(
            &rd.exports[0],
            &input("0"),
            Limits {
                work: 200,
                calls: 3,
                depth: 6
            },
            &mut [165; 2048]
        )
        .is_ok()
    );
    b.close(&o, &j).unwrap();
}
#[test]
fn import_native_error_or_root_capacity_failure_never_partially_accepts_outputs() {
    for (policy, capacity, effects) in [("1", 2048, "1"), ("0", 1, "2")] {
        let (f, b, rd, ld) = setup(|_| {});
        let o = f.owner(0);
        let j = b.open(&o).unwrap();
        let lock = RwLock::new(());
        let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &rd).unwrap();
        let mut out = vec![165; capacity];
        assert!(
            g.invoke(&rd.exports[0], &input(policy), limits(), &mut out)
                .is_err()
        );
        assert!(out.iter().all(|b| *b == 165));
        let leaf = Graph::link(&b, &o, &j, &lock, "APP/LEAF", &ld).unwrap();
        assert_eq!(
            call(&leaf, &ld.exports[2], &[]).result.as_deref(),
            Some(effects)
        );
        b.close(&o, &j).unwrap();
    }
}
#[test]
fn registration_rejects_missing_extra_or_incompatible_native_import_contracts() {
    let leaf = leaf_registry();
    let d = descriptor::<root::Service>("ROOT");
    for case in 0..5 {
        let mut p = root_profile(&leaf);
        match case {
            0 => {
                p.imports.pop();
            }
            1 => {
                p.imports.swap(0, 1);
            }
            2 => {
                p.imports[0].export.parameters[1].mode = Mode::CopyOut;
            }
            3 => {
                p.imports[0].export.parameters[0].scalar = Scalar::Int16;
            }
            4 => {
                p.imports[0].alias = "OTHER".into();
            }
            _ => unreachable!(),
        }
        assert!(registry::<root::Service>(d.clone(), p, vec![]).is_err());
    }
}
#[test]
fn native_rpg_import_pins_and_authorities_are_rechecked_without_accepting_stale_output() {
    for case in 0..3 {
        let (f, b, rd, _) = setup(|p| {
            if case == 0 {
                p.imports[0].artifact_sha256 = "0".repeat(64);
            }
        });
        let o = f.owner(0);
        let j = b.open(&o).unwrap();
        let lock = RwLock::new(());
        if case == 0 {
            assert!(Graph::link(&b, &o, &j, &lock, "APP/ROOT", &rd).is_err());
        } else {
            let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &rd).unwrap();
            call(&g, &rd.exports[0], &input("0"));
            let path = f.root.path().join("APP/LEAF");
            if case == 1 {
                f.rights("APP/LEAF", L400Authority::Exclude);
            } else {
                xattr::set(&path, object::L400_ID_ATTR, b"replacement-id").unwrap();
            }
            let mut out = [165; 2048];
            assert!(
                g.invoke(&rd.exports[0], &input("0"), limits(), &mut out)
                    .is_err()
            );
            assert!(out.iter().all(|b| *b == 165));
            if case == 1 {
                f.rights("APP/LEAF", L400Authority::Use);
                assert!(
                    g.invoke(&rd.exports[0], &input("0"), limits(), &mut out)
                        .is_ok()
                );
            }
        }
        b.close(&o, &j).unwrap();
    }
}
