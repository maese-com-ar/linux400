//! Own exact build.rs-linked GnuCOBOL bodies; finite synthetic retained-job data.
//! No installed dispatcher, engine, sockets, history, termination or recovery.
use super::super::host::admission::Candidate;
use super::*;
use crate::{
    auth::L400Authority,
    cobol_records::tests::entry_fixture,
    object,
    service::{
        Session,
        activation::{
            binder::{Reply, cobol::RuntimeOps},
            tests::Fixture,
        },
        own_services::{
            Job, Program as Application, ReviewedEmbedding, ReviewedServices, ScopedReviews,
        },
    },
};
use std::{
    fs,
    sync::{Mutex, RwLock},
};
unsafe extern "C" {
    fn cob_is_initialized() -> i32;
    fn cob_init(argc: i32, argv: *mut *mut std::ffi::c_char);
    fn cob_tidy() -> i32;
    fn SCANSQL(ctx: *const *mut Context2) -> i32;
    fn EDITSQL(ctx: *const *mut Context2) -> i32;
}
fn program(name: &str) -> Program {
    let (source, config) = if name == "SCAN" {
        (
            include_str!(
                "../../../../../../../../cob400_compiler/tests/record_programs/scansql.cob"
            ),
            include_bytes!(
                "../../../../../../../../cob400_compiler/tests/record_programs/scansql.json"
            )
            .as_slice(),
        )
    } else {
        (
            include_str!(
                "../../../../../../../../cob400_compiler/tests/record_programs/editsql.cob"
            ),
            include_bytes!(
                "../../../../../../../../cob400_compiler/tests/record_programs/editsql.json"
            )
            .as_slice(),
        )
    };
    Program::compile(
        source,
        l400_rpg_frontend::cobol_records::Config::decode(config).unwrap(),
    )
    .unwrap()
}
fn descriptor(name: &str) -> Descriptor {
    super::super::descriptor(
        name.into(),
        "own-linked-context2-fixture".into(),
        vec![Export {
            name: "RUN".into(),
            native_symbol: format!(
                "own_context2_{}",
                if name == "SCAN" { "scansql" } else { "editsql" }
            ),
            semantic_version: 1,
            parameters: vec![],
            result: Some(Scalar::Int16),
            context: CONTEXT.into(),
        }],
    )
}
fn payload(name: &str) -> Vec<u8> {
    fs::read(if name == "SCAN" {
        env!("L400_CONTEXT2_SCANSQL_MODULE")
    } else {
        env!("L400_CONTEXT2_EDITSQL_MODULE")
    })
    .unwrap()
}
fn runtime() -> Result<Runtime, ActivationError> {
    // SAFETY: reviewed existing libcob, all users serialized by managed scope.
    unsafe {
        Runtime::initialize(RuntimeOps {
            initialized: cob_is_initialized,
            init: cob_init,
            tidy: cob_tidy,
        })
    }
}
#[derive(Clone)]
struct Metadata {
    root: Vec<u8>,
    application: Application,
    scan: Vec<u8>,
    edit: Vec<u8>,
    edit_pgm: Application,
}
fn root_entry(
    _: &mut (),
    args: &mut Arguments<'_>,
    context: &mut Context<'_, '_, mixed::State>,
) -> Result<Option<String>, String> {
    let alias = match args.get(0)? {
        "0" => "SCAN",
        "1" => "EDIT",
        _ => return Err("Own application requires scan0 or edit1".into()),
    };
    let mut reply = None;
    context.invoke(alias, &[], |r| reply = Some(r))?;
    reply
        .ok_or_else(|| "No accepted Context2 reply".into())
        .map(|r| r.result)
}
fn root_candidate(scan: &Candidate, edit: &Candidate) -> Result<Candidate, ActivationError> {
    let imports = [("SCAN", scan, "scan-id"), ("EDIT", edit, "edit-id")]
        .into_iter()
        .map(|(alias, c, id)| Import {
            alias: alias.into(),
            service: format!("APP/{alias}"),
            object_id: id.into(),
            artifact_sha256: crate::spool::digest(c.artifact()),
            export: mixed::Manifest::decode(c.artifact())
                .unwrap()
                .descriptor
                .exports[0]
                .clone(),
        })
        .collect::<Vec<_>>();
    Candidate::rust("APP/CONTROL".into(), "control-id".into(), move || {
        mixed::rust_registry(
            super::super::descriptor(
                "CONTROL".into(),
                "own-context2-application".into(),
                vec![Export {
                    name: "RUN".into(),
                    native_symbol: "own_context2_application_v1".into(),
                    semantic_version: 1,
                    parameters: vec![crate::service::activation::binder::Parameter {
                        name: "MODE".into(),
                        mode: crate::service::activation::binder::Mode::Value,
                        scalar: Scalar::Int16,
                    }],
                    result: Some(Scalar::Int16),
                    context: CONTEXT.into(),
                }],
            ),
            profile(imports.clone()),
            Requirements {
                cl: false,
                sql: true,
                display: None,
            },
            b"own reviewed Rust caller with exact Context2 imports".to_vec(),
            root_entry,
            || Ok(()),
        )
    })
}
fn factory(metadata: &Mutex<Option<Metadata>>) -> Result<ScopedReviews, ActivationError> {
    descriptor("SCAN").validate()?;
    descriptor("EDIT").validate()?;
    let mut runtime = runtime()?;
    let result = (|| {
        // SAFETY: ONLY exact own modules linked by build.rs from the fixed sources
        // above + reviewed generated Context2 bridges. Bytes, ABI and entry match;
        // no symbol lookup or review from client/hash/fixture flags occurs.
        let scan = unsafe {
            Candidate::linked_context2(
                "APP/SCAN".into(),
                "scan-id".into(),
                &runtime,
                descriptor("SCAN"),
                payload("SCAN"),
                program("SCAN"),
                SCANSQL,
            )
        }?;
        let edit = unsafe {
            Candidate::linked_context2(
                "APP/EDIT".into(),
                "edit-id".into(),
                &runtime,
                descriptor("EDIT"),
                payload("EDIT"),
                program("EDIT"),
                EDITSQL,
            )
        }?;
        let root = root_candidate(&scan, &edit)?;
        *metadata.lock().unwrap() = Some(Metadata {
            root: root.artifact().into(),
            application: Application::from_service(
                "APP/CONTROL".into(),
                "control-id".into(),
                root.artifact(),
                "RUN",
            )?,
            scan: scan.artifact().into(),
            edit: edit.artifact().into(),
            edit_pgm: Application::from_service(
                "APP/EDIT".into(),
                "edit-id".into(),
                edit.artifact(),
                "RUN",
            )?,
        });
        ReviewedServices::new(vec![root, scan, edit])
    })();
    match result {
        Ok(services) => Ok(ScopedReviews::with_cobol_runtime(services, runtime)),
        Err(e) => {
            runtime.close()?;
            Err(e)
        }
    }
}
fn install(f: &Fixture, name: &str, id: &str, bytes: &[u8]) {
    let base = f.root.path().join("APP/COUNTER");
    let path = f.root.path().join("APP").join(name);
    fs::write(&path, bytes).unwrap();
    for key in xattr::list(&base).unwrap() {
        xattr::set(&path, &key, &xattr::get(&base, &key).unwrap().unwrap()).unwrap();
    }
    xattr::set(&path, object::L400_ID_ATTR, id.as_bytes()).unwrap();
    xattr::set(&path, object::L400_OBJATTR_ATTR, b"SRVRES3").unwrap();
}
fn attach(session: &mut Session) -> entry_fixture::View {
    assert!(
        session.interactive_log.is_none() && session.database.is_none() && session.batch.is_none()
    );
    let (port, view) = entry_fixture::port(crate::data::ResourceBinding {
        uid: session.peer.uid,
        job_id: session.job_id.clone(),
        dialect: crate::data::ResourceDialect::PostgreSqlJobV1,
    });
    session.database = Some(port);
    view
}
fn setup() -> (Fixture, Job, Metadata, entry_fixture::View, Arc<RwLock<()>>) {
    let mut f = Fixture::new();
    let metadata = Arc::new(Mutex::new(None));
    let data = metadata.clone();
    let embedding = Arc::new(ReviewedEmbedding::new(move || factory(&data)));
    f.session_mut(0).own_embedding = Some(embedding);
    let mut job = Job::for_channel();
    job.prepare_embedding(f.session_mut(0)).unwrap();
    let data = metadata.lock().unwrap().clone().unwrap();
    install(&f, "CONTROL", "control-id", &data.root);
    install(&f, "SCAN", "scan-id", &data.scan);
    install(&f, "EDIT", "edit-id", &data.edit);
    let view = attach(f.session_mut(0));
    (f, job, data, view, Arc::new(RwLock::new(())))
}
fn admit(f: &mut Fixture, lock: &RwLock<()>) {
    let provider = f.session(0).own_services.clone().unwrap();
    f.session_mut(1).own_services = Some(provider.clone());
    for name in ["CONTROL", "SCAN", "EDIT"] {
        f.rights(&format!("APP/{name}"), L400Authority::All);
        provider
            .admit(f.session(1), &format!("APP/{name}"), lock)
            .unwrap();
        f.rights(&format!("APP/{name}"), L400Authority::Use);
    }
    f.session_mut(1).own_services = None;
}
fn finish(job: &mut Job) {
    let done = job.finish();
    if let Some(done) = done {
        assert!(done.teardown.succeeded(), "{:?}", done.teardown);
    }
    assert_eq!(unsafe { cob_is_initialized() }, 0);
}
#[test]
fn linked_scan_edit_execute_through_review_admission_graph_and_same_caller_facade() {
    let (mut f, mut job, data, view, lock) = setup();
    let denied = job.invoke(
        f.session_mut(0),
        &data.application,
        &["0".into()],
        lock.clone(),
    );
    let trace_before = view.trace();
    admit(&mut f, &lock);
    let result = (|| -> Result<(String, String), String> {
        job.with_sql(f.session_mut(0), |s| {
            s.transaction(sql::Transaction::Begin)
                .map(|_| ())
                .map_err(|e| ActivationError::Provider(e.to_string()))
        })
        .map_err(|e| e.to_string())?;
        let a = job
            .invoke(
                f.session_mut(0),
                &data.application,
                &["0".into()],
                lock.clone(),
            )
            .map_err(|e| e.to_string())?;
        let b = job
            .invoke(
                f.session_mut(0),
                &data.application,
                &["1".into()],
                lock.clone(),
            )
            .map_err(|e| e.to_string())?;
        job.with_sql(f.session_mut(0), |s| {
            assert_eq!(s.transaction_state(), sql::TransactionState::Idle);
            Ok(())
        })
        .map_err(|e| e.to_string())?;
        Ok((a, b))
    })();
    finish(&mut job);
    assert!(denied.is_err());
    assert!(trace_before.is_empty());
    let (a, b) = result.unwrap();
    for raw in [a, b] {
        let reply: Reply = serde_json::from_str(&raw).unwrap();
        assert_eq!(reply.result.as_deref(), Some("0"));
    }
    assert_eq!(view.statuses(), 1);
    assert_eq!(view.amount().as_deref(), Some("4.25"));
    let trace = view.trace();
    assert_eq!(trace.iter().filter(|s| s.as_str() == "Commit").count(), 2);
    assert_eq!(trace.iter().filter(|s| s.as_str() == "Rollback").count(), 1);
}
#[test]
fn cancellation_uncertainty_and_bad_type_never_replay_or_publish_a_reply() {
    for mode in ["cancel", "unknown", "bad-type"] {
        let (mut f, mut job, data, view, lock) = setup();
        admit(&mut f, &lock);
        view.faults(mode);
        let a = job.invoke(f.session_mut(0), &data.edit_pgm, &[], lock.clone());
        let before = view.trace();
        let b = job.invoke(f.session_mut(0), &data.edit_pgm, &[], lock);
        let after = view.trace();
        finish(&mut job);
        assert!(a.is_err(), "{mode}");
        if mode == "cancel" {
            assert!(a.as_ref().unwrap_err().to_string().contains("57014"));
        }
        assert!(b.is_err(), "{mode}");
        assert_eq!(before, after, "{mode}");
        assert_eq!(
            before.iter().filter(|s| s.as_str() == "SQL:SELECT").count(),
            1,
            "{mode}"
        );
        assert!(
            !before.iter().any(|s| s == "Commit" || s == "Rollback"),
            "{mode}"
        );
    }
}
#[test]
fn late_revocation_withholds_native_result_and_preserves_prior_caller_effects() {
    let (mut f, mut job, data, view, lock) = setup();
    admit(&mut f, &lock);
    let path = f.root.path().join("APP/EDIT");
    let profile = f.session(0).context.identity.profile.clone();
    view.after_sql(Box::new(move || {
        crate::auth::set_object_authorities(
            &path,
            &[
                (profile, L400Authority::Exclude),
                ("*PUBLIC".into(), L400Authority::Exclude),
            ]
            .into(),
        )
        .unwrap();
    }));
    let a = job.invoke(f.session_mut(0), &data.edit_pgm, &[], lock.clone());
    let before = view.trace();
    f.rights("APP/EDIT", L400Authority::Use);
    let b = job.invoke(f.session_mut(0), &data.edit_pgm, &[], lock);
    let after = view.trace();
    finish(&mut job);
    assert!(a.is_err());
    assert!(b.is_err());
    assert_eq!(before, after);
    assert!(before.iter().any(|s| s == "Begin"));
    assert_eq!(
        before.iter().filter(|s| s.as_str() == "SQL:SELECT").count(),
        1
    );
    assert!(!before.iter().any(|s| s == "Commit" || s == "Rollback"));
}
#[test]
fn incompatible_signature_and_missing_runtime_fail_before_native_code() {
    let mut r = runtime().unwrap();
    let mut d = descriptor("SCAN");
    d.exports[0].result = Some(Scalar::Character { length: 1 });
    let bad = unsafe { registry(&r, d, payload("SCAN"), program("SCAN"), SCANSQL) };
    let candidate = unsafe {
        Candidate::linked_context2(
            "APP/SCAN".into(),
            "scan-id".into(),
            &r,
            descriptor("SCAN"),
            payload("SCAN"),
            program("SCAN"),
            SCANSQL,
        )
    }
    .unwrap();
    let f = Fixture::new();
    let services = ReviewedServices::new(vec![candidate]).unwrap();
    let missing = services.bind(f.root.path(), &f.session(0).lifetime);
    r.close().unwrap();
    assert!(bad.is_err());
    assert!(missing.is_err());
}

