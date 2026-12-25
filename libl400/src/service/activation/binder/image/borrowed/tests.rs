//! Reviewed project C files only; no installed runtime or third-party binaries.
use super::*;
use crate::{auth::L400Authority, object, service::activation::tests::Fixture};
use std::{io, sync::RwLock};

fn profile(imports: Vec<imports::Import>) -> imports::Profile {
    imports::Profile {
        profile_version: 1,
        context: imports::CONTEXT.into(),
        imports,
    }
}
fn flow(name: &str, symbol: &str) -> Export {
    Export {
        name: name.into(),
        native_symbol: symbol.into(),
        semantic_version: 1,
        parameters: vec![
            Parameter {
                name: "DELTA".into(),
                mode: Mode::Value,
                scalar: Scalar::Int16,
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
        ],
        result: Some(Scalar::Int16),
        context: imports::CONTEXT.into(),
    }
}
fn counter() -> Export {
    Export {
        parameters: vec![],
        ..flow("COUNT", "own_count_v2")
    }
}
fn descriptor(root: bool) -> Descriptor {
    imports::descriptor(
        if root { "OWNROOT" } else { "OWNLEAF" }.into(),
        "own-borrowed-images1".into(),
        vec![
            if root {
                flow("RUN", "own_run_v2")
            } else {
                flow("POST", "own_post_v2")
            },
            counter(),
        ],
    )
}
struct OwnBuild {
    _files: tempfile::TempDir,
    bundle: build::Bundle,
}
impl OwnBuild {
    fn try_new(
        root: bool,
        profile: imports::Profile,
        prefix: &str,
        suffix: &str,
    ) -> io::Result<Self> {
        let files = tempfile::tempdir()?;
        let p = files.path();
        let d = descriptor(root);
        for (name, data) in [
            (
                "post.h",
                flow("POST", "own_post_v2")
                    .c_borrowed_header("post")
                    .unwrap(),
            ),
            (
                "run.h",
                flow("RUN", "own_run_v2").c_borrowed_header("run").unwrap(),
            ),
            ("counter.h", counter().c_borrowed_header("counter").unwrap()),
        ] {
            fs::write(p.join(name), data)?;
        }
        if let Some(i) = profile.imports.first() {
            fs::write(p.join("target.h"), i.c_borrowed_header("target").unwrap())?;
        }
        fs::write(p.join("common.inc"), include_bytes!("common.inc"))?;
        fs::write(
            p.join("source.c"),
            format!(
                "{prefix}\n{}\n{suffix}",
                if root {
                    include_str!("root.c")
                } else {
                    include_str!("leaf.c")
                }
            ),
        )?;
        fs::write(p.join("descriptor.json"), serde_json::to_vec(&d)?)?;
        fs::write(p.join("profile.json"), profile.bytes().unwrap())?;
        fs::create_dir(p.join("compile"))?;
        fs::create_dir(p.join("link"))?;
        let package = build::compile_c(
            &p.join("source.c"),
            &p.join("descriptor.json"),
            &p.join("profile.json"),
            Plan {
                state_bytes: 8,
                state_alignment: 4,
            },
            &[
                std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("include"),
                p.into(),
            ],
            &p.join("compile"),
        )?;
        let built = build::build(&package, &p.join("link"))?;
        let bundle = build::Bundle::new(&package, built)?;
        Ok(Self {
            _files: files,
            bundle,
        })
    }
    fn leaf() -> Self {
        Self::try_new(false, profile(vec![]), "", "").unwrap()
    }
    fn open(&self, path: &Path) -> Image {
        // SAFETY: exact reviewed own source/includes above, private compilation
        // and linking in this test; never a client/catalog supplied approval.
        let a = unsafe { Approval::reviewed_project_build(self.bundle.receipt().clone()) }.unwrap();
        Image::open(&a, &self.bundle, path).unwrap()
    }
    fn evidence(&self, name: &str) {
        if let Some(dir) = std::env::var_os("L400_NATIVE_EVIDENCE_DIR") {
            let package = self.bundle.package();
            let record = serde_json::json!({"receipt":self.bundle.receipt(),"bundle_sha256":crate::spool::digest(&self.bundle.bytes().unwrap()),"bundle_bytes":self.bundle.bytes().unwrap().len(),"package_bytes":package.bytes().len(),"module_bytes":package.module().len(),"image_bytes":self.bundle.image().len(),"own_source_only":true,"profile":package.profile(),"state_plan":package.plan(),"scope":"Own C ABI2 compile/link/load under private fixture; no installed dispatcher"});
            fs::write(
                Path::new(&dir).join(format!("borrowed-{name}.json")),
                serde_json::to_vec_pretty(&record).unwrap(),
            )
            .unwrap();
        }
    }
}
fn target(image: &Image) -> imports::Import {
    imports::Import {
        alias: "POST".into(),
        service: "APP/LEAF".into(),
        object_id: "native-leaf-id".into(),
        artifact_sha256: crate::spool::digest(&image.artifact().unwrap()),
        export: flow("POST", "own_post_v2"),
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
    fn new() -> Self {
        let private = tempfile::tempdir().unwrap();
        let l = OwnBuild::leaf();
        let leaf = l.open(private.path());
        let r = OwnBuild::try_new(true, profile(vec![target(&leaf)]), "", "").unwrap();
        let root = r.open(private.path());
        let package = mixed::Package::new(
            "APP/ROOT",
            &[
                mixed::Member {
                    reference: "APP/ROOT",
                    object_id: "native-root-id",
                    registry: &root.registry().unwrap(),
                },
                mixed::Member {
                    reference: "APP/LEAF",
                    object_id: "native-leaf-id",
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
fn retire(states: Vec<mixed::State>) {
    for s in states {
        if s.language() == mixed::Language::C {
            s.into_source::<Provider>().ok().unwrap().dispose().unwrap();
        }
    }
}
fn limits() -> imports::Limits {
    imports::Limits {
        work: 100,
        calls: 20,
        depth: 8,
    }
}
fn call(g: &imports::Graph<'_, mixed::State>, e: &Export, args: &[&str]) -> Reply {
    let mut out = [165; 1024];
    let n = g.invoke(e, args, limits(), &mut out).unwrap();
    assert!(out[n..].iter().all(|b| *b == 165));
    serde_json::from_slice(&out[..n]).unwrap()
}
#[test]
fn native_borrowed_bundle_roundtrip_preserves_contract_and_rejects_old_profile() {
    let own = OwnBuild::leaf();
    let bytes = own.bundle.bytes().unwrap();
    let b = build::Bundle::decode(&bytes).unwrap();
    assert_eq!(b.bytes().unwrap(), bytes);
    assert_eq!(b.receipt(), own.bundle.receipt());
    assert_eq!(b.package().descriptor(), &descriptor(false));
    assert_eq!(b.package().profile(), &profile(vec![]));
    assert!(crate::compiler::service::Package::decode(b.package().bytes()).is_err());
    assert!(
        crate::compiler::service::image::Manifest::from_package(
            b.package().bytes(),
            Plan {
                state_bytes: 8,
                state_alignment: 4
            }
        )
        .is_err()
    );
    validate_image(b.image(), &b.receipt().manifest).unwrap();
    // Exact own fixture is reproducible across fresh private build directories.
    assert_eq!(OwnBuild::leaf().bundle.bytes().unwrap(), bytes);
}
#[test]
fn native_borrowed_package_and_bundle_reject_tampering_bounds_schema_and_wrong_approval() {
    let own = OwnBuild::leaf();
    let bytes = own.bundle.bytes().unwrap();
    for n in [0, 8, bytes.len() - 1] {
        assert!(build::Bundle::decode(&bytes[..n]).is_err());
    }
    let mut bad = bytes.clone();
    bad.push(0);
    assert!(build::Bundle::decode(&bad).is_err());
    let mut bad = bytes.clone();
    *bad.last_mut().unwrap() ^= 1;
    assert!(build::Bundle::decode(&bad).is_err());
    let mut pkg = own.bundle.package().bytes().to_vec();
    *pkg.last_mut().unwrap() ^= 1;
    assert!(build::Package::decode(&pkg).is_err());
    let start = b"L400CBIMAGE1".len() + 8;
    let n = u32::from_le_bytes(bytes[start - 8..start - 4].try_into().unwrap()) as usize;
    for change in ["{\"unknown\":1,", "{ "] {
        let h = std::str::from_utf8(&bytes[start..start + n])
            .unwrap()
            .replacen('{', change, 1);
        let mut bad = bytes[..start].to_vec();
        bad[start - 8..start - 4].copy_from_slice(&(h.len() as u32).to_le_bytes());
        bad.extend(h.as_bytes());
        bad.extend(&bytes[start + n..]);
        assert!(build::Bundle::decode(&bad).is_err());
    }
    let private = tempfile::tempdir().unwrap();
    let mut receipt = own.bundle.receipt().clone();
    receipt.manifest.plan.state_bytes = 16;
    // SAFETY: rejecting a mismatched assertion from our known build, before map.
    let a = unsafe { Approval::reviewed_project_build(receipt) }.unwrap();
    assert!(Image::open(&a, &own.bundle, private.path()).is_err());
    assert_eq!(fs::read_dir(private.path()).unwrap().count(), 0);
}
#[test]
fn two_own_loaded_c_abi2_images_execute_fixed_imports_private_states_and_explicit_close() {
    let s = Setup::new();
    s._leaf.evidence("leaf");
    s._root.evidence("root");
    let b = s.binder(2);
    let owner = s.fixture.owner(0);
    let job = b.open(&owner).unwrap();
    let lock = RwLock::new(());
    let graph = s.package.link(&b, &owner, &job, &lock).unwrap();
    for (count, total) in [("2", "4"), ("4", "8")] {
        let r = call(&graph, &flow("RUN", "own_run_v2"), &["2", "before  "]);
        assert_eq!(r.values, vec![(1, "IMAGE   ".into()), (2, count.into())]);
        assert_eq!(r.result.as_deref(), Some(total));
    }
    let root =
        imports::Graph::link(&b, &owner, &job, &lock, "APP/ROOT", &descriptor(true)).unwrap();
    assert_eq!(call(&root, &counter(), &[]).result.as_deref(), Some("2"));
    let mut exact = [165; 1024];
    graph
        .invoke(
            &flow("RUN", "own_run_v2"),
            &["2", "before  "],
            imports::Limits {
                work: 6,
                calls: 3,
                depth: 5,
            },
            &mut exact,
        )
        .unwrap();
    let other = s.fixture.owner(1);
    let other_job = b.open(&other).unwrap();
    let g = s.package.link(&b, &other, &other_job, &lock).unwrap();
    assert_eq!(
        call(&g, &flow("RUN", "own_run_v2"), &["2", "before  "])
            .result
            .as_deref(),
        Some("4")
    );
    assert_eq!(
        s.root.status().unwrap(),
        Status {
            phase: Phase::Ready,
            instances: 2,
            active: 0
        }
    );
    assert_eq!(s.leaf.status().unwrap().instances, 2);
    let first = b.close(&owner, &job).unwrap();
    let second = b.close(&other, &other_job).unwrap();
    assert!(matches!(s.root.close(), Err(Error::Busy)));
    assert_eq!(s.root.status().unwrap().phase, Phase::Draining);
    retire(first);
    retire(second);
    s.close();
    assert_eq!(s.root.status().unwrap().phase, Phase::Closed);
    assert!(s.root.close().is_err());
    let next = b.open(&owner).unwrap();
    assert!(s.package.link(&b, &owner, &next, &lock).is_err());
    retire(b.close(&owner, &next).unwrap());
}
#[test]
fn native_image_limits_and_capacity_reject_output_without_undoing_effects() {
    for (budget, capacity, effects) in [
        (
            imports::Limits {
                work: 100,
                calls: 2,
                depth: 8,
            },
            1024,
            "1",
        ),
        (
            imports::Limits {
                work: 4,
                calls: 20,
                depth: 8,
            },
            1024,
            "1",
        ),
        (
            imports::Limits {
                work: 100,
                calls: 20,
                depth: 3,
            },
            1024,
            "0",
        ),
        (limits(), 1, "2"),
    ] {
        let s = Setup::new();
        let b = s.binder(1);
        let o = s.fixture.owner(0);
        let j = b.open(&o).unwrap();
        let lock = RwLock::new(());
        let g = s.package.link(&b, &o, &j, &lock).unwrap();
        let mut out = vec![165; capacity];
        assert!(
            g.invoke(
                &flow("RUN", "own_run_v2"),
                &["2", "before  "],
                budget,
                &mut out
            )
            .is_err()
        );
        assert!(out.iter().all(|b| *b == 165));
        let leaf = imports::Graph::link(&b, &o, &j, &lock, "APP/LEAF", &descriptor(false)).unwrap();
        assert_eq!(
            call(&leaf, &counter(), &[]).result.as_deref(),
            Some(effects)
        );
        retire(b.close(&o, &j).unwrap());
        s.close();
    }
}
#[test]
fn native_image_provider_failure_preserves_prior_state_and_no_partial_copy() {
    let s = Setup::new();
    let b = s.binder(1);
    let o = s.fixture.owner(0);
    let j = b.open(&o).unwrap();
    let lock = RwLock::new(());
    let g = s.package.link(&b, &o, &j, &lock).unwrap();
    let mut out = [165; 1024];
    assert!(
        g.invoke(
            &flow("RUN", "own_run_v2"),
            &["2", "FAIL    "],
            limits(),
            &mut out
        )
        .is_err()
    );
    assert!(out.iter().all(|b| *b == 165));
    let leaf = imports::Graph::link(&b, &o, &j, &lock, "APP/LEAF", &descriptor(false)).unwrap();
    assert_eq!(call(&leaf, &counter(), &[]).result.as_deref(), Some("1"));
    assert_eq!(s.root.status().unwrap().active, 0);
    assert_eq!(s.leaf.status().unwrap().active, 0);
    retire(b.close(&o, &j).unwrap());
    s.close();
}
#[test]
fn native_image_entry_authority_and_root_identity_fail_before_factories() {
    let s = Setup::new();
    let b = s.binder(1);
    let o = s.fixture.owner(0);
    let j = b.open(&o).unwrap();
    let lock = RwLock::new(());
    s.fixture.rights("APP/LEAF", L400Authority::Exclude);
    assert!(s.package.link(&b, &o, &j, &lock).is_err());
    assert_eq!(s.root.status().unwrap().instances, 0);
    assert_eq!(s.leaf.status().unwrap().instances, 0);
    s.fixture.rights("APP/LEAF", L400Authority::Use);
    xattr::set(
        s.fixture.root.path().join("APP/ROOT"),
        object::L400_ID_ATTR,
        b"replaced",
    )
    .unwrap();
    assert!(s.package.link(&b, &o, &j, &lock).is_err());
    assert_eq!(s.root.status().unwrap().instances, 0);
    retire(b.close(&o, &j).unwrap());
    s.close();
}
#[test]
fn borrowed_image_construction_rejects_external_dependencies_and_initializers() {
    assert!(
        OwnBuild::try_new(
            false,
            profile(vec![]),
            "",
            "extern int missing(void); int unresolved(void){return missing();}"
        )
        .is_err()
    );
    assert!(
        OwnBuild::try_new(
            false,
            profile(vec![]),
            "",
            "static void __attribute__((constructor)) initializer(void){}"
        )
        .is_err()
    );
    let private = tempfile::tempdir().unwrap();
    let p = private.path();
    let d = descriptor(false);
    fs::write(p.join("d.json"), serde_json::to_vec(&d).unwrap()).unwrap();
    fs::write(p.join("p.json"), profile(vec![]).bytes().unwrap()).unwrap();
    fs::write(p.join("bad.c"),"#include \"l400_service_v1.h\"\nuint32_t own_post_v2(void *s,const l400_service_call_v1 *c){(void)s;(void)c;return 0;}").unwrap();
    fs::create_dir(p.join("out")).unwrap();
    assert!(
        build::compile_c(
            &p.join("bad.c"),
            &p.join("d.json"),
            &p.join("p.json"),
            Plan {
                state_bytes: 8,
                state_alignment: 4
            },
            &[std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("include")],
            &p.join("out")
        )
        .is_err()
    );
}
#[test]
fn borrowed_image_state_callback_errors_quarantine_without_retry_or_rollback() {
    for (prefix, init_fails) in [
        ("#define INIT_STATUS 7", true),
        ("#define DISPOSE_STATUS 7", false),
    ] {
        let own = OwnBuild::try_new(false, profile(vec![]), prefix, "").unwrap();
        let private = tempfile::tempdir().unwrap();
        let image = own.open(private.path());
        let f = Fixture::new();
        let r = image.registry().unwrap();
        let package = mixed::Package::new(
            "APP/LEAF",
            &[mixed::Member {
                reference: "APP/LEAF",
                object_id: "native-leaf-id",
                registry: &r,
            }],
        )
        .unwrap();
        publish(&f, &package);
        let b = Binder::new(1, 4, vec![r]).unwrap();
        let o = f.owner(0);
        let j = b.open(&o).unwrap();
        let lock = RwLock::new(());
        if init_fails {
            assert!(package.link(&b, &o, &j, &lock).is_err());
            assert!(b.close(&o, &j).unwrap().is_empty());
        } else {
            let _ = package.link(&b, &o, &j, &lock).unwrap();
            for s in b.close(&o, &j).unwrap() {
                assert!(s.into_source::<Provider>().ok().unwrap().dispose().is_err());
            }
        }
        assert_eq!(
            image.status().unwrap(),
            Status {
                phase: Phase::Quarantined,
                instances: 1,
                active: 0
            }
        );
        assert!(image.close().is_err());
    }
}

#[test]
fn late_revoke_or_replacement_withholds_loaded_native_results_and_keeps_effects() {
    struct Driver {
        path: std::path::PathBuf,
        profile: String,
        replace: bool,
    }
    fn entry(
        s: &mut Driver,
        args: &mut Arguments<'_>,
        context: &mut imports::Context<'_, '_, mixed::State>,
    ) -> Result<Option<String>, String> {
        context.work(1)?;
        let values = [args.get(0)?.to_owned(), args.get(1)?.to_owned()];
        let mut reply = None;
        context.invoke("RUN", &[&values[0], &values[1]], |r| reply = Some(r))?;
        let reply = reply.ok_or("Missing own native reply")?;
        for (i, value) in reply.values {
            args.set(i as usize, value)?;
        }
        if s.replace {
            xattr::set(&s.path, object::L400_ID_ATTR, b"replacement-native-id")
                .map_err(|_| "Own fixture replacement")?;
        } else {
            crate::auth::set_object_authorities(
                &s.path,
                &[
                    (s.profile.clone(), L400Authority::Exclude),
                    ("*PUBLIC".into(), L400Authority::Exclude),
                ]
                .into(),
            )
            .map_err(|_| "Own fixture revocation")?;
        }
        Ok(reply.result)
    }
    for replace in [false, true] {
        let s = Setup::new();
        let path = s.fixture.root.path().join("APP/LEAF");
        let user = s.fixture.owner(0).identity.profile.clone();
        let export = flow("DRIVE", "own_rust_driver");
        let import = imports::Import {
            alias: "RUN".into(),
            service: "APP/ROOT".into(),
            object_id: "native-root-id".into(),
            artifact_sha256: crate::spool::digest(&s.root.artifact().unwrap()),
            export: flow("RUN", "own_run_v2"),
        };
        let driver = mixed::rust_registry(
            imports::descriptor(
                "IMAGEDRIVER".into(),
                "own-late-acceptance1".into(),
                vec![export.clone()],
            ),
            profile(vec![import]),
            b"own reviewed late-acceptance Rust driver fixture".to_vec(),
            vec![mixed::RustExport {
                contract: export.clone(),
                entry,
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
                    object_id: "native-driver-id",
                    registry: &driver,
                },
                mixed::Member {
                    reference: "APP/ROOT",
                    object_id: "native-root-id",
                    registry: &s.root.registry().unwrap(),
                },
                mixed::Member {
                    reference: "APP/LEAF",
                    object_id: "native-leaf-id",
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
        let mut out = [165; 1024];
        assert!(
            graph
                .invoke(&export, &["2", "before  "], limits(), &mut out)
                .is_err()
        );
        assert!(out.iter().all(|b| *b == 165));
        // Revocation/replacement closes the affected job; do not restore its
        // authority or enter it again. Inspect only our owned retired buffers.
        let mut counts = vec![];
        for state in b.close(&o, &j).unwrap() {
            if state.language() == mixed::Language::C {
                let provider = state.into_source::<Provider>().ok().unwrap();
                let native = provider.native.state_ref();
                assert_eq!(native.length, 8);
                // SAFETY: own common.inc private_state, live host allocation
                // with the exact reviewed8byte layout, retired but not disposed.
                let bytes = unsafe { std::slice::from_raw_parts(native.data.cast::<u8>(), 8) };
                counts.push(i16::from_ne_bytes(bytes[2..4].try_into().unwrap()));
                provider.dispose().unwrap();
            }
        }
        counts.sort();
        assert_eq!(counts, vec![1, 2]);
        s.close();
    }
}
