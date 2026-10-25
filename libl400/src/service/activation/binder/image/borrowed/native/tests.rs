//! Actual own RPG-FREE1 compiler/object/image/graph consumer, no installed entry.
use super::*;
use crate::compiler::service::image::RpgImageTools;
use crate::{auth::L400Authority, object, service::activation::tests::Fixture};
use l400_rpg_frontend::{
    native::{Kind, service::Passing},
    service_producer::BorrowedProgram,
};
use std::{fs, io, path::PathBuf, sync::RwLock};
fn source(root: bool) -> &'static str {
    if root {
        include_str!("../../../rpg/borrowed/root.rpgle")
    } else {
        include_str!("../../../rpg/provider.rpgle")
    }
}
fn exports(root: bool) -> Vec<&'static str> {
    if root {
        vec!["RUN", "OBSERVE", "LOCALCOUNT"]
    } else {
        vec!["POST", "READ", "COUNTER", "SPIN"]
    }
}
fn descriptor(root: bool) -> Descriptor {
    let p = BorrowedProgram::compile(source(root)).unwrap();
    let signatures = p.signatures(&exports(root)).unwrap();
    imports::descriptor(
        if root { "RPGIMAGEROOT" } else { "RPGIMAGELEAF" }.into(),
        "own-native-borrowed-rpg1".into(),
        signatures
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
                        mode: if p.passing == Passing::Reference {
                            Mode::CopyInOut
                        } else {
                            Mode::Value
                        },
                        scalar: match p.kind {
                            Kind::Character(n) => Scalar::Character { length: n as u32 },
                            Kind::Packed(p, s) => Scalar::Decimal {
                                precision: p,
                                scale: s,
                            },
                            Kind::Indicator => Scalar::Indicator,
                            Kind::Integer16 => Scalar::Int16,
                        },
                    })
                    .collect(),
                result: s.result.map(|k| match k {
                    Kind::Character(n) => Scalar::Character { length: n as u32 },
                    Kind::Packed(p, s) => Scalar::Decimal {
                        precision: p,
                        scale: s,
                    },
                    Kind::Indicator => Scalar::Indicator,
                    Kind::Integer16 => Scalar::Int16,
                }),
                context: imports::CONTEXT.into(),
            })
            .collect(),
    )
}
fn profile(imports: Vec<imports::Import>) -> imports::Profile {
    imports::Profile {
        profile_version: 1,
        context: imports::CONTEXT.into(),
        imports,
    }
}
fn tools() -> (PathBuf, PathBuf, String) {
    (
        PathBuf::from(std::env::var_os("RUSTC").unwrap()),
        PathBuf::from(std::env::var_os("L400_IMAGE_FRONTEND").unwrap()),
        std::env::var("L400_IMAGE_FRONTEND_SHA256").unwrap(),
    )
}
fn runtime_for_bundle(bundle: &build::Bundle) -> runtime::Approval {
    let names = bundle
        .receipt()
        .manifest
        .requirements
        .needed
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>();
    let modules = runtime::capture_closure(&names).unwrap();
    for m in &modules {
        assert!(
            m.path.starts_with("/usr/lib")
                || m.path
                    .starts_with("/workspace/.linux400-env/sysroot/usr/lib")
        );
    }
    // SAFETY: exact required already-resident runtime; no loading/search.
    unsafe { runtime::Approval::reviewed_resident_modules(modules) }.unwrap()
}

