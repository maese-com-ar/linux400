//! Production constructor/STEP exercised with finite private catalog and SQL
//! driver. The separate opt-in native module qualifies own images/libcob only.
//! No installed requests, sockets, Worker/CALL, history, recovery or F09.
use super::*;
use crate::{
    service::{
        Session, PeerCredentials,
        activation::{
            binder::{
                Binder,
                imports::{Graph, Limits, resources::Scope},
            },
        },
    },
    embedded_sql::session as sql,
};
use l400_rpg_frontend::sql::HostType;
use std::{
    fs,
    sync::{Mutex, RwLock},
};
struct Fixture {
    root: tempfile::TempDir,
    session: Session,
}
impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join(".jobs")).unwrap();
        let peer = PeerCredentials {
            pid: std::process::id() as i32,
            uid: unsafe { libc::geteuid() },
            gid: unsafe { libc::getegid() },
        };
        let session = Session::create(root.path(), peer, None).unwrap();
        let f = Self { root, session };
        let lib = f.root.path().join("PRELIM");
        fs::create_dir(&lib).unwrap();
        crate::context::with_context(&f.session.context, || {
            crate::object::catalog_object(&lib, "*LIB", Some("LIB"), None)
        })
        .unwrap();
        f.publish(STEP, &step_artifact().unwrap());
        f
    }
    fn publish(&self, reference: &str, bytes: &[u8]) {
        let path = self.root.path().join(reference);
        fs::write(&path, bytes).unwrap();
        crate::context::with_context(&self.session.context, || {
            crate::object::catalog_object(&path, "*SRVPGM", Some("SRVRES3"), None)
        })
        .unwrap();
    }
    fn prepared(&self) -> Prepared {
        Prepared::capture(self.root.path(), &self.session.context.identity).unwrap()
    }
}
struct Driver {
    state: sql::TransactionState,
    trace: Arc<Mutex<Vec<String>>>,
    unknown: bool,
}
impl sql::Driver for Driver {
    fn backend(&self) -> &str {
        "finite-synthetic-driver-NO-DATABASE"
    }
    fn placeholder(&self, n: usize, _: HostType) -> Result<String, sql::Failure> {
        Ok(format!("${n}"))
    }
    fn execute(&mut self, q: sql::Request<'_>) -> Result<sql::Reply, sql::Failure> {
        assert!(q.query.to_ascii_lowercase().contains("select 37"));
        assert!(q.parameters.is_empty());
        self.trace.lock().unwrap().push(q.query.into());
        if self.unknown {
            self.state = sql::TransactionState::Unknown;
            return Err(sql::Failure::new(
                None,
                sql::Origin::Transport,
                sql::Effect::Unknown,
                "finite unacknowledged statement",
            ));
        }
        Ok(sql::Reply::Rows {
            columns: 1,
            rows: vec![vec![Some("37".into())]],
        })
    }
    fn transaction_state(&self) -> sql::TransactionState {
        self.state
    }
    fn transaction(&mut self, t: sql::Transaction) -> Result<(), sql::Failure> {
        self.trace.lock().unwrap().push(format!("{t:?}"));
        self.state = if t == sql::Transaction::Begin {
            sql::TransactionState::Active
        } else {
            sql::TransactionState::Idle
        };
        Ok(())
    }
}
#[test]
fn production_step_uses_same_session_and_explicit_commit_without_cleanup() {
    let f = Fixture::new();
    let registry = step::registry().unwrap();
    let descriptor = registry.descriptor().clone();
    let binder = Binder::new(2, 4, vec![registry]).unwrap();
    let owner = f.session.resource_owner().unwrap();
    let job = binder.open(&owner).unwrap();
    let lock = RwLock::new(());
    let graph = Graph::link(&binder, &owner, &job, &lock, STEP, &descriptor).unwrap();
    let trace = Arc::new(Mutex::new(vec![]));
    let mut session = sql::Session::new(Driver {
        state: sql::TransactionState::Idle,
        trace: trace.clone(),
        unknown: false,
    });
    session.transaction(sql::Transaction::Begin).unwrap();
    let mut scope = Scope::new(&binder, &owner, &job, &mut session, None).unwrap();
    for mode in ["0", "1", "2"] {
        if mode == "2" {
            scope
                .session()
                .transaction(sql::Transaction::Begin)
                .unwrap();
        }
        let mut out = [165; 512];
        let n = graph
            .invoke_with_resources(
                &mut scope,
                &descriptor.exports[0],
                &[mode, "0.00"],
                Limits {
                    work: 40,
                    calls: 8,
                    depth: 4,
                },
                &mut out,
            )
            .unwrap();
        let reply: crate::service::activation::binder::Reply =
            serde_json::from_slice(&out[..n]).unwrap();
        assert_eq!(reply.result.as_deref(), Some("0"));
        assert_eq!(
            reply.values[0].1,
            if mode == "0" { "37.00" } else { "0.00" }
        );
    }
    assert_eq!(
        scope.session().transaction_state(),
        sql::TransactionState::Idle
    );
    assert_eq!(trace.lock().unwrap().len(), 5);
    drop(scope);
    assert_eq!(trace.lock().unwrap().len(), 5);
}
#[test]
fn production_step_propagates_unknown_and_never_replays_or_copies_output() {
    let f = Fixture::new();
    let registry = step::registry().unwrap();
    let descriptor = registry.descriptor().clone();
    let binder = Binder::new(2, 4, vec![registry]).unwrap();
    let owner = f.session.resource_owner().unwrap();
    let job = binder.open(&owner).unwrap();
    let lock = RwLock::new(());
    let graph = Graph::link(&binder, &owner, &job, &lock, STEP, &descriptor).unwrap();
    let trace = Arc::new(Mutex::new(vec![]));
    let mut session = sql::Session::new(Driver {
        state: sql::TransactionState::Active,
        trace: trace.clone(),
        unknown: true,
    });
    let mut scope = Scope::new(&binder, &owner, &job, &mut session, None).unwrap();
    for _ in 0..2 {
        let mut out = [165; 512];
        assert!(
            graph
                .invoke_with_resources(
                    &mut scope,
                    &descriptor.exports[0],
                    &["0", "9.00"],
                    Limits {
                        work: 40,
                        calls: 8,
                        depth: 4
                    },
                    &mut out
                )
                .is_err()
        );
        assert_eq!(out, [165; 512]);
    }
    assert_eq!(trace.lock().unwrap().len(), 1);
}
#[test]
fn common_contracts_bind_actual_step_objid_and_content_not_synthetic_pins() {
    let f = Fixture::new();
    let p = f.prepared();
    let id = crate::service::filesystem::object_id(&f.root.path().join(STEP)).unwrap();
    assert!(!id.is_empty() && id.bytes().all(|b| b.is_ascii_graphic()));
    let pin = &p.c().profile.imports[0];
    assert_eq!(pin.object_id, id);
    assert_eq!(
        pin.artifact_sha256,
        crate::spool::digest(&step_artifact().unwrap())
    );
    assert_eq!(p.c().profile, p.rpg().profile);
    assert_eq!(p.c().profile, p.cobol().profile);
    assert_eq!(p.c().descriptor.exports, p.rpg().descriptor.exports);
    assert_eq!(p.c().descriptor.exports, p.cobol().descriptor.exports);
    assert!(p.c().requirements.display.is_none());
    fs::write(f.root.path().join(STEP), b"changed").unwrap();
    assert!(p.step.verify().is_err());
    assert!(Prepared::capture(f.root.path(), &f.session.context.identity).is_err());
}
#[test]
fn step_objid_replacement_and_library_replacement_fail_without_rebinding() {
    let f = Fixture::new();
    let p = f.prepared();
    let old = p.step.object_id.clone();
    fs::remove_file(f.root.path().join(STEP)).unwrap();
    f.publish(STEP, &step_artifact().unwrap());
    let new = f.prepared();
    assert_ne!(old, new.step.object_id);
    assert!(p.step.verify().is_err());
    fs::rename(f.root.path().join("PRELIM"), f.root.path().join("OLDLIB")).unwrap();
    let lib = f.root.path().join("PRELIM");
    fs::create_dir(&lib).unwrap();
    crate::context::with_context(&f.session.context, || {
        crate::object::catalog_object(&lib, "*LIB", Some("LIB"), None)
    })
    .unwrap();
    fs::rename(f.root.path().join("OLDLIB/STEP"), f.root.path().join(STEP)).unwrap();
    assert!(new.step.verify().is_err());
}
#[test]
#[cfg(feature = "native-service-resource-cobol-image-tests")]
fn own_sources_build_and_inspect_all_languages_without_mapping_then_form_reviewed_host_set() {
    let f = Fixture::new();
    let p = f.prepared();
    let workspace = tempfile::tempdir().unwrap();
    let rustc = PathBuf::from(std::env::var_os("RUSTC").unwrap());
    let frontend = PathBuf::from(
        std::env::var_os("L400_RESOURCE_RPG_FRONTEND")
            .expect("exact cargo test compiler-artifact required"),
    );
    let sha = crate::storage::file_checksum(&frontend).unwrap();
    let cobc = PathBuf::from(std::env::var_os("COBC").unwrap());
    let tools = build::tool::Tools {
        includes: &[],
        cobc: Some(&cobc),
        native: Some(compiler::image::RpgImageTools {
            rustc: &rustc,
            frontend: &frontend,
            dependencies: frontend.parent().unwrap(),
            frontend_sha256: &sha,
        }),
    };
    let built = p.compile(workspace.path(), &tools).unwrap();
    assert_eq!(built.c().package().config(), p.c());
    assert_eq!(built.rpg().package().config(), p.rpg());
    built.cobol().package().validate_against(p.cobol()).unwrap();
    // Review of these exact fixed own sources, generated ABI3 shims, exclusive
    // producer staging and inspected outputs. No arbitrary file/hash approval.
    let c = unsafe {
        crate::service::activation::binder::image::resources::Approval::reviewed_project_build(
            built.c().receipt().clone(),
        )
    }
    .unwrap();
    let rpg = unsafe {
        crate::service::activation::binder::image::resources::rpg::Approval::reviewed_project_build(
            built.rpg().receipt().clone(),
        )
    }
    .unwrap();
    let names = built
        .rpg()
        .receipt()
        .manifest
        .runtime
        .needed
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>();
    let modules =
        crate::service::activation::binder::image::runtime::capture_closure(&names).unwrap();
    // Existing GNU process runtime closure only, inspected origins/SONAME/hash,
    // dependencies. No dlopen, other process or /proc reads, no runtime init.
    for m in &modules {
        assert!(
            m.path.starts_with("/usr/lib")
                || m.path
                    .starts_with("/workspace/.linux400-env/sysroot/usr/lib")
        );
        assert!(crate::compiler::rpg_descriptor::sha256_text(&m.sha256));
    }
    let runtime = unsafe {
        crate::service::activation::binder::image::runtime::Approval::reviewed_resident_modules(
            modules.clone(),
        )
    }
    .unwrap();
    let reviews = Reviews::new(c, rpg, runtime);
    let declarations = built.declarations(&reviews).unwrap();
    let report = built.report();
    if let Some(dir) = std::env::var_os("L400_NATIVE_EVIDENCE_DIR") {
        fs::write(
            PathBuf::from(&dir).join("concrete-built.json"),
            serde_json::to_vec_pretty(&report).unwrap(),
        )
        .unwrap();
        fs::write(
            PathBuf::from(&dir).join("reviewed-rpg-runtime.json"),
            serde_json::to_vec_pretty(&modules).unwrap(),
        )
        .unwrap();
        for (name, bytes) in [
            ("c", built.c().image()),
            ("rpg", built.rpg().image()),
            ("cobol", built.cobol().image()),
        ] {
            let dest = workspace.path().join(format!("{name}.so"));
            fs::write(&dest, bytes).unwrap();
            let r = std::process::Command::new("readelf")
                .args(["-hW", "-dW", "-rW", "-Ws"])
                .arg(&dest)
                .output()
                .unwrap();
            assert!(r.status.success());
            fs::write(
                PathBuf::from(&dir).join(format!("reviewed-{name}-elf.txt")),
                r.stdout,
            )
            .unwrap();
        }
    }
    assert!(
        catalog::Pin::capture(
            f.root.path(),
            &f.session.context.identity,
            C_ROOT,
            &declarations.c
        )
        .is_err()
    );
    f.publish(C_ROOT, &declarations.c);
    f.publish(RPG_ROOT, &declarations.rpg);
    let host = built.into_host_set(reviews).unwrap();
    if let Some(dir) = std::env::var_os("L400_NATIVE_EVIDENCE_DIR") {
        let evidence = serde_json::json!({"c_program":host.c_program,"rpg_program":host.rpg_program,"namespace_isolated":true,"native_images_loaded":false,"runtime_initialized":false,"references":[STEP,C_ROOT,RPG_ROOT],"object_ids_captured_from_xattrs":true});
        fs::write(
            PathBuf::from(dir).join("concrete-host-set.json"),
            serde_json::to_vec_pretty(&evidence).unwrap(),
        )
        .unwrap();
    }
    assert_eq!(
        host.c_program.root.object_id,
        crate::service::filesystem::object_id(&f.root.path().join(C_ROOT)).unwrap()
    );
    assert_eq!(
        host.rpg_program.root.object_id,
        crate::service::filesystem::object_id(&f.root.path().join(RPG_ROOT)).unwrap()
    );
    let other = tempfile::tempdir().unwrap();
    assert!(host.embedding.open(other.path()).is_err());
    let bound = host.embedding.open(f.root.path()).unwrap();
    let lock = RwLock::new(());
    // Metadata-only existing administrative gates, no start()/provision/load.
    assert_eq!(
        bound
            .provider
            .revoke(&f.session, STEP, &lock)
            .unwrap()
            .epoch,
        0
    );
    for reference in [STEP, C_ROOT, RPG_ROOT] {
        assert_eq!(
            bound
                .provider
                .admit(&f.session, reference, &lock)
                .unwrap()
                .epoch,
            1
        );
    }
    assert!(bound.finish(true).is_ok());
    let second = host.embedding.open(f.root.path()).unwrap();
    assert!(second.provider.contains(STEP));
    assert_eq!(
        second
            .provider
            .revoke(&f.session, STEP, &lock)
            .unwrap()
            .epoch,
        2
    );
    assert!(second.finish(true).is_ok());
    fs::write(f.root.path().join(STEP), b"changed source metadata").unwrap();
    assert!(host.embedding.open(f.root.path()).is_err());
}

