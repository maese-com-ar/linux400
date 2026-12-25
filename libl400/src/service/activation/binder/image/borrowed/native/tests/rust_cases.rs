//! Reviewed own Rust sources compiled and consumed through the actual image path.
use super::*;
use l400_rpg_frontend::native::service::{Parameter as NativeParameter, Signature};
fn emit(name: &str, sigs: &[Signature]) -> String {
    let mut s = format!("fn {name}()->Vec<Signature>{{vec![");
    for sig in sigs {
        s.push_str(&format!(
            "Signature{{name:{:?}.into(),parameters:vec![",
            sig.name
        ));
        for NativeParameter {
            name,
            kind,
            passing,
        } in &sig.parameters
        {
            s.push_str(&format!("Parameter{{name:{name:?}.into(),kind:Kind::{kind:?},passing:Passing::{passing:?}}},"));
        }
        s.push_str(&format!(
            "],result:{}}},",
            sig.result
                .map_or("None".into(), |k| format!("Some(Kind::{k:?})"))
        ));
    }
    s + " ]}"
}
fn rust_build(root: bool, plan: build::Plan) -> OwnBuild {
    let signatures = BorrowedProgram::compile(source(root))
        .unwrap()
        .signatures(&exports(root))
        .unwrap();
    let imports = BorrowedProgram::compile(source(root)).unwrap().imports();
    let text = include_str!("provider.inc")
        .replace("__ROOT__", if root { "true" } else { "false" })
        .replace("__SIGNATURES__", &emit("signatures", &signatures))
        .replace("__IMPORTS__", &emit("imports", &imports));
    let files = tempfile::tempdir().unwrap();
    let dir = files.path();
    fs::write(dir.join("source.rs"), text).unwrap();
    let config = build::RustPlan {
        plan,
        tables: build::Tables::from_signatures(&signatures, &imports),
    };
    fs::write(dir.join("plan.json"), serde_json::to_vec(&config).unwrap()).unwrap();
    for n in ["compile", "link"] {
        fs::create_dir(dir.join(n)).unwrap();
    }
    let (rustc, frontend, sha) = tools();
    let tools = RpgImageTools {
        rustc: &rustc,
        frontend: &frontend,
        dependencies: frontend.parent().unwrap(),
        frontend_sha256: &sha,
    };
    let bytes = build::compile_rust(
        &dir.join("source.rs"),
        &dir.join("plan.json"),
        &dir.join("compile"),
        &tools,
    )
    .unwrap();
    let image = build::build(&bytes, &dir.join("link"), &tools).unwrap();
    let bundle = build::Bundle::new(&bytes, image).unwrap();
    assert_eq!(bundle.package().producer(), build::Producer::Rust);
    assert_eq!(bundle.receipt().manifest.abi, "l400-rust-borrowed-image-v1");
    OwnBuild {
        _files: files,
        bundle,
    }
}
fn setup(rt: runtime::Approval, rust_root: bool) -> Setup {
    let private = tempfile::tempdir().unwrap();
    let l = if rust_root {
        OwnBuild::leaf()
    } else {
        rust_build(
            false,
            build::Plan {
                descriptor: descriptor(false),
                profile: profile(vec![]),
            },
        )
    };
    let leaf = l.open(&rt, private.path());
    let d = descriptor(false);
    let p = profile(
        BorrowedProgram::compile(source(true))
            .unwrap()
            .imports()
            .iter()
            .map(|s| imports::Import {
                alias: s.name.clone(),
                service: "APP/LEAF".into(),
                object_id: "rpg-image-leaf-id".into(),
                artifact_sha256: crate::spool::digest(&leaf.artifact().unwrap()),
                export: d.exports.iter().find(|e| e.name == s.name).unwrap().clone(),
            })
            .collect(),
    );
    let plan = build::Plan {
        descriptor: descriptor(true),
        profile: p,
    };
    let r = if rust_root {
        rust_build(true, plan)
    } else {
        OwnBuild::try_new(true, plan, source(true)).unwrap()
    };
    let root = r.open(&rt, private.path());
    let package = mixed::Package::new(
        "APP/ROOT",
        &[
            mixed::Member {
                reference: "APP/ROOT",
                object_id: "rpg-image-root-id",
                registry: &root.registry().unwrap(),
            },
            mixed::Member {
                reference: "APP/LEAF",
                object_id: "rpg-image-leaf-id",
                registry: &leaf.registry().unwrap(),
            },
        ],
    )
    .unwrap();
    let fixture = Fixture::new();
    publish(&fixture, &package);
    Setup {
        _leaf: l,
        _root: r,
        runtime: rt,
        private,
        leaf,
        root,
        fixture,
        package,
    }
}
fn retire_native(states: Vec<mixed::State>) {
    for s in states {
        s.into_source::<Provider>().ok().unwrap().dispose().unwrap();
    }
}
#[test]
fn native_rust_and_rpg_import_each_other_with_exact_results_and_private_jobs() {
    for rust_root in [false, true] {
        let rt = runtime();
        let s = setup(rt, rust_root);
        let b = s.binder(2);
        let lock = RwLock::new(());
        for job in [0, 1] {
            let o = s.fixture.owner(job);
            let j = b.open(&o).unwrap();
            let g = s.package.link(&b, &o, &j, &lock).unwrap();
            for total in ["9007199254740992.05", "9007199254740992.07"] {
                let r = call(&g, &descriptor(true).exports[0], &input("0"));
                assert_eq!(r.result.as_deref(), Some(total));
                assert_eq!(
                    r.values,
                    vec![(1, "POSTED  ".into()), (2, "8".into()), (3, "*OFF".into())]
                );
            }
            assert_eq!(
                call(&g, &descriptor(true).exports[1], &[])
                    .result
                    .as_deref(),
                Some("4")
            );
            assert_eq!(
                call(&g, &descriptor(true).exports[2], &[])
                    .result
                    .as_deref(),
                Some("2")
            );
            retire_native(b.close(&o, &j).unwrap());
        }
        if rust_root {
            s._root.evidence("rust-root", &s.runtime);
        } else {
            s._leaf.evidence("rust-leaf", &s.runtime);
        }
        s.close();
    }
}
#[test]
fn caught_undeclared_import_or_exhausted_budget_cannot_publish_native_rust_reply() {
    for policy in ["9", "3", "4", "5"] {
        let rt = runtime();
        let s = setup(rt, true);
        let b = s.binder(1);
        let o = s.fixture.owner(0);
        let j = b.open(&o).unwrap();
        let lock = RwLock::new(());
        let g = s.package.link(&b, &o, &j, &lock).unwrap();
        let mut out = [165; 2048];
        let limits = if policy == "5" {
            imports::Limits {
                work: 60,
                ..limits()
            }
        } else {
            limits()
        };
        assert!(
            g.invoke(
                &descriptor(true).exports[0],
                &input(policy),
                limits,
                &mut out
            )
            .is_err()
        );
        assert!(out.iter().all(|b| *b == 165));
        let leaf = imports::Graph::link(&b, &o, &j, &lock, "APP/LEAF", &descriptor(false)).unwrap();
        assert_eq!(
            call(&leaf, &descriptor(false).exports[2], &[])
                .result
                .as_deref(),
            Some("2")
        );
        // An ordinary or sticky invocation rejection is not a rollback or a
        // state retirement; a new invocation has its own explicit host budget.
        assert_eq!(
            call(&g, &descriptor(true).exports[0], &input("0"))
                .result
                .as_deref(),
            Some("9007199254740992.07")
        );
        retire_native(b.close(&o, &j).unwrap());
        s.close();
    }
}
#[test]
fn controlled_native_rust_unwind_retires_only_failed_state_without_undoing_callee_effects() {
    let rt = runtime();
    let s = setup(rt, true);
    let b = s.binder(1);
    let o = s.fixture.owner(0);
    let j = b.open(&o).unwrap();
    let lock = RwLock::new(());
    let g = s.package.link(&b, &o, &j, &lock).unwrap();
    for policy in ["2", "0"] {
        let mut out = [165; 2048];
        assert!(
            g.invoke(
                &descriptor(true).exports[0],
                &input(policy),
                limits(),
                &mut out
            )
            .is_err()
        );
        assert!(out.iter().all(|b| *b == 165));
    }
    let leaf = imports::Graph::link(&b, &o, &j, &lock, "APP/LEAF", &descriptor(false)).unwrap();
    assert_eq!(
        call(&leaf, &descriptor(false).exports[2], &[])
            .result
            .as_deref(),
        Some("2")
    );
    assert_eq!(s.root.status().unwrap().active, 0);
    retire_native(b.close(&o, &j).unwrap());
    s.close();
}
#[test]
fn native_rust_loop_is_cooperatively_bounded_and_retains_state_after_rejection() {
    let rt = runtime();
    let s = setup(rt, false);
    let b = s.binder(1);
    let o = s.fixture.owner(0);
    let j = b.open(&o).unwrap();
    let lock = RwLock::new(());
    let leaf = imports::Graph::link(&b, &o, &j, &lock, "APP/LEAF", &descriptor(false)).unwrap();
    let mut out = [165; 2048];
    assert!(
        leaf.invoke(
            &descriptor(false).exports[3],
            &[],
            imports::Limits {
                work: 25,
                calls: 1,
                depth: 8
            },
            &mut out
        )
        .is_err()
    );
    assert!(out.iter().all(|b| *b == 165));
    let n = call(&leaf, &descriptor(false).exports[2], &[])
        .result
        .unwrap()
        .parse::<i16>()
        .unwrap();
    assert!(n > 0 && n < 25);
    retire_native(b.close(&o, &j).unwrap());
    s.close();
}
#[test]
fn rust_native_identity_codec_and_passing_rejection_are_explicit() {
    let plan = build::Plan {
        descriptor: descriptor(false),
        profile: profile(vec![]),
    };
    let own = rust_build(false, plan.clone());
    let bytes = own.bundle.bytes().unwrap();
    let decoded = build::Bundle::decode(&bytes).unwrap();
    assert_eq!(decoded.bytes().unwrap(), bytes);
    assert_eq!(decoded.package().producer(), build::Producer::Rust);
    assert!(
        crate::compiler::service::borrowed::Package::decode(decoded.package().bytes()).is_err()
    );
    let mut m = decoded.receipt().manifest.clone();
    m.producer = build::Producer::Rpg;
    assert!(m.bytes().is_err());
    for n in [0, bytes.len() - 1] {
        assert!(build::Bundle::decode(&bytes[..n]).is_err());
    }
    let mut corrupt = bytes;
    *corrupt.last_mut().unwrap() ^= 1;
    assert!(build::Bundle::decode(&corrupt).is_err());
    let files = tempfile::tempdir().unwrap();
    let p = files.path();
    let sigs = BorrowedProgram::compile(source(false))
        .unwrap()
        .signatures(&exports(false))
        .unwrap();
    let mut tables = build::Tables::from_signatures(&sigs, &[]);
    tables.passing[0][1] = "const".into();
    fs::write(p.join("source.rs"), "not Rust").unwrap();
    fs::write(
        p.join("plan.json"),
        serde_json::to_vec(&build::RustPlan { plan, tables }).unwrap(),
    )
    .unwrap();
    fs::create_dir(p.join("compile")).unwrap();
    let (rustc, frontend, sha) = tools();
    let tools = RpgImageTools {
        rustc: &rustc,
        frontend: &frontend,
        dependencies: frontend.parent().unwrap(),
        frontend_sha256: &sha,
    };
    assert!(
        build::compile_rust(
            &p.join("source.rs"),
            &p.join("plan.json"),
            &p.join("compile"),
            &tools
        )
        .is_err()
    );
    assert_eq!(fs::read_dir(p.join("compile")).unwrap().count(), 0);
}
