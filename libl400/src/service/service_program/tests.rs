use super::*;
use crate::service::{
    PeerCredentials,
    activation::{
        Owner,
        binder::{self, Descriptor, Export, Mode, Parameter, Scalar, c},
    },
};
use std::process::Command;
fn descriptor() -> Descriptor {
    Descriptor::local(
        "CCOUNTER".into(),
        "c400c-service1".into(),
        vec![
            Export {
                name: "POST".into(),
                native_symbol: "fixture_post_v1".into(),
                semantic_version: 1,
                context: "none".into(),
                result: Some(Scalar::Int16),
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
                        name: "RECEIPT".into(),
                        mode: Mode::CopyOut,
                        scalar: Scalar::Int16,
                    },
                ],
            },
            Export {
                name: "READ".into(),
                native_symbol: "fixture_read_v1".into(),
                semantic_version: 1,
                context: "none".into(),
                parameters: vec![],
                result: Some(Scalar::Int16),
            },
        ],
    )
}
struct Fixture {
    root: tempfile::TempDir,
    session: Session,
    catalog: RwLock<()>,
}
impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        crate::bootstrap_l400_root(root.path()).unwrap();
        for n in [
            ".jobs",
            ".catalog-stage",
            ".catalog-pending",
            ".catalog-audit",
        ] {
            super::super::private_directory(&root.path().join(n)).unwrap();
        }
        let session = Session::create(
            root.path(),
            PeerCredentials {
                pid: std::process::id() as i32,
                uid: unsafe { libc::geteuid() },
                gid: unsafe { libc::getegid() },
            },
            None,
        )
        .unwrap();
        let lib = root.path().join("APP");
        fs::create_dir(&lib).unwrap();
        crate::context::with_context(&session.context, || {
            crate::catalog_object(&lib, "*LIB", Some("LIB"), None)
        })
        .unwrap();
        Self {
            root,
            session,
            catalog: RwLock::new(()),
        }
    }
    fn compile(&self, descriptor: &Descriptor, source: &str) -> std::process::Output {
        let input = self.root.path().join("input.c");
        let config = self.root.path().join("descriptor.json");
        fs::write(&input, source).unwrap();
        fs::write(&config, serde_json::to_vec(descriptor).unwrap()).unwrap();
        let compiler =
            std::env::var("L400_SERVICE_C400C").expect("Build the existing project c400c first");
        Command::new(compiler)
            .arg("--srvpgm")
            .arg("--service-descriptor")
            .arg(config)
            .arg("--input")
            .arg(input)
            .arg("--output")
            .arg(self.root.path().join("APP/PACKAGE"))
            .arg("-I")
            .arg(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("include"))
            .arg("-I")
            .arg(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("src/service/activation/binder/c"),
            )
            .env_remove(crate::compiler::ARTIFACT_ONLY_ENV)
            .output()
            .unwrap()
    }
    fn build(&self) -> Vec<u8> {
        let r = self.compile(
            &descriptor(),
            include_str!("../activation/binder/c/fixture.c"),
        );
        assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
        let p = self.root.path().join("APP/PACKAGE");
        assert_eq!(
            object::describe_object(&p).unwrap().attribute.as_deref(),
            Some(ATTRIBUTE)
        );
        crate::compiler::service::read(&p, crate::compiler::MAX_NATIVE_MODULE).unwrap()
    }
    fn run(&self, cmd: &str, raw: &str) -> io::Result<Response> {
        execute(&self.session, cmd, raw, &self.catalog, None)
    }
    fn idle(&self) {
        for n in [".catalog-pending", ".catalog-stage"] {
            assert_eq!(fs::read_dir(self.root.path().join(n)).unwrap().count(), 0);
        }
    }
    fn deny(&self, path: &std::path::Path) {
        let (uid, _) = crate::identity::named_account("DAEMON").unwrap().unwrap();
        xattr::set(
            path,
            object::L400_OWNER_UID_ATTR,
            uid.to_string().as_bytes(),
        )
        .unwrap();
        xattr::set(path, object::L400_OWNER_ATTR, b"DAEMON").unwrap();
        auth::set_object_authorities(
            path,
            &[
                (
                    self.session.context.identity.profile.clone(),
                    L400Authority::Exclude,
                ),
                ("*PUBLIC".into(), L400Authority::Exclude),
            ]
            .into(),
        )
        .unwrap();
    }
}
#[test]
fn native_c_package_creates_queries_and_pins_a_cataloged_static_service_without_replacement() {
    let f = Fixture::new();
    let bytes = f.build();
    let p = Package::decode(&bytes).unwrap();
    assert!(crate::compiler::native_elf(
        p.module(),
        crate::compiler::NativeArtifact::Module
    ));
    let c = f
        .run(
            "CRTSRVPGM",
            "SRVPGM(APP/COUNTER) FROMFILE(APP/PACKAGE) TEXT('Native fixture')",
        )
        .unwrap();
    assert_eq!(c.tables[0].rows.len(), 2);
    f.idle();
    let destination = f.root.path().join("APP/COUNTER");
    assert_eq!(fs::read(&destination).unwrap(), bytes);
    assert_eq!(
        object::describe_object(&destination).unwrap().objtype,
        "*SRVPGM"
    );
    assert_eq!(fs::metadata(&destination).unwrap().mode() & 0o111, 0);
    assert!(
        f.run("CRTSRVPGM", "SRVPGM(APP/COUNTER) FROMFILE(APP/PACKAGE)")
            .is_err()
    );
    f.idle();
    let q = f.run("DSPSRVPGM", "SRVPGM(APP/COUNTER)").unwrap();
    assert_eq!(q.tables[0].rows, c.tables[0].rows);
    let digest = contract_digest(p.descriptor()).unwrap();
    assert!(
        f.run(
            "L400BNDSRV",
            &format!("SRVPGM(APP/COUNTER) CONTRACT('{digest}')")
        )
        .is_ok()
    );
    let mut bad = descriptor();
    bad.exports[0].semantic_version += 1;
    let wrong = contract_digest(&bad).unwrap();
    assert!(
        f.run(
            "L400BNDSRV",
            &format!("SRVPGM(APP/COUNTER) CONTRACT('{wrong}')")
        )
        .is_err()
    );
    let catalog = crate::context::with_context(&f.session.context, || {
        super::super::catalog::execute(None, "DSPOBJD", "OBJ(APP/COUNTER) OBJTYPE(*SRVPGM)")
    })
    .unwrap();
    assert_eq!(catalog.tables[0].rows.len(), 1);
    f.idle();
}
#[test]
fn c_service_producer_rejects_missing_exports_and_wrong_c_abi_before_publication() {
    for wrong in [false, true] {
        let f = Fixture::new();
        let source = if wrong {
            "#include <stdint.h>\nint fixture_post_v1(void *s, const l400_service_call_v1 *c){(void)s;(void)c;return 0;}"
        } else {
            "int unrelated(void){return 0;}"
        };
        let r = f.compile(&descriptor(), source);
        assert!(!r.status.success());
        assert!(!f.root.path().join("APP/PACKAGE").exists());
        f.idle();
    }
}
#[test]
fn corrupt_recipe_or_catalog_input_and_bad_parameters_never_create_a_service() {
    let f = Fixture::new();
    let original = f.build();
    let source = f.root.path().join("APP/PACKAGE");
    let mut changed = original.clone();
    *changed.last_mut().unwrap() ^= 1;
    fs::write(&source, &changed).unwrap();
    assert!(
        f.run("CRTSRVPGM", "SRVPGM(APP/COUNTER) FROMFILE(APP/PACKAGE)")
            .is_err()
    );
    assert!(!f.root.path().join("APP/COUNTER").exists());
    f.idle();

    let artifact = binder::Artifact::decode(&original).unwrap();
    let data = artifact.payload();
    let n = u32::from_le_bytes(data[9..13].try_into().unwrap()) as usize;
    let mut recipe: serde_json::Value = serde_json::from_slice(&data[13..13 + n]).unwrap();
    recipe["version"] = 2.into();
    let header = serde_json::to_vec(&recipe).unwrap();
    let mut payload = data[..9].to_vec();
    payload.extend_from_slice(&(header.len() as u32).to_le_bytes());
    payload.extend(header);
    payload.extend_from_slice(&data[13 + n..]);
    let unsupported = binder::Artifact::encode(artifact.descriptor(), &payload).unwrap();
    assert!(Package::decode(&unsupported).is_err());
    fs::write(&source, unsupported).unwrap();
    assert!(
        f.run("CRTSRVPGM", "SRVPGM(APP/COUNTER) FROMFILE(APP/PACKAGE)")
            .is_err()
    );
    fs::write(&source, &original).unwrap();
    for raw in [
        "SRVPGM(APP/COUNTER) FROMFILE(APP/PACKAGE) REPLACE(*YES)",
        "SRVPGM(APP/COUNTER) FROMFILE(APP/PACKAGE) ignored",
        "SRVPGM(QTEMP/COUNTER) FROMFILE(APP/PACKAGE)",
        "SRVPGM(APP/*) FROMFILE(APP/PACKAGE)",
        "SRVPGM(APP/COUNTER)",
    ] {
        assert!(f.run("CRTSRVPGM", raw).is_err());
    }
    let other = f.root.path().join("APP/LINK");
    fs::hard_link(&source, &other).unwrap();
    assert!(
        f.run("CRTSRVPGM", "SRVPGM(APP/COUNTER) FROMFILE(APP/PACKAGE)")
            .is_err()
    );
    fs::remove_file(other).unwrap();
    xattr::set(&source, object::L400_OBJATTR_ATTR, b"OTHER").unwrap();
    assert!(
        f.run("CRTSRVPGM", "SRVPGM(APP/COUNTER) FROMFILE(APP/PACKAGE)")
            .is_err()
    );
    assert!(!f.root.path().join("APP/COUNTER").exists());
    f.idle();
}
#[test]
fn existing_command_source_and_library_authorities_and_catalog_contention_are_required() {
    for denied in ["QSYS/CRTSRVPGM", "APP/PACKAGE", "APP"] {
        let f = Fixture::new();
        f.build();
        f.deny(&f.root.path().join(denied));
        assert!(
            f.run("CRTSRVPGM", "SRVPGM(APP/COUNTER) FROMFILE(APP/PACKAGE)")
                .is_err()
        );
        assert!(!f.root.path().join("APP/COUNTER").exists());
        f.idle();
    }
    let f = Fixture::new();
    f.build();
    let _reader = f.catalog.read().unwrap();
    assert!(
        f.run("CRTSRVPGM", "SRVPGM(APP/COUNTER) FROMFILE(APP/PACKAGE)")
            .is_err()
    );
    assert!(!f.root.path().join("APP/COUNTER").exists());
    f.idle();
}
#[cfg(feature = "native-service-c-tests")]
#[test]
fn c400c_package_catalog_and_real_prelinked_provider_complete_a3_e2_binding_flow() {
    #[repr(C)]
    struct State {
        total: i16,
        count: i16,
    }
    unsafe extern "C" {
        fn fixture_post_v1(s: *mut std::ffi::c_void, c: *const c::Call) -> u32;
        fn fixture_read_v1(s: *mut std::ffi::c_void, c: *const c::Call) -> u32;
    }
    let f = Fixture::new();
    let bytes = f.build();
    let package = Package::decode(&bytes).unwrap();
    assert_eq!(
        package.recipe().module_sha256,
        env!("L400_SERVICE_PACKAGE_LINKED_SHA256")
    );
    f.run("CRTSRVPGM", "SRVPGM(APP/COUNTER) FROMFILE(APP/PACKAGE)")
        .unwrap();
    let digest = contract_digest(package.descriptor()).unwrap();
    f.run(
        "L400BNDSRV",
        &format!("SRVPGM(APP/COUNTER) CONTRACT('{digest}')"),
    )
    .unwrap();
    let d = package.descriptor().clone();
    // SAFETY: explicitly linked fixture routines match repr(C) State and the C
    // ABI header. Package object bytes are associated data and never loaded.
    let registry = unsafe {
        c::registry(
            d.clone(),
            package.payload().to_vec(),
            vec![
                c::Definition {
                    contract: d.exports[0].clone(),
                    entry: fixture_post_v1,
                },
                c::Definition {
                    contract: d.exports[1].clone(),
                    entry: fixture_read_v1,
                },
            ],
            || Ok(State { total: 0, count: 0 }),
        )
    }
    .unwrap();
    assert_eq!(registry.artifact().unwrap(), bytes);
    let b = binder::Binder::new(1, 1, vec![registry]).unwrap();
    let owner = Owner::from_authenticated_parts(
        f.root.path().into(),
        crate::scheduler::SessionId::try_from(f.session.job_id.clone()).unwrap(),
        f.session.peer,
        f.session.context.identity.clone(),
    )
    .unwrap();
    let j = b.open(&owner).unwrap();
    let bound = b.bind(&owner, &j, "APP/COUNTER", &d).unwrap();
    let p = bound.resolve(&d.exports[0]).unwrap();
    let mut wire = [165; 1024];
    let n = b
        .invoke(&owner, &j, &p, &["2", "native  "], &mut wire)
        .unwrap();
    let reply = p.decode_reply(&wire[..n]).unwrap();
    assert_eq!(reply.result.as_deref(), Some("2"));
    assert_eq!(reply.values, vec![(1, "NATIVE  ".into()), (2, "1".into())]);
    if let Ok(dir) = std::env::var("L400_NATIVE_EVIDENCE_DIR") {
        let trace = serde_json::json!({"compiler":"c400c --srvpgm","source_sha256":package.recipe().source_sha256,"module_sha256":package.recipe().module_sha256,"module_size":package.module().len(),"artifact_sha256":crate::spool::digest(&bytes),"contract_sha256":digest,"registered_artifact_exact_match":true,"module_sha256_matches_object_statically_linked_into_test":true,"catalog_create_query_link_plan":"PASS","actual_prelinked_C_reply":{"result":reply.result,"values":reply.values},"catalog_payload_loaded_or_executed_at_runtime":false,"producer_object_statically_linked_before_tests":true});
        fs::write(
            std::path::Path::new(&dir).join("real-c-package-binding-trace.json"),
            serde_json::to_vec_pretty(&trace).unwrap(),
        )
        .unwrap();
    }
    assert_eq!(b.close(&owner, &j).unwrap().len(), 1);
    f.idle();
}

#[cfg(feature = "native-service-language-package-tests")]
#[path = "language_tests.rs"]
mod languages;