#[test]
fn production_step_rejects_old_fixture_modes_without_sending_sql() {
    let f = Fixture::new();
    let registry = step::registry().unwrap();
    let descriptor = registry.descriptor().clone();
    let binder = Binder::new(1, 2, vec![registry]).unwrap();
    let owner = f.session.resource_owner().unwrap();
    let job = binder.open(&owner).unwrap();
    let lock = RwLock::new(());
    let graph = Graph::link(&binder, &owner, &job, &lock, STEP, &descriptor).unwrap();
    let trace = Arc::new(Mutex::new(vec![]));
    let mut session = sql::Session::new(Driver {
        state: sql::TransactionState::Active,
        trace: trace.clone(),
        unknown: false,
    });
    let mut scope = Scope::new(&binder, &owner, &job, &mut session, None).unwrap();
    let mut out = [165; 512];
    assert!(
        graph
            .invoke_with_resources(
                &mut scope,
                &descriptor.exports[0],
                &["4", "7.00"],
                Limits {
                    work: 40,
                    calls: 8,
                    depth: 4
                },
                &mut out
            )
            .is_err()
    );
    assert_eq!(out, [165; 512]);
    assert!(trace.lock().unwrap().is_empty());
    assert_eq!(
        scope.session().transaction_state(),
        sql::TransactionState::Active
    );
}

#[cfg(feature = "native-service-resource-cobol-image-tests")]
#[path = "native_tests.rs"]
mod native;