// Preserve the independently gated mixed-Rust fixture contract unchanged.
#[cfg(feature = "native-service-borrowed-rust-image-tests")]
fn runtime() -> runtime::Approval {
    let modules = runtime::capture_closure(&[
        "libc.so.6",
        "libgcc_s.so.1",
        "ld-linux-x86-64.so.2",
        "libm.so.6",
    ])
    .unwrap();
    for m in &modules {
        assert!(m.path.starts_with("/usr/lib"));
    }
    // SAFETY: exact already resident platform runtime closure, no loading/search.
    unsafe { runtime::Approval::reviewed_resident_modules(modules) }.unwrap()
}
struct OwnBuild {
    _files: tempfile::TempDir,
    bundle: build::Bundle,
}
impl OwnBuild {
    fn try_new(root: bool, plan: build::Plan, source: &str) -> io::Result<Self> {
        let files = tempfile::tempdir()?;
        let dir = files.path();
        fs::write(dir.join("source.rpgle"), source)?;
        fs::write(dir.join("plan.json"), serde_json::to_vec(&plan)?)?;
        fs::create_dir(dir.join("compile"))?;
        fs::create_dir(dir.join("link"))?;
        let (rustc, frontend, sha) = tools();
        let tools = RpgImageTools {
            rustc: &rustc,
            frontend: &frontend,
            dependencies: frontend.parent().unwrap(),
            frontend_sha256: &sha,
        };
        let package = build::compile_rpg(
            &dir.join("source.rpgle"),
            &dir.join("plan.json"),
            &dir.join("compile"),
            &tools,
        )?;
        let built = build::build(&package, &dir.join("link"), &tools)?;
        let bundle = build::Bundle::new(&package, built)?;
        assert_eq!(bundle.package().plan().descriptor, descriptor(root));
        Ok(Self {
            _files: files,
            bundle,
        })
    }
    fn leaf() -> Self {
        Self::try_new(
            false,
            build::Plan {
                descriptor: descriptor(false),
                profile: profile(vec![]),
            },
            source(false),
        )
        .unwrap()
    }
    fn approval(&self) -> Approval {
        // SAFETY: direct reviewed own source, exact matching frontend and private
        // compilation/link above. No client or catalog receipt auto-approval.
        unsafe { Approval::reviewed_project_build(self.bundle.receipt().clone()) }.unwrap()
    }
    fn open(&self, runtime: &runtime::Approval, path: &Path) -> Image {
        Image::open(&self.approval(), runtime, &self.bundle, path).unwrap()
    }
    fn evidence(&self, name: &str, rt: &runtime::Approval) {
        if let Some(dir) = std::env::var_os("L400_NATIVE_EVIDENCE_DIR") {
            fs::write(Path::new(&dir).join(format!("borrowed-rpg-{name}.json")),serde_json::to_vec_pretty(&serde_json::json!({"receipt":self.bundle.receipt(),"bundle_sha256":crate::spool::digest(&self.bundle.bytes().unwrap()),"package_bytes":self.bundle.package().bytes().len(),"module_bytes":self.bundle.package().module().len(),"image_bytes":self.bundle.image().len(),"runtime_sha256":rt.digest().unwrap(),"reviewed_resident_modules":rt.modules(),"own_source_only":true,"process_resident":true})).unwrap()).unwrap();
        }
    }
}
struct Setup {
    _leaf: OwnBuild,
    _root: OwnBuild,
    private: tempfile::TempDir,
    runtime: runtime::Approval,
    leaf: Image,
    root: Image,
    fixture: Fixture,
    package: mixed::Package,
}
impl Setup {
    fn new() -> Self {
        let private = tempfile::tempdir().unwrap();
        let l = OwnBuild::leaf();
        let rt = runtime_for_bundle(&l.bundle);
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
        let r = OwnBuild::try_new(
            true,
            build::Plan {
                descriptor: descriptor(true),
                profile: p,
            },
            source(true),
        )
        .unwrap();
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
        Self {
            _leaf: l,
            _root: r,
            private,
            runtime: rt,
            leaf,
            root,
            fixture,
            package,
        }
    }
    fn binder(&self, n: usize) -> Binder<mixed::State> {
        Binder::new(
            n,
            8,
            vec![self.root.registry().unwrap(), self.leaf.registry().unwrap()],
        )
        .unwrap()
    }
    fn close(&self) {
        self.root.close().unwrap();
        self.leaf.close().unwrap();
        assert_eq!(fs::read_dir(self.private.path()).unwrap().count(), 0);
    }
}
fn publish(f: &Fixture, p: &mixed::Package) {
    for n in p.nodes() {
        let path = f.root.path().join(n.reference());
        fs::write(&path, n.artifact()).unwrap();
        for a in xattr::list(f.root.path().join("APP/COUNTER")).unwrap() {
            xattr::set(
                &path,
                &a,
                &xattr::get(f.root.path().join("APP/COUNTER"), &a)
                    .unwrap()
                    .unwrap(),
            )
            .unwrap();
        }
        xattr::set(path, object::L400_ID_ATTR, n.object_id().as_bytes()).unwrap();
    }
}
fn retire(states: Vec<mixed::State>) {
    for s in states {
        if s.language() == mixed::Language::Rpg {
            s.into_source::<Provider>().ok().unwrap().dispose().unwrap();
        }
    }
}

