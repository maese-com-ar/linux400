//! Own compiler-produced IS INITIAL images and existing runtime in private roots.
use super::*;
use crate::{
    auth::L400Authority,
    compiler::service::{CobolBindings, CobolExport},
    object,
    service::activation::tests::Fixture,
};
use std::{fs, io, path::PathBuf, sync::RwLock};
unsafe extern "C" {
    fn cob_is_initialized() -> i32;
    fn cob_init(argc: i32, argv: *mut *mut std::ffi::c_char);
    fn cob_tidy() -> i32;
}
fn scope() -> language::Runtime {
    // SAFETY: existing linked libcob, one owning test thread, explicit lifecycle.
    unsafe {
        language::Runtime::initialize(language::RuntimeOps {
            initialized: cob_is_initialized,
            init: cob_init,
            tidy: cob_tidy,
        })
    }
    .unwrap()
}
fn reviewed_runtime() -> runtime::Approval {
    let modules = runtime::capture_closure(&[
        "libc.so.6",
        "libcob.so.4",
        "libgcc_s.so.1",
        "ld-linux-x86-64.so.2",
        "libm.so.6",
    ])
    .unwrap();
    for m in &modules {
        assert!(
            m.path.starts_with("/usr/lib")
                || m.path
                    .starts_with("/workspace/.linux400-env/sysroot/usr/lib")
        );
    }
    // SAFETY: exact existing already resident modules, review as for old loader.
    unsafe {
        runtime::Approval::reviewed_resident_modules(modules)
            .unwrap()
            .with_reviewed_cobol_host()
    }
}
fn field(name: &str, width: u32, scale: u32, row: usize) -> String {
    let mut b = vec![b' '; 44];
    b[5] = b'A';
    b[18..18 + name.len()].copy_from_slice(name.as_bytes());
    b[29..34].copy_from_slice(format!("{width:>5}").as_bytes());
    b[34] = b'S';
    b[35..37].copy_from_slice(format!("{scale:>2}").as_bytes());
    b[37] = b'O';
    b[38..41].copy_from_slice(format!("{row:>3}").as_bytes());
    b[41..44].copy_from_slice(b"  1");
    String::from_utf8(b).unwrap() + "\n"
}
fn post() -> Export {
    Export {
        name: "POST".into(),
        native_symbol: "borrowed_cob_post_v1".into(),
        semantic_version: 1,
        context: imports::CONTEXT.into(),
        parameters: vec![
            Parameter {
                name: "DELTA".into(),
                mode: Mode::Value,
                scalar: Scalar::Decimal {
                    precision: 31,
                    scale: 2,
                },
            },
            Parameter {
                name: "NOTE".into(),
                mode: Mode::CopyInOut,
                scalar: Scalar::Character { length: 8 },
            },
            Parameter {
                name: "COUNT".into(),
                mode: Mode::CopyOut,
                scalar: Scalar::Int16,
            },
            Parameter {
                name: "LOCAL".into(),
                mode: Mode::CopyOut,
                scalar: Scalar::Int16,
            },
        ],
        result: Some(Scalar::Decimal {
            precision: 31,
            scale: 2,
        }),
    }
}
fn root() -> Export {
    Export {
        name: "RUN".into(),
        native_symbol: "borrowed_cob_root_v1".into(),
        ..post()
    }
}
fn read() -> Export {
    Export {
        name: "READ".into(),
        native_symbol: "borrowed_cob_read_v1".into(),
        parameters: vec![],
        ..post()
    }
}
fn profile(imports: Vec<imports::Import>) -> imports::Profile {
    imports::Profile {
        profile_version: 1,
        context: imports::CONTEXT.into(),
        imports,
    }
}
fn plan(is_root: bool, profile: imports::Profile) -> build::CobolPlan {
    build::CobolPlan {
        descriptor: imports::descriptor(
            if is_root {
                "COBIMAGEROOT"
            } else {
                "COBIMAGELEAF"
            }
            .into(),
            "own-borrowed-cobol-images1".into(),
            vec![if is_root { root() } else { post() }, read()],
        ),
        profile,
        bindings: CobolBindings {
            state_source: "     A          R STATE\n".to_owned()
                + &field("COUNT", 5, 0, 1)
                + &field("TOTAL", 31, 2, 2),
            state_format: "STATE".into(),
            state_prefix: "SSTATE".into(),
            initial: [
                ("COUNT".into(), "0".into()),
                ("TOTAL".into(), "9007199254740992.03".into()),
            ]
            .into(),
            exports: vec![
                CobolExport {
                    name: if is_root { "RUN" } else { "POST" }.into(),
                    prefix: if is_root { "BRUN" } else { "BPST" }.into(),
                    module: if is_root { "BORROWROOT" } else { "BORROWPOST" }.into(),
                },
                CobolExport {
                    name: "READ".into(),
                    prefix: "BRD".into(),
                    module: if is_root { "COBROOTRD" } else { "COBLEAFRD" }.into(),
                },
            ],
        },
        imports: if is_root {
            vec![build::ImportBinding {
                alias: "POST".into(),
                prefix: "IPST".into(),
            }]
        } else {
            vec![]
        },
    }
}
struct OwnBuild {
    _files: tempfile::TempDir,
    bundle: build::Bundle,
}
impl OwnBuild {
    fn try_new(p: build::CobolPlan, is_root: bool) -> io::Result<Self> {
        let files = tempfile::tempdir()?;
        let dir = files.path();
        let body = if is_root {
            include_str!("../../../cobol/borrowed/fixture/root.cob")
        } else {
            include_str!("../../../cobol/borrowed/fixture/post.cob")
        };
        let read = include_str!("../../../cobol/borrowed/fixture/read.cob").replace(
            "BORROWREAD",
            if is_root { "COBROOTRD" } else { "COBLEAFRD" },
        );
        fs::write(dir.join("source.cob"), format!("{body}\n{read}"))?;
        fs::write(dir.join("plan.json"), serde_json::to_vec(&p)?)?;
        fs::create_dir(dir.join("compile"))?;
        fs::create_dir(dir.join("link"))?;
        let bytes = build::compile(
            &dir.join("source.cob"),
            &dir.join("plan.json"),
            &dir.join("compile"),
            &PathBuf::from(std::env::var_os("COBC").unwrap()),
            &[],
        )?;
        let built = build::build(&bytes, &dir.join("link"))?;
        let bundle = build::Bundle::new(&bytes, built)?;
        Ok(Self {
            _files: files,
            bundle,
        })
    }
    fn leaf() -> Self {
        Self::try_new(plan(false, profile(vec![])), false).unwrap()
    }
    fn approval(&self) -> Approval {
        // SAFETY: exact own source reused above, generated ABI2 shims/copybooks,
        // actual private compiler/linker output reviewed, never client data.
        unsafe { Approval::reviewed_project_build(self.bundle.receipt().clone()) }.unwrap()
    }
    fn open(&self, rt: &runtime::Approval, scope: &language::Runtime, path: &Path) -> Image {
        Image::open(&self.approval(), rt, scope, &self.bundle, path).unwrap()
    }
    fn evidence(&self, name: &str, rt: &runtime::Approval) {
        if let Some(dir) = std::env::var_os("L400_NATIVE_EVIDENCE_DIR") {
            fs::write(Path::new(&dir).join(format!("borrowed-cobol-{name}.json")),serde_json::to_vec_pretty(&serde_json::json!({"receipt":self.bundle.receipt(),"bundle_sha256":crate::spool::digest(&self.bundle.bytes().unwrap()),"package_bytes":self.bundle.package().bytes().len(),"module_bytes":self.bundle.package().module().len(),"image_bytes":self.bundle.image().len(),"runtime_sha256":rt.digest().unwrap(),"reviewed_resident_modules":rt.modules(),"own_source_only":true,"process_resident":true})).unwrap()).unwrap();
        }
    }
}
struct Setup {
    _leaf: OwnBuild,
    _root: OwnBuild,
    private: tempfile::TempDir,
    leaf: Image,
    root: Image,
    fixture: Fixture,
    package: mixed::Package,
}
impl Setup {
    fn new(rt: &runtime::Approval, scope: &language::Runtime) -> Self {
        let private = tempfile::tempdir().unwrap();
        let l = OwnBuild::leaf();
        let leaf = l.open(rt, scope, private.path());
        let import = imports::Import {
            alias: "POST".into(),
            service: "APP/LEAF".into(),
            object_id: "cob-image-leaf-id".into(),
            artifact_sha256: crate::spool::digest(&leaf.artifact().unwrap()),
            export: post(),
        };
        let r = OwnBuild::try_new(plan(true, profile(vec![import])), true).unwrap();
        let root = r.open(rt, scope, private.path());
        let package = mixed::Package::new(
            "APP/ROOT",
            &[
                mixed::Member {
                    reference: "APP/ROOT",
                    object_id: "cob-image-root-id",
                    registry: &root.registry().unwrap(),
                },
                mixed::Member {
                    reference: "APP/LEAF",
                    object_id: "cob-image-leaf-id",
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
fn retire(states: Vec<mixed::State>) -> Vec<String> {
    let mut counts = vec![];
    for s in states {
        if s.language() == mixed::Language::Cobol {
            let p = s.into_source::<Provider>().ok().unwrap();
            counts.push(p.state().unwrap()["COUNT"].clone());
            p.dispose().unwrap();
        }
    }
    counts.sort();
    counts
}
fn limits() -> imports::Limits {
    imports::Limits {
        work: 100,
        calls: 20,
        depth: 8,
    }
}
fn call(g: &imports::Graph<'_, mixed::State>, e: &Export, input: &[&str]) -> Reply {
    let mut out = [165; 2048];
    let n = g.invoke(e, input, limits(), &mut out).unwrap();
    assert!(out[n..].iter().all(|b| *b == 165));
    serde_json::from_slice(&out[..n]).unwrap()
}
#[test]
fn construction_and_bundle_roundtrip_need_no_host_runtime_and_reject_other_profiles() {
    assert_eq!(unsafe { cob_is_initialized() }, 0);
    let own = OwnBuild::leaf();
    assert_eq!(unsafe { cob_is_initialized() }, 0);
    let bytes = own.bundle.bytes().unwrap();
    let b = build::Bundle::decode(&bytes).unwrap();
    assert_eq!(b.bytes().unwrap(), bytes);
    assert_eq!(b.receipt(), own.bundle.receipt());
    validate_image(b.image(), &b.receipt().manifest).unwrap();
    assert!(crate::compiler::service::borrowed::Package::decode(b.package().bytes()).is_err());
    assert!(crate::compiler::service::Package::decode(b.package().bytes()).is_err());
    assert!(crate::compiler::service::borrowed::Bundle::decode(&bytes).is_err());
}
#[test]
fn bundle_integrity_runtime_requirements_and_plan_tables_fail_explicitly() {
    let own = OwnBuild::leaf();
    let bytes = own.bundle.bytes().unwrap();
    for n in [0, 8, bytes.len() - 1] {
        assert!(build::Bundle::decode(&bytes[..n]).is_err());
    }
    let mut b = bytes.clone();
    b.push(0);
    assert!(build::Bundle::decode(&b).is_err());
    let mut b = bytes.clone();
    *b.last_mut().unwrap() ^= 1;
    assert!(build::Bundle::decode(&b).is_err());
    let mut m = own.bundle.receipt().manifest.clone();
    m.requirements.imports.push("wrong_symbol".into());
    m.requirements.imports.sort();
    assert!(validate_image(own.bundle.image(), &m).is_err());
    let mut p = plan(false, profile(vec![]));
    p.bindings.exports[1].prefix = p.bindings.exports[0].prefix.clone();
    assert!(p.state().is_err());
    let mut p = plan(false, profile(vec![]));
    p.bindings.exports[1].module = p.bindings.exports[0].module.clone();
    assert!(p.state().is_err());
    let mut p = plan(false, profile(vec![]));
    p.descriptor.exports[0].context = "none".into();
    assert!(p.state().is_err());
}
#[test]
fn native_cobol_images_execute_imports_exact_decimal_private_records_and_local_reset() {
    let mut scope = scope();
    let rt = reviewed_runtime();
    let s = Setup::new(&rt, &scope);
    s._root.evidence("root", &rt);
    s._leaf.evidence("leaf", &rt);
    assert!(s.root.process_resident() && s.leaf.process_resident());
    let b = s.binder(2);
    let o = s.fixture.owner(0);
    let j = b.open(&o).unwrap();
    let lock = RwLock::new(());
    let g = s.package.link(&b, &o, &j, &lock).unwrap();
    for (total, count) in [("9007199254740992.05", "2"), ("9007199254740992.07", "4")] {
        let r = call(&g, &root(), &["0.01", "first   "]);
        assert_eq!(r.result.as_deref(), Some(total));
        assert_eq!(
            r.values,
            vec![(1, "FIRST   ".into()), (2, count.into()), (3, "1".into())]
        );
    }
    let other = s.fixture.owner(1);
    let oj = b.open(&other).unwrap();
    let og = s.package.link(&b, &other, &oj, &lock).unwrap();
    let mut out = [165; 2048];
    let n = og
        .invoke(
            &root(),
            &["0.01", "other   "],
            imports::Limits {
                work: 11,
                calls: 3,
                depth: 5,
            },
            &mut out,
        )
        .unwrap();
    let r: Reply = serde_json::from_slice(&out[..n]).unwrap();
    assert_eq!(r.result.as_deref(), Some("9007199254740992.05"));
    let first = b.close(&o, &j).unwrap();
    let second = b.close(&other, &oj).unwrap();
    assert!(matches!(s.root.close(), Err(Error::Busy)));
    assert!(matches!(scope.close(), Err(Error::Busy)));
    assert_eq!(retire(first), vec!["2", "4"]);
    assert_eq!(retire(second), vec!["1", "2"]);
    s.close();
    scope.close().unwrap();
    assert_eq!(unsafe { cob_is_initialized() }, 0);
}
#[test]
fn native_cobol_budget_and_errors_preserve_effects_without_frame_or_output_copy() {
    for (note, l, total, counts, capacity) in [
        (
            "first   ",
            imports::Limits {
                work: 7,
                calls: 20,
                depth: 8,
            },
            "9007199254740992.04",
            vec!["1", "1"],
            2048,
        ),
        (
            "first   ",
            imports::Limits {
                work: 100,
                calls: 2,
                depth: 8,
            },
            "9007199254740992.04",
            vec!["1", "1"],
            2048,
        ),
        (
            "first   ",
            imports::Limits {
                work: 100,
                calls: 20,
                depth: 4,
            },
            "9007199254740992.03",
            vec!["0", "1"],
            2048,
        ),
        (
            "fail    ",
            limits(),
            "9007199254740992.04",
            vec!["1", "1"],
            2048,
        ),
        (
            "badval  ",
            limits(),
            "9007199254740992.04",
            vec!["1", "1"],
            2048,
        ),
        (
            "badframe",
            limits(),
            "9007199254740992.03",
            vec!["0", "1"],
            2048,
        ),
        (
            "catch   ",
            limits(),
            "9007199254740992.03",
            vec!["0", "1"],
            2048,
        ),
        (
            "catchwrk",
            limits(),
            "9007199254740992.03",
            vec!["0", "1"],
            2048,
        ),
        (
            "first   ",
            limits(),
            "9007199254740992.05",
            vec!["1", "2"],
            1,
        ),
    ] {
        let mut scope = scope();
        let rt = reviewed_runtime();
        let s = Setup::new(&rt, &scope);
        let b = s.binder(1);
        let o = s.fixture.owner(0);
        let j = b.open(&o).unwrap();
        let lock = RwLock::new(());
        let g = s.package.link(&b, &o, &j, &lock).unwrap();
        let mut out = vec![165; capacity];
        let error = g.invoke(&root(), &["0.01", note], l, &mut out).unwrap_err();
        assert!(
            !error.to_string().contains("status 8"),
            "COBOL frame partially changed"
        );
        assert!(out.iter().all(|b| *b == 165));
        let leaf = imports::Graph::link(
            &b,
            &o,
            &j,
            &lock,
            "APP/LEAF",
            &plan(false, profile(vec![])).descriptor,
        )
        .unwrap();
        assert_eq!(call(&leaf, &read(), &[]).result.as_deref(), Some(total));
        assert_eq!(retire(b.close(&o, &j).unwrap()), counts);
        s.close();
        scope.close().unwrap();
    }
}
#[test]
fn runtime_generation_and_mismatched_approval_are_checked_before_mapping() {
    let own = OwnBuild::leaf();
    let private = tempfile::tempdir().unwrap();
    let mut s = scope();
    let rt = reviewed_runtime();
    let mut receipt = own.bundle.receipt().clone();
    receipt.manifest.plan.state_bytes += 1;
    // SAFETY: assertion of our build deliberately mismatched, rejection pre-map.
    let bad = unsafe { Approval::reviewed_project_build(receipt) }.unwrap();
    assert!(Image::open(&bad, &rt, &s, &own.bundle, private.path()).is_err());
    assert_eq!(fs::read_dir(private.path()).unwrap().count(), 0);
    let modules = runtime::capture_closure(&["libc.so.6"]).unwrap();
    // SAFETY: reviewed subset of existing resident modules; deliberately lacks
    // the required libcob host association. Rejected without runtime discovery.
    let incomplete = unsafe { runtime::Approval::reviewed_resident_modules(modules) }.unwrap();
    assert!(
        Image::open(
            &own.approval(),
            &incomplete,
            &s,
            &own.bundle,
            private.path()
        )
        .is_err()
    );
    assert_eq!(fs::read_dir(private.path()).unwrap().count(), 0);
    let image = own.open(&rt, &s, private.path());
    let artifact = image.artifact().unwrap();
    image.close().unwrap();
    s.close().unwrap();
    let mut s = scope();
    let next = own.open(&rt, &s, private.path());
    assert_ne!(next.artifact().unwrap(), artifact);
    next.close().unwrap();
    s.close().unwrap();
}

#[test]
fn active_native_module_guard_rejects_nested_entry_and_releases_image_leases() {
    let mut scope = scope();
    let rt = reviewed_runtime();
    let s = Setup::new(&rt, &scope);
    let b = s.binder(1);
    let o = s.fixture.owner(0);
    let j = b.open(&o).unwrap();
    let lock = RwLock::new(());
    let graph = s.package.link(&b, &o, &j, &lock).unwrap();
    let mut out = [165; 2048];
    assert!(
        scope
            .run("BORROWPOST", || graph.invoke(
                &root(),
                &["0.01", "first   "],
                limits(),
                &mut out
            ))
            .unwrap()
            .is_err()
    );
    assert!(out.iter().all(|b| *b == 165));
    assert_eq!(s.root.status().unwrap().active, 0);
    assert_eq!(s.leaf.status().unwrap().active, 0);
    scope.run("BORROWROOT", || ()).unwrap();
    scope.run("BORROWPOST", || ()).unwrap();
    assert_eq!(retire(b.close(&o, &j).unwrap()), vec!["0", "1"]);
    s.close();
    scope.close().unwrap();
}

#[test]
fn late_revoke_or_replace_of_cobol_image_withholds_results_and_retains_effects() {
    struct Driver {
        path: std::path::PathBuf,
        profile: String,
        replace: bool,
    }
    fn enter(
        state: &mut Driver,
        args: &mut Arguments<'_>,
        ctx: &mut imports::Context<'_, '_, mixed::State>,
    ) -> Result<Option<String>, String> {
        ctx.work(1)?;
        let values = [args.get(0)?.to_owned(), args.get(1)?.to_owned()];
        let mut reply = None;
        ctx.invoke("RUN", &[&values[0], &values[1]], |r| reply = Some(r))?;
        let reply = reply.ok_or("Missing own COBOL image reply")?;
        for (i, v) in reply.values {
            args.set(i as usize, v)?;
        }
        if state.replace {
            xattr::set(
                &state.path,
                object::L400_ID_ATTR,
                b"replacement-cobol-image",
            )
            .map_err(|_| "Own fixture replacement")?;
            return Err("private-native-cobol-driver-failure".into());
        }
        crate::auth::set_object_authorities(
            &state.path,
            &[
                (state.profile.clone(), L400Authority::Exclude),
                ("*PUBLIC".into(), L400Authority::Exclude),
            ]
            .into(),
        )
        .map_err(|_| "Own fixture revoke")?;
        Ok(reply.result)
    }
    for replace in [false, true] {
        let mut scope = scope();
        let rt = reviewed_runtime();
        let s = Setup::new(&rt, &scope);
        let path = s.fixture.root.path().join("APP/LEAF");
        let user = s.fixture.owner(0).identity.profile.clone();
        let export = Export {
            name: "DRIVE".into(),
            native_symbol: "own_cobol_image_driver".into(),
            ..root()
        };
        let import = imports::Import {
            alias: "RUN".into(),
            service: "APP/ROOT".into(),
            object_id: "cob-image-root-id".into(),
            artifact_sha256: crate::spool::digest(&s.root.artifact().unwrap()),
            export: root(),
        };
        let driver = mixed::rust_registry(
            imports::descriptor(
                "COBIMAGEDRIVER".into(),
                "own-late-cobol-acceptance1".into(),
                vec![export.clone()],
            ),
            profile(vec![import]),
            b"own reviewed Rust late-acceptance driver".to_vec(),
            vec![mixed::RustExport {
                contract: export.clone(),
                entry: enter,
            }],
            move || {
                Ok(Driver {
                    path: path.clone(),
                    profile: user.clone(),
                    replace,
                })
            },
        )
        .unwrap();
        let package = mixed::Package::new(
            "APP/DRIVER",
            &[
                mixed::Member {
                    reference: "APP/DRIVER",
                    object_id: "cob-image-driver-id",
                    registry: &driver,
                },
                mixed::Member {
                    reference: "APP/ROOT",
                    object_id: "cob-image-root-id",
                    registry: &s.root.registry().unwrap(),
                },
                mixed::Member {
                    reference: "APP/LEAF",
                    object_id: "cob-image-leaf-id",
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
            .invoke(&export, &["0.01", "first   "], limits(), &mut out)
            .unwrap_err();
        assert!(
            !e.to_string()
                .contains("private-native-cobol-driver-failure")
        );
        assert!(out.iter().all(|b| *b == 165));
        assert_eq!(retire(b.close(&o, &j).unwrap()), vec!["1", "2"]);
        s.close();
        scope.close().unwrap();
    }
}
#[test]
fn native_cobol_authority_and_root_identity_reject_before_state_construction() {
    let mut scope = scope();
    let rt = reviewed_runtime();
    let s = Setup::new(&rt, &scope);
    let b = s.binder(1);
    let o = s.fixture.owner(0);
    let j = b.open(&o).unwrap();
    let lock = RwLock::new(());
    s.fixture.rights("APP/LEAF", L400Authority::Exclude);
    assert!(s.package.link(&b, &o, &j, &lock).is_err());
    assert_eq!(s.root.status().unwrap().instances, 0);
    s.fixture.rights("APP/LEAF", L400Authority::Use);
    xattr::set(
        s.fixture.root.path().join("APP/ROOT"),
        object::L400_ID_ATTR,
        b"different-id",
    )
    .unwrap();
    assert!(s.package.link(&b, &o, &j, &lock).is_err());
    assert_eq!(s.leaf.status().unwrap().instances, 0);
    assert!(b.close(&o, &j).unwrap().is_empty());
    s.close();
    scope.close().unwrap();
}
#[test]
#[ignore = "Run alone: deliberately corrupt own native record quarantines image and retains runtime lease until process exit"]
fn corrupt_native_record_quarantines_without_disposal_replay_or_implicit_tidy() {
    let mut scope = scope();
    let rt = reviewed_runtime();
    let s = Setup::new(&rt, &scope);
    let b = s.binder(1);
    let o = s.fixture.owner(0);
    let j = b.open(&o).unwrap();
    let lock = RwLock::new(());
    let g = s.package.link(&b, &o, &j, &lock).unwrap();
    let mut out = [165; 2048];
    assert!(
        g.invoke(&root(), &["0.01", "corrupt "], limits(), &mut out)
            .is_err()
    );
    assert!(out.iter().all(|b| *b == 165));
    assert_eq!(s.leaf.status().unwrap().phase, Phase::Quarantined);
    let states = b.close(&o, &j).unwrap();
    for state in states {
        let p = state.into_source::<Provider>().ok().unwrap();
        let quarantined = p.state.image.life.lock().unwrap().phase == Phase::Quarantined;
        if quarantined {
            assert!(p.state().is_err());
            assert!(p.dispose().is_err());
        } else {
            p.dispose().unwrap();
        }
    }
    assert!(matches!(scope.close(), Err(Error::Busy)));
    assert_eq!(unsafe { cob_is_initialized() }, 1);
    assert!(s.leaf.close().is_err());
}
