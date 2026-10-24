//! Reviewed own language images only, existing process runtimes, no installed dispatch.
use super::*;
use crate::{
    compiler::service::{self, image as build},
    service::activation::tests::Fixture,
};
use std::path::PathBuf;
fn decimal() -> Scalar {
    Scalar::Decimal {
        precision: 31,
        scale: 2,
    }
}
fn parameter(name: &str, mode: Mode, scalar: Scalar) -> Parameter {
    Parameter {
        name: name.into(),
        mode,
        scalar,
    }
}
fn export(name: &str, symbol: &str, result: Scalar, parameters: Vec<Parameter>) -> Export {
    Export {
        name: name.into(),
        native_symbol: symbol.into(),
        semantic_version: 1,
        parameters,
        result: Some(result),
        context: "none".into(),
    }
}
fn rpg_descriptor() -> Descriptor {
    Descriptor::local(
        "RPGLEDGER".into(),
        "rpg-free1-native-procedure-v1".into(),
        vec![
            export(
                "POST",
                "rpg_post_v1",
                decimal(),
                vec![
                    parameter("DELTA", Mode::Value, decimal()),
                    parameter("NOTE", Mode::CopyInOut, Scalar::Character { length: 8 }),
                    parameter("RECEIPT", Mode::CopyInOut, Scalar::Int16),
                    parameter("FLAG", Mode::CopyInOut, Scalar::Indicator),
                    parameter("POLICY", Mode::Value, Scalar::Int16),
                ],
            ),
            export("READ", "rpg_read_v1", decimal(), vec![]),
            export("COUNTER", "rpg_counter_v1", Scalar::Int16, vec![]),
        ],
    )
}
fn cobol_descriptor() -> Descriptor {
    Descriptor::local(
        "COBSTATE".into(),
        "gnucobol-3.2-text-v1".into(),
        vec![
            export(
                "POST",
                "cob_post_v1",
                decimal(),
                vec![
                    parameter("DELTA", Mode::Value, decimal()),
                    parameter("NOTE", Mode::CopyInOut, Scalar::Character { length: 8 }),
                    parameter("COUNT", Mode::CopyOut, Scalar::Int16),
                    parameter("LOCAL", Mode::CopyOut, Scalar::Int16),
                ],
            ),
            export("READ", "cob_read_v1", decimal(), vec![]),
        ],
    )
}
fn field(name: &str, width: u32, scale: u32, row: usize) -> String {
    let mut l = vec![b' '; 44];
    l[5] = b'A';
    l[18..18 + name.len()].copy_from_slice(name.as_bytes());
    l[29..34].copy_from_slice(format!("{width:>5}").as_bytes());
    l[34] = b'S';
    l[35..37].copy_from_slice(format!("{scale:>2}").as_bytes());
    l[37] = b'O';
    l[38..41].copy_from_slice(format!("{row:>3}").as_bytes());
    l[41..44].copy_from_slice(b"  1");
    String::from_utf8(l).unwrap() + "\n"
}
fn reviewed_runtime() -> runtime::Approval {
    // Existing host-linked GnuCOBOL and platform runtime set; no module loading.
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
                    .starts_with("/workspace/.linux400-env/sysroot/usr/lib"),
            "unexpected runtime {}",
            m.path.display()
        );
    }
    unsafe {
        runtime::Approval::reviewed_resident_modules(modules)
            .unwrap()
            .with_reviewed_cobol_host()
    }
}
struct Language {
    _files: tempfile::TempDir,
    package: Vec<u8>,
    built: build::Built,
}
impl Language {
    fn new(cobol: bool) -> Self {
        let mut files = Some(tempfile::tempdir().unwrap());
        let root = files.as_ref().unwrap().path().to_path_buf();
        std::fs::create_dir(root.join("compile")).unwrap();
        std::fs::create_dir(root.join("link")).unwrap();
        let (package, built) = if cobol {
            let descriptor = cobol_descriptor();
            let state_source = "     A          R STATE\n".to_string()
                + &field("COUNT", 5, 0, 1)
                + &field("TOTAL", 31, 2, 2);
            let plan = service::CobolPlan {
                descriptor,
                bindings: service::CobolBindings {
                    state_source,
                    state_format: "STATE".into(),
                    state_prefix: "SSTATE".into(),
                    initial: [
                        ("COUNT".into(), "0".into()),
                        ("TOTAL".into(), "9007199254740992.03".into()),
                    ]
                    .into(),
                    exports: vec![
                        service::CobolExport {
                            name: "POST".into(),
                            prefix: "CPST".into(),
                            module: "COBE2POST".into(),
                        },
                        service::CobolExport {
                            name: "READ".into(),
                            prefix: "CRD".into(),
                            module: "COBE2READ".into(),
                        },
                    ],
                },
            };
            let mut post = include_str!("../cobol/fixture/post.cob").to_string();
            let a = post.find("    if note-value = \"revoke  \"").unwrap();
            let z = post[a..].find("    goback returning 0.").unwrap() + a;
            post.replace_range(a..z, "");
            post = post.replace("01 hook-status binary-long.\n", "");
            post.push_str(include_str!("../cobol/fixture/read.cob"));
            fs::write(root.join("source.cob"), post).unwrap();
            fs::write(root.join("plan.json"), serde_json::to_vec(&plan).unwrap()).unwrap();
            let cobc = PathBuf::from(std::env::var_os("COBC").unwrap());
            let package = service::compile_cobol(
                &root.join("source.cob"),
                &root.join("plan.json"),
                &root.join("compile"),
                &cobc,
                &[],
            )
            .unwrap();
            let built = build::build_cobol(&package, &root.join("link")).unwrap_or_else(|e| {
                panic!(
                    "{e}; own build preserved {}",
                    files.take().unwrap().keep().display()
                )
            });
            (package, built)
        } else {
            let rlib = PathBuf::from(
                std::env::var_os("L400_IMAGE_FRONTEND").expect("prepare exact test frontend first"),
            );
            let deps = rlib.parent().unwrap();
            let sha = std::env::var("L400_IMAGE_FRONTEND_SHA256").unwrap();
            let rustc = PathBuf::from(std::env::var_os("RUSTC").unwrap());
            let plan = service::RpgPlan {
                descriptor: rpg_descriptor(),
                steps: 100000,
                call_depth: 32,
            };
            fs::write(
                root.join("source.rpgle"),
                include_str!("../rpg/provider.rpgle"),
            )
            .unwrap();
            fs::write(root.join("plan.json"), serde_json::to_vec(&plan).unwrap()).unwrap();
            let package = service::compile_rpg(
                &root.join("source.rpgle"),
                &root.join("plan.json"),
                &root.join("compile"),
                &service::RpgTools {
                    rustc: &rustc,
                    frontend: &rlib,
                    dependencies: deps,
                    frontend_sha256: &sha,
                },
            )
            .unwrap();
            let built = build::build_rpg(
                &package,
                &root.join("link"),
                &build::RpgImageTools {
                    rustc: &rustc,
                    frontend: &rlib,
                    dependencies: deps,
                    frontend_sha256: &sha,
                },
            )
            .unwrap_or_else(|e| {
                panic!(
                    "{e}; own build preserved {}",
                    files.take().unwrap().keep().display()
                )
            });
            (package, built)
        };
        Self {
            _files: files.unwrap(),
            package,
            built,
        }
    }
    fn open(
        &self,
        private: &Path,
        runtimes: &runtime::Approval,
        scope: Option<&cobol::Runtime>,
    ) -> Image {
        // This is direct reviewed own source/compiler output, not client metadata.
        let approval =
            unsafe { Approval::reviewed_project_build(self.built.receipt.clone()) }.unwrap();
        Image::open_managed(
            &approval,
            runtimes,
            scope,
            &self.package,
            &self.built.bytes,
            private,
        )
        .unwrap()
    }
    fn evidence(&self, name: &str, runtimes: &runtime::Approval) {
        if let Ok(dir) = std::env::var("L400_NATIVE_EVIDENCE_DIR") {
            fs::write(
                Path::new(&dir).join(format!("qualified-{name}.so")),
                &self.built.bytes,
            )
            .unwrap();
            fs::write(
                Path::new(&dir).join(format!("qualified-{name}.srvpkg")),
                &self.package,
            )
            .unwrap();
            fs::write(Path::new(&dir).join(format!("qualified-{name}.json")),serde_json::to_vec_pretty(&serde_json::json!({"receipt":self.built.receipt,"reviewed_resident_modules":runtimes.modules(),"own_source_only":true,"no_installed_dispatch":true,"process_resident_code":true})).unwrap()).unwrap();
        }
    }
}
fn call(
    b: &Binder<Provider>,
    o: &Owner,
    j: &Job<Provider>,
    p: &Procedure<Provider>,
    input: &[&str],
) -> Reply {
    let mut out = [165; 2048];
    let n = b.invoke(o, j, p, input, &mut out).unwrap();
    assert!(out[n..].iter().all(|b| *b == 165));
    p.decode_reply(&out[..n]).unwrap()
}
unsafe extern "C" {
    fn cob_is_initialized() -> i32;
    fn cob_init(n: i32, a: *mut *mut std::ffi::c_char);
    fn cob_tidy() -> i32;
}
fn scope() -> cobol::Runtime {
    unsafe {
        cobol::Runtime::initialize(cobol::RuntimeOps {
            initialized: cob_is_initialized,
            init: cob_init,
            tidy: cob_tidy,
        })
    }
    .unwrap()
}
#[test]
fn actual_rpg_image_owns_boxed_state_and_c_abi_copyout_without_cross_image_rust_values() {
    let language = Language::new(false);
    let private = tempfile::tempdir().unwrap();
    let runtimes = reviewed_runtime();
    let image = language.open(private.path(), &runtimes, None);
    let f = Fixture::new();
    fs::write(f.root.path().join("APP/COUNTER"), image.artifact().unwrap()).unwrap();
    let d = rpg_descriptor();
    let b = Binder::new(2, 2, vec![image.registry().unwrap()]).unwrap();
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let bound = b.bind(&o, &j, "APP/COUNTER", &d).unwrap();
    let p = bound.resolve(&d.exports[0]).unwrap();
    for total in ["9007199254740992.04", "9007199254740992.05"] {
        let r = call(&b, &o, &j, &p, &["0.01", "before  ", "0", "*OFF", "0"]);
        assert_eq!(r.result.as_deref(), Some(total));
        assert_eq!(
            r.values,
            vec![(1, "POSTED  ".into()), (2, "8".into()), (3, "*ON".into())]
        );
    }
    let mut out = [165; 2048];
    assert!(
        b.invoke(
            &o,
            &j,
            &p,
            &["0.01", "before  ", "0", "*OFF", "1"],
            &mut out
        )
        .is_err()
    );
    assert!(out.iter().all(|b| *b == 165));
    let read = bound.resolve(&d.exports[1]).unwrap();
    assert_eq!(
        call(&b, &o, &j, &read, &[]).result.as_deref(),
        Some("9007199254740992.06")
    );
    let oo = f.owner(1);
    let jj = b.open(&oo).unwrap();
    let p2 = b
        .bind(&oo, &jj, "APP/COUNTER", &d)
        .unwrap()
        .resolve(&d.exports[1])
        .unwrap();
    assert_eq!(
        call(&b, &oo, &jj, &p2, &[]).result.as_deref(),
        Some("9007199254740992.03")
    );
    f.rights("APP/COUNTER", crate::auth::L400Authority::Exclude);
    assert!(
        b.invoke(
            &o,
            &j,
            &p,
            &["1.00", "before  ", "0", "*OFF", "0"],
            &mut out
        )
        .is_err()
    );
    assert!(out.iter().all(|b| *b == 165));
    for p in b.close(&o, &j).unwrap() {
        p.dispose().unwrap();
    }
    for p in b.close(&oo, &jj).unwrap() {
        p.dispose().unwrap();
    }
    assert!(image.process_resident());
    image.close().unwrap();
    assert_eq!(image.status().unwrap().phase, Phase::Closed);
    language.evidence("managed-rpg", &runtimes);
}
#[test]
fn actual_cobol_image_borrows_owned_runtime_preserves_exact_records_and_tidy_order() {
    let language = Language::new(true);
    let private = tempfile::tempdir().unwrap();
    let runtimes = reviewed_runtime();
    let mut runtime = scope();
    let image = language.open(private.path(), &runtimes, Some(&runtime));
    let f = Fixture::new();
    fs::write(f.root.path().join("APP/COUNTER"), image.artifact().unwrap()).unwrap();
    let d = cobol_descriptor();
    let b = Binder::new(2, 2, vec![image.registry().unwrap()]).unwrap();
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let p = b
        .bind(&o, &j, "APP/COUNTER", &d)
        .unwrap()
        .resolve(&d.exports[0])
        .unwrap();
    for (count, total) in [("1", "9007199254740992.04"), ("2", "9007199254740992.05")] {
        let r = call(&b, &o, &j, &p, &["0.01", "native  "]);
        assert_eq!(r.result.as_deref(), Some(total));
        assert_eq!(
            r.values,
            vec![(1, "NATIVE  ".into()), (2, count.into()), (3, "1".into())]
        );
    }
    assert!(matches!(runtime.close(), Err(Error::Busy)));
    let mut out = [165; 2048];
    assert!(
        b.invoke(&o, &j, &p, &["0.01", "native  "], &mut out)
            .is_err()
    );
    assert!(out.iter().all(|b| *b == 165));
    for p in b.close(&o, &j).unwrap() {
        p.dispose().unwrap();
    }
    runtime.close().unwrap();
    assert_eq!(unsafe { cob_is_initialized() }, 0);
    image.close().unwrap();
    assert!(image.process_resident());
    language.evidence("managed-cobol", &runtimes);
    // A new runtime must not be adopted by the earlier image/registry.
    let mut next = scope();
    let jj = b.open(&o).unwrap();
    assert!(b.bind(&o, &jj, "APP/COUNTER", &d).is_err());
    b.close(&o, &jj).unwrap();
    next.close().unwrap();
}
#[test]
fn managed_runtime_approval_is_required_and_never_falls_back_to_c_admission() {
    let language = Language::new(true);
    let original = fs::read(language._files.path().join("link/managed.so")).unwrap();
    assert!(build::build_cobol(&language.package, &language._files.path().join("link")).is_err());
    assert_eq!(
        fs::read(language._files.path().join("link/managed.so")).unwrap(),
        original
    );
    assert!(runtime::capture_closure(&["l400-runtime-not-resident.so"]).is_err());
    for invalid in [language.built.bytes[..32].to_vec(), {
        let mut bytes = language.built.bytes.clone();
        bytes[18] = 0; // Wrong ELF machine: rejected as data, never loaded.
        bytes
    }] {
        assert!(validate_image(&invalid, &language.built.receipt.manifest).is_err());
    }
    let private = tempfile::tempdir().unwrap();
    let approval =
        unsafe { Approval::reviewed_project_build(language.built.receipt.clone()) }.unwrap();
    assert!(
        Image::open(
            &approval,
            &language.package,
            &language.built.bytes,
            private.path()
        )
        .is_err()
    );
    let libc_only = runtime::capture_closure(&["libc.so.6"]).unwrap();
    let libc_only = unsafe { runtime::Approval::reviewed_resident_modules(libc_only) }.unwrap();
    let mut runtime = scope();
    assert!(
        Image::open_managed(
            &approval,
            &libc_only,
            Some(&runtime),
            &language.package,
            &language.built.bytes,
            private.path()
        )
        .is_err()
    );
    assert_eq!(fs::read_dir(private.path()).unwrap().count(), 0);
    runtime.close().unwrap();
}