#[test]
fn native_rpg_loop_uses_host_work_and_keeps_state_after_budget_failure() {
    let own = OwnBuild::leaf();
    let rt = runtime_for_bundle(&own.bundle);
    let private = tempfile::tempdir().unwrap();
    let image = own.open(&rt, private.path());
    let f = Fixture::new();
    let r = image.registry().unwrap();
    let package = mixed::Package::new(
        "APP/LEAF",
        &[mixed::Member {
            reference: "APP/LEAF",
            object_id: "rpg-image-leaf-id",
            registry: &r,
        }],
    )
    .unwrap();
    publish(&f, &package);
    let b = Binder::new(1, 4, vec![r]).unwrap();
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let lock = RwLock::new(());
    let graph = package.link(&b, &o, &j, &lock).unwrap();
    let d = descriptor(false);
    let mut out = [165; 256];
    assert!(
        graph
            .invoke(
                &d.exports[3],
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
    let count = call(&graph, &d.exports[2], &[])
        .result
        .unwrap()
        .parse::<i16>()
        .unwrap();
    assert!(count > 0 && count < 25);
    retire(b.close(&o, &j).unwrap());
    image.close().unwrap();
}

#[test]
fn late_rpg_image_revoke_or_replacement_withholds_private_reply_without_reentry() {
    struct Driver {
        path: PathBuf,
        profile: String,
        replace: bool,
        accepted: Option<String>,
    }
    fn enter(
        s: &mut Driver,
        args: &mut Arguments<'_>,
        ctx: &mut imports::Context<'_, '_, mixed::State>,
    ) -> Result<Option<String>, String> {
        ctx.work(1)?;
        let values = (0..5)
            .map(|i| args.get(i).map(str::to_owned))
            .collect::<Result<Vec<_>, _>>()?;
        let input = values.iter().map(String::as_str).collect::<Vec<_>>();
        let mut reply = None;
        ctx.invoke("RUN", &input, |r| reply = Some(r))?;
        let reply = reply.ok_or("Missing native RPG acceptance")?;
        s.accepted = reply.result.clone();
        for (i, v) in reply.values {
            args.set(i as usize, v)?;
        }
        if s.replace {
            xattr::set(&s.path, object::L400_ID_ATTR, b"replacement-rpg-image")
                .map_err(|_| "Own fixture replacement")?;
            return Err("private-rpg-image-driver-failure".into());
        }
        crate::auth::set_object_authorities(
            &s.path,
            &[
                (s.profile.clone(), L400Authority::Exclude),
                ("*PUBLIC".into(), L400Authority::Exclude),
            ]
            .into(),
        )
        .map_err(|_| "Own fixture revoke")?;
        Ok(reply.result)
    }
    for replace in [false, true] {
        let s = Setup::new();
        let path = s.fixture.root.path().join("APP/LEAF");
        let user = s.fixture.owner(0).identity.profile.clone();
        let mut export = descriptor(true).exports[0].clone();
        export.name = "DRIVE".into();
        export.native_symbol = "own_rpg_image_driver".into();
        let import = imports::Import {
            alias: "RUN".into(),
            service: "APP/ROOT".into(),
            object_id: "rpg-image-root-id".into(),
            artifact_sha256: crate::spool::digest(&s.root.artifact().unwrap()),
            export: descriptor(true).exports[0].clone(),
        };
        let driver = mixed::rust_registry(
            imports::descriptor(
                "RPGIMAGEDRIVER".into(),
                "own-late-rpg-acceptance1".into(),
                vec![export.clone()],
            ),
            profile(vec![import]),
            b"own reviewed late RPG driver".to_vec(),
            vec![mixed::RustExport {
                contract: export.clone(),
                entry: enter,
            }],
            move || {
                Ok(Driver {
                    path: path.clone(),
                    profile: user.clone(),
                    replace,
                    accepted: None,
                })
            },
        )
        .unwrap();
        let package = mixed::Package::new(
            "APP/DRIVER",
            &[
                mixed::Member {
                    reference: "APP/DRIVER",
                    object_id: "rpg-image-driver-id",
                    registry: &driver,
                },
                mixed::Member {
                    reference: "APP/ROOT",
                    object_id: "rpg-image-root-id",
                    registry: &s.root.registry().unwrap(),
                },
                mixed::Member {
                    reference: "APP/LEAF",
                    object_id: "rpg-image-leaf-id",
                    registry: &s.leaf.registry().unwrap(),
                },
            ],
        )
        .unwrap();
        publish(&s.fixture, &package);
        let b = Binder::new(
            1,
            8,
            vec![
                driver,
                s.root.registry().unwrap(),
                s.leaf.registry().unwrap(),
            ],
        )
        .unwrap();
        let o = s.fixture.owner(0);
        let j = b.open(&o).unwrap();
        let lock = RwLock::new(());
        let graph = package.link(&b, &o, &j, &lock).unwrap();
        let mut out = [165; 2048];
        let e = graph
            .invoke(&export, &input("0"), limits(), &mut out)
            .unwrap_err();
        assert!(!e.to_string().contains("private-rpg-image-driver-failure"));
        assert!(out.iter().all(|b| *b == 165));
        for state in b.close(&o, &j).unwrap() {
            if state.language() == mixed::Language::Rust {
                let d = state.into_source::<Driver>().ok().unwrap();
                assert_eq!(d.accepted.as_deref(), Some("9007199254740992.05"));
            } else {
                state
                    .into_source::<Provider>()
                    .ok()
                    .unwrap()
                    .dispose()
                    .unwrap();
            }
        }
        s.close();
    }
}
fn limits() -> imports::Limits {
    imports::Limits {
        work: 200,
        calls: 20,
        depth: 8,
    }
}
fn input(policy: &str) -> [&str; 5] {
    ["0.01", "before  ", "0", "*OFF", policy]
}
fn call(g: &imports::Graph<'_, mixed::State>, e: &Export, input: &[&str]) -> Reply {
    let mut out = [165; 2048];
    let n = g.invoke(e, input, limits(), &mut out).unwrap();
    assert!(out[n..].iter().all(|b| *b == 165));
    serde_json::from_slice(&out[..n]).unwrap()
}
#[test]
fn native_rpg_bundle_codec_and_contract_tables_are_explicit_and_bounded() {
    let own = OwnBuild::leaf();
    let bytes = own.bundle.bytes().unwrap();
    let b = build::Bundle::decode(&bytes).unwrap();
    assert_eq!(b.bytes().unwrap(), bytes);
    assert_eq!(b.receipt(), own.bundle.receipt());
    assert!(crate::compiler::service::Package::decode(b.package().bytes()).is_err());
    assert!(crate::compiler::service::borrowed::Package::decode(b.package().bytes()).is_err());
    assert!(
        crate::compiler::service::borrowed::cobol::Package::decode(b.package().bytes()).is_err()
    );
    for n in [0, 9, bytes.len() - 1] {
        assert!(build::Bundle::decode(&bytes[..n]).is_err());
    }
    let mut b = bytes.clone();
    b.push(0);
    assert!(build::Bundle::decode(&b).is_err());
    let mut b = bytes;
    *b.last_mut().unwrap() ^= 1;
    assert!(build::Bundle::decode(&b).is_err());
}
#[test]
fn two_native_rpg_images_execute_exact_imports_const_reference_and_private_state() {
    let s = Setup::new();
    s._leaf.evidence("leaf", &s.runtime);
    s._root.evidence("root", &s.runtime);
    assert!(s.root.process_resident());
    let b = s.binder(2);
    let o = s.fixture.owner(0);
    let j = b.open(&o).unwrap();
    let lock = RwLock::new(());
    let g = s.package.link(&b, &o, &j, &lock).unwrap();
    let d = descriptor(true);
    for total in ["9007199254740992.05", "9007199254740992.07"] {
        let r = call(&g, &d.exports[0], &input("0"));
        assert_eq!(r.result.as_deref(), Some(total));
        assert_eq!(
            r.values,
            vec![(1, "POSTED  ".into()), (2, "8".into()), (3, "*OFF".into())]
        );
    }
    assert_eq!(call(&g, &d.exports[1], &[]).result.as_deref(), Some("4"));
    assert_eq!(call(&g, &d.exports[2], &[]).result.as_deref(), Some("2"));
    let other = s.fixture.owner(1);
    let oj = b.open(&other).unwrap();
    let og = s.package.link(&b, &other, &oj, &lock).unwrap();
    let mut out = [165; 2048];
    let n = og
        .invoke(
            &d.exports[0],
            &input("0"),
            imports::Limits {
                work: 200,
                calls: 3,
                depth: 6,
            },
            &mut out,
        )
        .unwrap();
    let r: Reply = serde_json::from_slice(&out[..n]).unwrap();
    assert_eq!(r.result.as_deref(), Some("9007199254740992.05"));
    let first = b.close(&o, &j).unwrap();
    let second = b.close(&other, &oj).unwrap();
    assert!(matches!(s.root.close(), Err(Error::Busy)));
    assert_eq!(s.root.status().unwrap().phase, Phase::Draining);
    retire(first);
    retire(second);
    s.close();
    assert_eq!(s.root.status().unwrap().phase, Phase::Closed);
    assert!(s.root.close().is_err());
}
#[test]
fn native_rpg_shared_work_depth_calls_errors_and_capacity_preserve_prior_effects() {
    for (l, policy, capacity, effects) in [
        (
            imports::Limits {
                work: 200,
                calls: 2,
                depth: 8,
            },
            "0",
            2048,
            "1",
        ),
        (
            imports::Limits {
                work: 200,
                calls: 20,
                depth: 5,
            },
            "0",
            2048,
            "1",
        ),
        (
            imports::Limits {
                work: 20,
                calls: 20,
                depth: 8,
            },
            "0",
            2048,
            "1",
        ),
        (limits(), "1", 2048, "1"),
        (limits(), "0", 1, "2"),
    ] {
        let s = Setup::new();
        let b = s.binder(1);
        let o = s.fixture.owner(0);
        let j = b.open(&o).unwrap();
        let lock = RwLock::new(());
        let g = s.package.link(&b, &o, &j, &lock).unwrap();
        let mut out = vec![165; capacity];
        assert!(
            g.invoke(&descriptor(true).exports[0], &input(policy), l, &mut out)
                .is_err()
        );
        assert!(out.iter().all(|b| *b == 165));
        let leaf = imports::Graph::link(&b, &o, &j, &lock, "APP/LEAF", &descriptor(false)).unwrap();
        assert_eq!(
            call(&leaf, &descriptor(false).exports[2], &[])
                .result
                .as_deref(),
            Some(effects)
        );
        assert_eq!(s.root.status().unwrap().active, 0);
        assert_eq!(s.leaf.status().unwrap().active, 0);
        retire(b.close(&o, &j).unwrap());
        s.close();
    }
}
#[test]
fn incompatible_source_prototypes_missing_aliases_and_wrong_frontend_fail_construction() {
    let private = tempfile::tempdir().unwrap();
    let p = private.path();
    let mut plan = build::Plan {
        descriptor: descriptor(true),
        profile: profile(vec![]),
    };
    fs::write(p.join("source.rpgle"), source(true)).unwrap();
    fs::write(p.join("plan.json"), serde_json::to_vec(&plan).unwrap()).unwrap();
    fs::create_dir(p.join("compile")).unwrap();
    let (rustc, frontend, sha) = tools();
    let tools = RpgImageTools {
        rustc: &rustc,
        frontend: &frontend,
        dependencies: frontend.parent().unwrap(),
        frontend_sha256: &sha,
    };
    assert!(
        build::compile_rpg(
            &p.join("source.rpgle"),
            &p.join("plan.json"),
            &p.join("compile"),
            &tools
        )
        .is_err()
    );
    assert_eq!(fs::read_dir(p.join("compile")).unwrap().count(), 0);
    plan.descriptor = descriptor(false);
    fs::write(p.join("source.rpgle"), source(false)).unwrap();
    fs::write(p.join("plan.json"), serde_json::to_vec(&plan).unwrap()).unwrap();
    let wrong = RpgImageTools {
        frontend_sha256: &"0".repeat(64),
        ..tools
    };
    assert!(
        build::compile_rpg(
            &p.join("source.rpgle"),
            &p.join("plan.json"),
            &p.join("compile"),
            &wrong
        )
        .is_err()
    );
}
#[test]
fn native_rpg_runtime_approval_receipt_and_authority_are_checked_before_effects() {
    let own = OwnBuild::leaf();
    let rt = runtime_for_bundle(&own.bundle);
    let private = tempfile::tempdir().unwrap();
    let mut receipt = own.bundle.receipt().clone();
    receipt.manifest.plan.state_bytes = 16;
    // SAFETY: own output with deliberately mismatched assertion, rejected pre-map.
    let bad = unsafe { Approval::reviewed_project_build(receipt) };
    assert!(bad.is_err());
    assert_eq!(fs::read_dir(private.path()).unwrap().count(), 0);
    let modules = runtime::capture_closure(&["libc.so.6"]).unwrap();
    let incomplete = unsafe { runtime::Approval::reviewed_resident_modules(modules) }.unwrap();
    assert!(Image::open(&own.approval(), &incomplete, &own.bundle, private.path()).is_err());
    let image = own.open(&rt, private.path());
    let f = Fixture::new();
    let r = image.registry().unwrap();
    let package = mixed::Package::new(
        "APP/LEAF",
        &[mixed::Member {
            reference: "APP/LEAF",
            object_id: "rpg-image-leaf-id",
            registry: &r,
        }],
    )
    .unwrap();
    publish(&f, &package);
    let b = Binder::new(1, 4, vec![r]).unwrap();
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let lock = RwLock::new(());
    f.rights("APP/LEAF", L400Authority::Exclude);
    assert!(package.link(&b, &o, &j, &lock).is_err());
    assert_eq!(image.status().unwrap().instances, 0);
    assert!(b.close(&o, &j).unwrap().is_empty());
    image.close().unwrap();
}

#[cfg(feature = "native-service-borrowed-rust-image-tests")]
mod rust_cases;