#[test]
fn exhausted_shared_budget_after_open_keeps_effect_and_never_replays() {
    let (mut f, mut job, mut data, view, lock) = setup();
    admit(&mut f, &lock);
    job.with_sql(f.session_mut(0), |s| {
        s.transaction(sql::Transaction::Begin)
            .map(|_| ())
            .map_err(|e| ActivationError::Provider(e.to_string()))
    })
    .unwrap();
    data.application.work = 6;
    let a = job.invoke(
        f.session_mut(0),
        &data.application,
        &["0".into()],
        lock.clone(),
    );
    let before = view.trace();
    data.application.work = 1_000_000;
    let b = job.invoke(f.session_mut(0), &data.application, &["0".into()], lock);
    let after = view.trace();
    finish(&mut job);
    assert!(a.is_err());
    assert!(b.is_err());
    assert_eq!(before, after);
    assert_eq!(
        before.iter().filter(|s| s.as_str() == "SQL:OPEN").count(),
        1
    );
    assert!(
        !before
            .iter()
            .any(|s| s == "SQL:FETCH" || s == "Commit" || s == "Rollback")
    );
}
#[test]
fn catalog_replacement_and_foreign_caller_binding_fail_before_native_entry() {
    for foreign in [false, true] {
        let (mut f, mut job, data, view, lock) = setup();
        admit(&mut f, &lock);
        if foreign {
            f.session_mut(0).database = None;
            let (port, _) = entry_fixture::port(crate::data::ResourceBinding {
                uid: f.session(0).peer.uid,
                job_id: f.session(1).job_id.clone(),
                dialect: crate::data::ResourceDialect::PostgreSqlJobV1,
            });
            f.session_mut(0).database = Some(port);
        } else {
            xattr::set(
                f.root.path().join("APP/EDIT"),
                object::L400_ID_ATTR,
                b"replacement-id",
            )
            .unwrap();
        }
        let outcome = job.invoke(f.session_mut(0), &data.edit_pgm, &[], lock);
        finish(&mut job);
        assert!(outcome.is_err());
        assert!(view.trace().is_empty());
    }
}

#[test]
fn cooperative_cancellation_is_observed_before_entry_and_after_an_acknowledged_step() {
    for late in [false, true] {
        let (mut f, mut job, data, view, lock) = setup();
        admit(&mut f, &lock);
        let flag = Arc::new(std::sync::atomic::AtomicBool::new(!late));
        if late {
            let flag = flag.clone();
            view.after_sql(Box::new(move || {
                flag.store(true, std::sync::atomic::Ordering::Release)
            }));
        }
        let first = crate::cancellation::scope(flag, || {
            job.invoke(f.session_mut(0), &data.edit_pgm, &[], lock.clone())
        });
        let before = view.trace();
        let second = job.invoke(f.session_mut(0), &data.edit_pgm, &[], lock);
        let after = view.trace();
        finish(&mut job);
        assert!(first.is_err());
        assert!(second.is_err());
        assert_eq!(before, after);
        assert_eq!(
            before.iter().filter(|s| s.as_str() == "SQL:SELECT").count(),
            usize::from(late)
        );
        assert!(
            !before
                .iter()
                .any(|s| s == "SQL:UPDATE" || s == "Commit" || s == "Rollback")
        );
    }
}