struct Catalog {
    root: tempfile::TempDir,
    session: crate::service::Session,
    lock: std::sync::RwLock<()>,
}
impl Catalog {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        crate::bootstrap_l400_root(root.path()).unwrap();
        for n in [
            ".jobs",
            ".catalog-stage",
            ".catalog-pending",
            ".catalog-audit",
        ] {
            crate::service::private_directory(&root.path().join(n)).unwrap();
        }
        let session = crate::service::Session::create(
            root.path(),
            crate::service::PeerCredentials {
                pid: std::process::id() as i32,
                uid: unsafe { libc::geteuid() },
                gid: unsafe { libc::getegid() },
            },
            None,
        )
        .unwrap();
        fs::create_dir(root.path().join("APP")).unwrap();
        crate::context::with_context(&session.context, || {
            crate::catalog_object(&root.path().join("APP"), "*LIB", Some("LIB"), None)
        })
        .unwrap();
        Self {
            root,
            session,
            lock: std::sync::RwLock::new(()),
        }
    }
    fn source(&self, bytes: &[u8]) {
        self.source_as(bytes, build::binding::ATTRIBUTE);
    }
    fn source_as(&self, bytes: &[u8], attribute: &str) {
        let path = self.root.path().join("APP/IMAGE");
        fs::write(&path, bytes).unwrap();
        crate::context::with_context(&self.session.context, || {
            crate::catalog_object(&path, "*FILE", Some(attribute), None)
        })
        .unwrap();
    }
    fn run(&self, command: &str, raw: &str) -> std::io::Result<crate::service::Response> {
        crate::service::service_program::execute(&self.session, command, raw, &self.lock, None)
    }
    fn owner(&self) -> Owner {
        Owner::from_authenticated_parts(
            self.root.path().into(),
            crate::scheduler::SessionId::try_from(self.session.job_id.clone()).unwrap(),
            self.session.peer,
            self.session.context.identity.clone(),
        )
        .unwrap()
    }
    fn idle(&self) {
        for n in [".catalog-stage", ".catalog-pending"] {
            assert_eq!(fs::read_dir(self.root.path().join(n)).unwrap().count(), 0);
        }
    }
}
fn mutate_binding(bytes: &[u8], f: impl FnOnce(&mut serde_json::Value)) -> Vec<u8> {
    let artifact = Artifact::decode(bytes).unwrap();
    let payload = artifact.payload();
    let start = b"L400MIMAGE1\n".len();
    let n = u32::from_le_bytes(payload[start..start + 4].try_into().unwrap()) as usize;
    let mut metadata: serde_json::Value =
        serde_json::from_slice(&payload[start + 4..start + 4 + n]).unwrap();
    f(&mut metadata);
    let metadata = serde_json::to_vec(&metadata).unwrap();
    let mut out = payload[..start].to_vec();
    out.extend_from_slice(&(metadata.len() as u32).to_le_bytes());
    out.extend(metadata);
    out.extend_from_slice(&payload[start + 4 + n..]);
    Artifact::encode(artifact.descriptor(), &out).unwrap()
}
#[test]
fn own_cobol_rpg_images_create_query_and_link_through_pinned_catalog_directory() {
    let cobol = Language::new(true);
    let rpg = Language::new(false);
    let runtimes = reviewed_runtime();
    let mut runtime = scope();
    let private = tempfile::tempdir().unwrap();
    let c = cobol.open(private.path(), &runtimes, Some(&runtime));
    let r = rpg.open(private.path(), &runtimes, None);
    let f = Catalog::new();
    // Existing construction packages coexist with image bindings as data.
    for (name, language) in [("COBPKG", &cobol), ("RPGPKG", &rpg)] {
        f.source_as(&language.package, service::ATTRIBUTE);
        let result = f
            .run(
                "CRTSRVPGM",
                &format!("SRVPGM(APP/{name}) FROMFILE(APP/IMAGE)"),
            )
            .unwrap();
        assert_eq!(
            result.tables[0].rows[0][13].as_deref(),
            Some(service::ATTRIBUTE)
        );
        assert!(result.tables[0].rows[0][14].is_none());
        f.idle();
    }
    for (name, image) in [("COBOL", &c), ("RPG", &r)] {
        let bytes = image.artifact().unwrap();
        let data = build::binding::Binding::decode(&bytes).unwrap();
        assert_eq!(
            data.package().descriptor(),
            image.registry().unwrap().descriptor()
        );
        f.source(&bytes);
        let created = f
            .run(
                "CRTSRVPGM",
                &format!("SRVPGM(APP/{name}) FROMFILE(APP/IMAGE)"),
            )
            .unwrap();
        let query = f.run("DSPSRVPGM", &format!("SRVPGM(APP/{name})")).unwrap();
        assert_eq!(created.tables[0].rows, query.tables[0].rows);
        assert_eq!(created.tables[0].rows[0][13].as_deref(), Some("SRVIMG"));
        assert_eq!(
            created.tables[0].rows[0][14].as_deref(),
            Some(data.receipt().image_sha256.as_str())
        );
        assert_eq!(
            fs::read(f.root.path().join(format!("APP/{name}"))).unwrap(),
            bytes
        );
        assert_eq!(image.status().unwrap().instances, 0); // Catalog operations never activate.
        f.idle();
    }
    let directory = f
        .run(
            "CRTBNDDIR",
            "BNDDIR(APP/SERVICES) ENTRY('APP/COBOL APP/RPG APP/COBPKG APP/RPGPKG')",
        )
        .unwrap();
    let digest = directory.tables[0].rows[0][1].as_ref().unwrap();
    f.run(
        "L400BNDSRV",
        &format!("BNDDIR(APP/SERVICES) CONTRACT('{digest}')"),
    )
    .unwrap();
    let b = Binder::new(1, 2, vec![c.registry().unwrap(), r.registry().unwrap()]).unwrap();
    let owner = f.owner();
    let job = b.open(&owner).unwrap();
    for (name, d) in [("COBOL", cobol_descriptor()), ("RPG", rpg_descriptor())] {
        let read = b
            .bind(&owner, &job, &format!("APP/{name}"), &d)
            .unwrap()
            .resolve(&d.exports[1])
            .unwrap();
        assert_eq!(
            call(&b, &owner, &job, &read, &[]).result.as_deref(),
            Some("9007199254740992.03")
        );
    }
    // Pure catalog rejection of corrupt binding records: no additional native loading.
    for mutate in [
        (|m: &mut serde_json::Value| m["runtime_sha256"] = "invalid".into())
            as fn(&mut serde_json::Value),
        |m| m["cobol_generation"] = 0.into(),
        |m| m["image"]["manifest"]["package_sha256"] = "0".repeat(64).into(),
        |m| m["image"]["manifest"]["descriptor"]["exports"][0]["semantic_version"] = 999.into(),
    ] {
        f.source(&mutate_binding(&c.artifact().unwrap(), mutate));
        assert!(
            f.run("CRTSRVPGM", "SRVPGM(APP/BAD) FROMFILE(APP/IMAGE)")
                .is_err()
        );
        assert!(!f.root.path().join("APP/BAD").exists());
        f.idle();
    }
    // Identity is pinned independently of equal contract and payload bytes.
    let path = f.root.path().join("APP/RPG");
    xattr::set(&path, crate::object::L400_ID_ATTR, b"changed-catalog-id").unwrap();
    assert!(
        f.run(
            "L400BNDSRV",
            &format!("BNDDIR(APP/SERVICES) CONTRACT('{digest}')")
        )
        .is_err()
    );
    for p in b.close(&owner, &job).unwrap() {
        p.dispose().unwrap();
    }
    runtime.close().unwrap();
    c.close().unwrap();
    r.close().unwrap();
    f.idle();
}

#[test]
#[ignore = "Run alone: deliberately abandoned state must retain its runtime lease until process exit"]
fn abandoned_cobol_state_quarantines_image_and_keeps_tidy_blocked() {
    let language = Language::new(true);
    let private = tempfile::tempdir().unwrap();
    let runtimes = reviewed_runtime();
    let mut runtime = scope();
    let image = language.open(private.path(), &runtimes, Some(&runtime));
    let state = image.resident.create().unwrap();
    drop(state); // Deliberately omit explicit disposal; no foreign cleanup in Drop.
    assert_eq!(image.status().unwrap().phase, Phase::Quarantined);
    assert!(matches!(runtime.close(), Err(Error::Busy)));
    assert_eq!(unsafe { cob_is_initialized() }, 1);
    // No recovery/retry/implicit tidy. This isolated test exits normally.
}

#[path = "directory_import_tests.rs"]
mod directory_imports;
