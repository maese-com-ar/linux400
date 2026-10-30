//! Actual scoped review -> catalog -> admission -> native registration/lifecycle.
//! Own sources only, synthetic SQL port, no installed request/Worker/CALL/history.
use super::super::admission::Candidate;
use super::*;
use crate::{
    compiler::service::{image::RpgImageTools, resources as build},
    service::{
        activation::binder::{cobol, image::resources as images},
        own_services::{Job, Program, ReviewedEmbedding, ReviewedServices, ScopedReviews},
    },
};
use std::{path::PathBuf, sync::atomic::AtomicUsize};
#[derive(Clone, Copy)]
enum Language {
    C,
    Rpg,
    Cobol,
}
#[derive(Clone)]
struct Metadata {
    root: Vec<u8>,
    leaf: Vec<u8>,
    program: Program,
    args: Vec<String>,
}
unsafe extern "C" {
    fn cob_is_initialized() -> i32;
    fn cob_init(argc: i32, argv: *mut *mut std::ffi::c_char);
    fn cob_tidy() -> i32;
}
fn leaf(export: Export) -> Candidate {
    Candidate::rust("APP/STEP".into(), "step-id".into(), move || {
        mixed::rust_registry(
            descriptor(
                "STEP".into(),
                "own-reviewed-embedding-step".into(),
                vec![export.clone()],
            ),
            profile(vec![]),
            Requirements {
                cl: false,
                sql: true,
                display: None,
            },
            b"own linked SQL step".to_vec(),
            ed::leaf::<mixed::State>,
            || Ok(ed::state()),
        )
    })
    .unwrap()
}
fn fixed(i: &mut Import, c: &Candidate) {
    i.service = "APP/STEP".into();
    i.object_id = "step-id".into();
    i.artifact_sha256 = crate::spool::digest(c.artifact());
}
fn construct(
    language: Language,
    metadata: &Mutex<Option<Metadata>>,
    rotate_cobol: bool,
) -> ScopedReviews {
    let req = Requirements {
        cl: false,
        sql: true,
        display: None,
    };
    let (root, step, export, args, scope) = match language {
        Language::C => {
            let mut c = build::tests::config();
            c.requirements = req;
            let step = leaf(c.profile.imports[0].export.clone());
            fixed(&mut c.profile.imports[0], &step);
            let files = tempfile::tempdir().unwrap();
            for n in ["compile", "image"] {
                fs::create_dir(files.path().join(n)).unwrap();
            }
            let source = include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/src/compiler/service/resources/fixture.c"
            ));
            fs::write(files.path().join("own.c"), source).unwrap();
            let p = build::compile_c(
                &c,
                &files.path().join("own.c"),
                &[],
                &files.path().join("compile"),
            )
            .unwrap();
            let b = build::native_image::build(&p, &files.path().join("image")).unwrap();
            // SAFETY: exact fixed own source above, own reviewed generated shim and compiler
            // output; cooperative ABI3, source/toolchain/ancestry reviewed, not a hash claim.
            let review =
                unsafe { images::Approval::reviewed_project_build(b.receipt.clone()) }.unwrap();
            let bundle = build::native_image::Bundle::new(&p, b).unwrap();
            let export = c.descriptor.exports[0].name.clone();
            let root =
                Candidate::c("APP/ROOT".into(), "root-id".into(), review, bundle, c).unwrap();
            (root, step, export, vec!["0".into()], None)
        }
        Language::Rpg => {
            use images::rpg::tests as own;
            let mut c = own::config(req);
            let step = leaf(c.profile.imports[0].export.clone());
            fixed(&mut c.profile.imports[0], &step);
            let files = tempfile::tempdir().unwrap();
            for n in ["compile", "image"] {
                fs::create_dir(files.path().join(n)).unwrap();
            }
            fs::write(files.path().join("own.rpgle"), own::SOURCE).unwrap();
            let rustc = PathBuf::from(std::env::var_os("RUSTC").unwrap());
            let front = PathBuf::from(
                std::env::var_os("L400_RESOURCE_RPG_FRONTEND").expect("qualified exact frontend"),
            );
            let sha = crate::storage::file_checksum(&front).unwrap();
            let tools = RpgImageTools {
                rustc: &rustc,
                frontend: &front,
                dependencies: front.parent().unwrap(),
                frontend_sha256: &sha,
            };
            let p = build::rpg::compile(
                &c,
                &files.path().join("own.rpgle"),
                &files.path().join("compile"),
                &tools,
            )
            .unwrap();
            let b = build::rpg::image::build(&p, &files.path().join("image"), &tools).unwrap();
            let bundle = build::rpg::image::Bundle::new(&p, b).unwrap();
            let resident = own::runtime(&bundle);
            // SAFETY: exact own RPG-FREE1 fixture, own frontend emission/object/bridge;
            // reviewed runtime closure and ABI3 pointers/lifetimes, no arbitrary code.
            let review =
                unsafe { images::rpg::Approval::reviewed_project_build(bundle.receipt().clone()) }
                    .unwrap();
            let root = Candidate::rpg(
                "APP/ROOT".into(),
                "root-id".into(),
                review,
                resident,
                bundle,
                c,
            )
            .unwrap();
            (
                root,
                step,
                "RUN".into(),
                vec!["0".into(), "0.00".into(), "*OFF".into(), "before  ".into()],
                None,
            )
        }
        Language::Cobol => {
            use images::cobol::tests as own;
            let mut c = own::config(req);
            let step = leaf(c.profile.imports[0].export.clone());
            fixed(&mut c.profile.imports[0], &step);
            let (_files, bundle) = own::construct(&c, own::SOURCE);
            let resident = own::runtime(&bundle);
            // SAFETY: linked existing libcob ops, exclusive owning thread, all users
            // coordinated by this explicit scope; exact own IS INITIAL source/shims.
            let mut scope = unsafe {
                cobol::Runtime::initialize(cobol::RuntimeOps {
                    initialized: cob_is_initialized,
                    init: cob_init,
                    tidy: cob_tidy,
                })
            }
            .unwrap();
            let review = unsafe {
                images::cobol::Approval::reviewed_project_build(bundle.receipt().clone())
            }
            .unwrap();
            let root = Candidate::cobol(
                "APP/ROOT".into(),
                "root-id".into(),
                review,
                resident,
                &scope,
                bundle,
                c,
            )
            .unwrap();
            if rotate_cobol {
                scope.close().unwrap();
                scope = unsafe {
                    cobol::Runtime::initialize(cobol::RuntimeOps {
                        initialized: cob_is_initialized,
                        init: cob_init,
                        tidy: cob_tidy,
                    })
                }
                .unwrap();
            }
            (
                root,
                step,
                "RUN".into(),
                vec!["0".into(), "0.00".into(), "*OFF".into(), "before  ".into()],
                Some(scope),
            )
        }
    };
    let program = Program::from_service(
        "APP/ROOT".into(),
        "root-id".into(),
        root.artifact(),
        &export,
    )
    .unwrap();
    let data = Metadata {
        root: root.artifact().to_vec(),
        leaf: step.artifact().to_vec(),
        program,
        args,
    };
    if let Some(evidence) = std::env::var_os("L400_NATIVE_EVIDENCE_DIR") {
        let digest = crate::spool::digest(&data.root);
        fs::write(PathBuf::from(evidence).join(format!("embedding-artifact-{}.json",&digest[..16])),serde_json::to_vec_pretty(&serde_json::json!({"root_artifact_sha256":digest,"step_artifact_sha256":crate::spool::digest(&data.leaf),"program_sha256":crate::spool::digest(&data.program.bytes().unwrap()),"language":match language{Language::C=>"C/cc",Language::Rpg=>"RPG-FREE1/own frontend/rustc",Language::Cobol=>"IS INITIAL/GnuCOBOL3.2"},"sql":"synthetic port only","installed":false})).unwrap()).unwrap();
    }
    *metadata.lock().unwrap() = Some(data);
    let services = ReviewedServices::new(vec![root, step]).unwrap();
    match scope {
        Some(r) => ScopedReviews::with_cobol_runtime(services, r),
        None => ScopedReviews::new(services),
    }
}
fn run(language: Language) {
    let mut f = Fixture::new();
    let metadata = Arc::new(Mutex::new(None));
    let received = metadata.clone();
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = calls.clone();
    let embedding = Arc::new(ReviewedEmbedding::new(move || {
        observed.fetch_add(1, Ordering::Relaxed);
        Ok(construct(language, &received, false))
    }));
    f.session_mut(0).own_embedding = Some(embedding.clone());
    let mut job = Job::for_channel();
    assert_eq!(calls.load(Ordering::Relaxed), 0);
    assert!(f.session(0).own_services.is_none());
    job.prepare_embedding(f.session_mut(0)).unwrap();
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    let data = metadata.lock().unwrap().clone().unwrap();
    install(&f, "ROOT", "root-id", &data.root);
    install(&f, "STEP", "step-id", &data.leaf);
    let lock = Arc::new(RwLock::new(()));
    let o = f.owner(0);
    let trace = attach_port(f.session_mut(0), &o);
    // Synthetic catalog *PGM only; no filesystem publication/journal handler.
    install(&f, "ENTRY", "program-id", &data.program.bytes().unwrap());
    let path = f.root.path().join("APP/ENTRY");
    xattr::set(&path, "user.l400.objtype", b"*PGM").unwrap();
    xattr::set(&path, object::L400_OBJATTR_ATTR, b"RSPGM3").unwrap();
    let selected = crate::service::own_services::select(f.session(0), &["PGM(APP/ENTRY)".into()])
        .unwrap()
        .unwrap();
    assert_eq!(selected.program, data.program);
    let denied = job.invoke(f.session_mut(0), &data.program, &data.args, lock.clone());
    assert!(denied.is_err());
    assert!(trace.lock().unwrap().is_empty());
    let provider = embedding.metadata_provider(f.root.path()).unwrap().unwrap();
    // Separate administrator job borrows only reviewed metadata, never state/SQL
    // or libcob ownership. No second factory/init is needed for admission.
    f.session_mut(1).own_services = Some(provider.clone());
    for n in ["ROOT", "STEP"] {
        f.rights(&format!("APP/{n}"), L400Authority::All);
        provider
            .admit(f.session(1), &format!("APP/{n}"), &lock)
            .unwrap();
        f.rights(&format!("APP/{n}"), L400Authority::Use);
    }
    f.session_mut(1).own_services = None;
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    let first = job.invoke(f.session_mut(0), &data.program, &data.args, lock.clone());
    let second = job.invoke(f.session_mut(0), &data.program, &data.args, lock.clone());
    // Always retire before assertions on native output: explicit states -> images
    // -> owning Runtime; Drop never tidies or replays on an assertion failure.
    let native_count = if matches!(language, Language::Rpg | Language::Cobol) {
        let mut count = data.program.clone();
        count.root.export = mixed::Manifest::decode(&data.root)
            .unwrap()
            .descriptor
            .exports
            .into_iter()
            .find(|e| e.name == "COUNT")
            .unwrap();
        Some(job.invoke(f.session_mut(0), &count, &[], lock.clone()))
    } else {
        None
    };
    if matches!(language, Language::Cobol) {
        assert_eq!(unsafe { cob_is_initialized() }, 1);
        assert!(
            unsafe {
                cobol::Runtime::initialize(cobol::RuntimeOps {
                    initialized: cob_is_initialized,
                    init: cob_init,
                    tidy: cob_tidy,
                })
            }
            .is_err()
        );
    }
    let done = job.finish().unwrap();
    assert!(done.teardown.succeeded(), "{:?}", done.teardown);
    assert_eq!(done.teardown.states_attempted, 2);
    assert_eq!(done.teardown.images_attempted, 1);
    assert!(job.finish().is_none());
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    let a: Reply = serde_json::from_str(&first.unwrap()).unwrap();
    let b: Reply = serde_json::from_str(&second.unwrap()).unwrap();
    assert_eq!(a.result.as_deref(), Some("1"));
    assert_eq!(b.result.as_deref(), Some("2"));
    if let Some(n) = native_count {
        let count: Reply = serde_json::from_str(&n.unwrap()).unwrap();
        assert_eq!(count.result.as_deref(), Some("2"));
        assert!(a.values.contains(&(2, "*ON".into())));
    }
    assert!(a.values.contains(&(1, "37.00".into())));
    assert_eq!(
        trace
            .lock()
            .unwrap()
            .iter()
            .filter(|(r, _)| matches!(r.operation, wire::Op::Status))
            .count(),
        1
    );
    let n = trace.lock().unwrap().len();
    assert!(
        job.invoke(f.session_mut(0), &data.program, &data.args, lock)
            .is_err()
    );
    assert_eq!(trace.lock().unwrap().len(), n);
    if matches!(language, Language::Cobol) {
        assert_eq!(unsafe { cob_is_initialized() }, 0);
    }
}
#[test]
fn own_c_embedding_catalog_admission_and_explicit_retirement() {
    run(Language::C)
}
#[test]
fn own_rpg_embedding_catalog_admission_and_explicit_retirement() {
    run(Language::Rpg)
}
#[test]
fn own_cobol_embedding_catalog_admission_and_libcob_retirement() {
    run(Language::Cobol)
}
#[test]
fn failed_factory_is_not_recreated_or_sent_to_sql() {
    let mut f = Fixture::new();
    let count = Arc::new(AtomicUsize::new(0));
    let observed = count.clone();
    f.session_mut(0).own_embedding = Some(Arc::new(ReviewedEmbedding::new(move || {
        observed.fetch_add(1, Ordering::Relaxed);
        Err(Error::Unavailable)
    })));
    let o = f.owner(0);
    let trace = attach_port(f.session_mut(0), &o);
    let mut job = Job::for_channel();
    assert!(job.prepare_embedding(f.session_mut(0)).is_err());
    assert!(job.prepare_embedding(f.session_mut(0)).is_err());
    assert_eq!(count.load(Ordering::Relaxed), 1);
    assert!(trace.lock().unwrap().is_empty());
    assert!(job.finish().is_none());
}
#[test]
fn cobol_candidate_cannot_adopt_a_new_runtime_generation() {
    let mut f = Fixture::new();
    let metadata = Arc::new(Mutex::new(None));
    f.session_mut(0).own_embedding = Some(Arc::new(ReviewedEmbedding::new(move || {
        Ok(construct(Language::Cobol, &metadata, true))
    })));
    let o = f.owner(0);
    let trace = attach_port(f.session_mut(0), &o);
    let mut job = Job::for_channel();
    assert!(job.prepare_embedding(f.session_mut(0)).is_err());
    assert!(f.session(0).own_services.is_none());
    assert!(trace.lock().unwrap().is_empty());
    assert_eq!(unsafe { cob_is_initialized() }, 0);
    assert!(job.prepare_embedding(f.session_mut(0)).is_err());
}
#[test]
fn exact_reviewed_set_retains_admission_across_jobs_and_revocation_is_shared() {
    let mut f = Fixture::new();
    let calls = Arc::new(AtomicUsize::new(0));
    let captured = Arc::new(Mutex::new(None));
    let out = captured.clone();
    let count = calls.clone();
    let embedding = Arc::new(ReviewedEmbedding::new(move || {
        count.fetch_add(1, Ordering::Relaxed);
        let candidate = Candidate::rust("APP/LINKED".into(), "linked-id".into(), || {
            Ok(reg("LINKED", vec![], 1, false))
        })
        .unwrap();
        *out.lock().unwrap() = Some(candidate.artifact().to_vec());
        Ok(ScopedReviews::new(
            ReviewedServices::new(vec![candidate]).unwrap(),
        ))
    }));
    f.session_mut(0).own_embedding = Some(embedding.clone());
    f.session_mut(1).own_embedding = Some(embedding);
    let mut a = Job::for_channel();
    let mut b = Job::for_channel();
    a.prepare_embedding(f.session_mut(0)).unwrap();
    let bytes = captured.lock().unwrap().clone().unwrap();
    install(&f, "LINKED", "linked-id", &bytes);
    let p = Program::from_service("APP/LINKED".into(), "linked-id".into(), &bytes, "RUN").unwrap();
    let lock = Arc::new(RwLock::new(()));
    f.rights("APP/LINKED", L400Authority::All);
    f.session(0)
        .own_services
        .as_ref()
        .unwrap()
        .admit(f.session(0), "APP/LINKED", &lock)
        .unwrap();
    f.rights("APP/LINKED", L400Authority::Use);
    b.prepare_embedding(f.session_mut(1)).unwrap();
    let o = f.owner(0);
    let ta = attach_port(f.session_mut(0), &o);
    let o = f.owner(1);
    let tb = attach_port(f.session_mut(1), &o);
    for _ in 0..2 {
        a.invoke(f.session_mut(0), &p, &["0".into()], lock.clone())
            .unwrap();
    }
    let r: Reply = serde_json::from_str(
        &b.invoke(f.session_mut(1), &p, &["0".into()], lock.clone())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(r.result.as_deref(), Some("1"));
    assert_eq!(calls.load(Ordering::Relaxed), 2);
    f.rights("APP/LINKED", L400Authority::All);
    f.session(0)
        .own_services
        .as_ref()
        .unwrap()
        .revoke(f.session(0), "APP/LINKED", &lock)
        .unwrap();
    f.rights("APP/LINKED", L400Authority::Use);
    let before = (ta.lock().unwrap().len(), tb.lock().unwrap().len());
    assert!(
        a.invoke(f.session_mut(0), &p, &["0".into()], lock.clone())
            .is_err()
    );
    assert!(b.invoke(f.session_mut(1), &p, &["0".into()], lock).is_err());
    assert_eq!(before, (ta.lock().unwrap().len(), tb.lock().unwrap().len()));
    assert!(a.finish().unwrap().teardown.succeeded());
    assert!(b.finish().unwrap().teardown.succeeded());
}

#[test]
fn absent_admission_command_never_starts_the_review_factory() {
    let mut f = Fixture::new();
    let count = Arc::new(AtomicUsize::new(0));
    let seen = count.clone();
    f.session_mut(0).own_embedding = Some(Arc::new(ReviewedEmbedding::new(move || {
        seen.fetch_add(1, Ordering::Relaxed);
        Err(Error::Unavailable)
    })));
    let mut job = Job::for_channel();
    let request = crate::service::Request {
        version: 1,
        command: "L400BNDSRV".into(),
        arguments: vec!["ACTION(*ADMIT)".into(), "SRVPGM(APP/MISSING)".into()],
        structured: true,
    };
    assert!(
        crate::service::own_services::prepare_admission_embedding(
            &mut job,
            f.session_mut(0),
            &request,
            &RwLock::new(()),
            None
        )
        .is_err()
    );
    assert_eq!(count.load(Ordering::Relaxed), 0);
    assert!(f.session(0).own_services.is_none());
    assert!(f.session(0).database.is_none());
}
