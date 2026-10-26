//! Opt-in qualification of the exact production candidate in a private process.
//! Existing Image/Host APIs only; no installed dispatcher or data::JobSession.
use super::*;
use crate::service::activation::binder::{
    Reply,
    image::{resources as images, runtime},
    imports::resources::host::{Admission, Caller, Host, Root},
};

fn mark(name: &str, value: serde_json::Value) {
    if let Some(dir) = std::env::var_os("L400_NATIVE_EVIDENCE_DIR") {
        fs::write(
            PathBuf::from(dir).join(format!("concrete-native-{name}.json")),
            serde_json::to_vec_pretty(&value).unwrap(),
        )
        .unwrap();
    }
}
fn build_own(f: &Fixture) -> Built {
    let p = f.prepared();
    let workspace = tempfile::tempdir().unwrap();
    let rustc = PathBuf::from(std::env::var_os("RUSTC").unwrap());
    let frontend = PathBuf::from(std::env::var_os("L400_RESOURCE_RPG_FRONTEND").unwrap());
    let sha = crate::storage::file_checksum(&frontend).unwrap();
    let cobc = PathBuf::from(std::env::var_os("COBC").unwrap());
    p.compile(
        workspace.path(),
        &build::tool::Tools {
            includes: &[],
            cobc: Some(&cobc),
            native: Some(compiler::image::RpgImageTools {
                rustc: &rustc,
                frontend: &frontend,
                dependencies: frontend.parent().unwrap(),
                frontend_sha256: &sha,
            }),
        },
    )
    .unwrap()
}
fn rpg_reviews(built: &Built) -> (images::Approval, images::rpg::Approval, runtime::Approval) {
    // SAFETY: D07EV fixed production sources, exclusive compiler staging and
    // generated ABI3 shims were reviewed. These exact outputs are inspected by
    // the existing producers; no client/catalog bytes or hash alone mint trust.
    let c =
        unsafe { images::Approval::reviewed_project_build(built.c().receipt().clone()) }.unwrap();
    let rpg =
        unsafe { images::rpg::Approval::reviewed_project_build(built.rpg().receipt().clone()) }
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
    let modules = runtime::capture_closure(&names).unwrap();
    for m in &modules {
        assert!(m.path.starts_with("/usr/lib"));
    }
    mark("rpg-runtime", serde_json::to_value(&modules).unwrap());
    // SAFETY: existing GNU process modules reviewed in D07EV; the exact closure
    // above remains resident/unchanged in this finite single-threaded test.
    let runtime = unsafe { runtime::Approval::reviewed_resident_modules(modules) }.unwrap();
    (c, rpg, runtime)
}
fn root<'a>(host: &'a Host, name: &str) -> &'a Root {
    host.roots().iter().find(|r| r.reference() == name).unwrap()
}
fn invoke(
    caller: &mut Caller<'_, '_, Driver>,
    root: &Root,
    export: &str,
    args: &[&str],
) -> Result<Reply, Error> {
    let mut out = [165; 1024];
    let result = caller.invoke(
        root,
        export,
        args,
        Limits {
            work: 120,
            calls: 10,
            depth: 8,
        },
        &mut out,
        None,
    );
    match result {
        Ok(n) => {
            assert!(out[n..].iter().all(|b| *b == 165));
            Ok(serde_json::from_slice(&out[..n]).unwrap())
        }
        Err(e) => {
            assert_eq!(
                out, [165; 1024],
                "failed entry must not copy partial output"
            );
            Err(e)
        }
    }
}
fn result(reply: Reply, expected: &str) {
    assert_eq!(reply.result.as_deref(), Some(expected));
}
fn run(caller: &mut Caller<'_, '_, Driver>, root: &Root, mode: &str, amount: &str) {
    let r = invoke(caller, root, "RUN", &[mode, amount, "*OFF", "before  "]).unwrap();
    assert_eq!(r.values, vec![(1, amount.into()), (2, "*ON".into())]);
    result(r, "0");
}
fn dispose(caller: &mut Caller<'_, '_, Driver>) {
    for state in caller.close().unwrap() {
        state.dispose().unwrap();
    }
    assert!(caller.close().is_err(), "no second native disposal");
}

#[test]
fn concrete_c_rpg_images_execute_production_imports_and_keep_jobs_isolated() {
    let f = Fixture::new();
    let built = build_own(&f);
    let report = built.report();
    let (c_review, r_review, runtime_review) = rpg_reviews(&built);
    mark("c-rpg-before-load", report.clone());
    let files = tempfile::tempdir().unwrap();
    let c_dir = tempfile::tempdir_in(files.path()).unwrap();
    let r_dir = tempfile::tempdir_in(files.path()).unwrap();
    let c_image =
        images::Image::open(&c_review, built.c(), built.prepared().c(), c_dir.path()).unwrap();
    let r_image = images::rpg::Image::open(
        &r_review,
        &runtime_review,
        built.rpg(),
        built.prepared().rpg(),
        r_dir.path(),
    )
    .unwrap();
    let reviews = Reviews::new(c_review, r_review, runtime_review);
    let declarations = built.declarations(&reviews).unwrap();
    f.publish(C_ROOT, &declarations.c);
    f.publish(RPG_ROOT, &declarations.rpg);
    let set = built.into_host_set(reviews).unwrap();
    let bound = set.embedding.open(f.root.path()).unwrap();
    let catalog = Arc::new(RwLock::new(()));
    // check_pin validates exact metadata/capabilities, not administrative state.
    // Admission epochs are a separate gate, enforced by installed start/resolve
    // which is deliberately not executed by this isolated Host qualification.
    bound.provider.check_pin(&set.c_program.root).unwrap();
    assert_eq!(
        bound
            .provider
            .revoke(&f.session, C_ROOT, &catalog)
            .unwrap()
            .epoch,
        0
    );
    for reference in [STEP, C_ROOT, RPG_ROOT] {
        assert_eq!(
            bound
                .provider
                .admit(&f.session, reference, &catalog)
                .unwrap()
                .epoch,
            1
        );
    }
    bound.provider.check_pin(&set.c_program.root).unwrap();
    bound.provider.check_pin(&set.rpg_program.root).unwrap();
    assert_eq!(
        c_image.mixed_registry().unwrap().artifact().unwrap(),
        declarations.c
    );
    assert_eq!(
        r_image.mixed_registry().unwrap().artifact().unwrap(),
        declarations.rpg
    );
    // Existing explicit trusted in-process Admission values, not installed
    // Provisioner::start (which requires the excluded data::JobSession port).
    let host = Host::with_catalog(
        2,
        8,
        vec![
            Admission::new(
                STEP.into(),
                f.prepared().step.object_id,
                step::registry().unwrap(),
            )
            .unwrap(),
            Admission::new(
                C_ROOT.into(),
                set.c_program.root.object_id.clone(),
                c_image.mixed_registry().unwrap(),
            )
            .unwrap(),
            Admission::new(
                RPG_ROOT.into(),
                set.rpg_program.root.object_id.clone(),
                r_image.mixed_registry().unwrap(),
            )
            .unwrap(),
        ],
        catalog.clone(),
    )
    .unwrap();
    let owner = f.session.resource_owner().unwrap();
    let second = Session::create(f.root.path(), f.session.peer, None).unwrap();
    let other = second.resource_owner().unwrap();
    let trace = Arc::new(Mutex::new(vec![]));
    let other_trace = Arc::new(Mutex::new(vec![]));
    let mut sql = sql::Session::new(Driver {
        state: sql::TransactionState::Active,
        trace: trace.clone(),
        unknown: false,
    });
    let mut other_sql = sql::Session::new(Driver {
        state: sql::TransactionState::Active,
        trace: other_trace.clone(),
        unknown: true,
    });
    let mut caller = host.borrow(&owner, &mut sql).unwrap();
    let mut other_caller = host.borrow(&other, &mut other_sql).unwrap();
    let c = root(&host, C_ROOT);
    let rpg = root(&host, RPG_ROOT);
    for target in [c, rpg] {
        let reply = invoke(
            &mut caller,
            target,
            "RUN",
            &["0", "9007199254740992.03", "*OFF", "before  "],
        )
        .unwrap();
        assert_eq!(reply.values, vec![(1, "37.00".into()), (2, "*ON".into())]);
        result(reply, "0");
        result(invoke(&mut caller, target, "COUNT", &[]).unwrap(), "1");
        result(
            invoke(&mut other_caller, target, "COUNT", &[]).unwrap(),
            "0",
        );
    }
    run(&mut caller, c, "1", "19.25");
    assert_eq!(
        caller.session().transaction_state(),
        sql::TransactionState::Idle
    );
    caller
        .session()
        .transaction(sql::Transaction::Begin)
        .unwrap();
    run(&mut caller, rpg, "2", "20.25");
    assert_eq!(
        caller.session().transaction_state(),
        sql::TransactionState::Idle
    );
    for target in [c, rpg] {
        assert!(
            invoke(
                &mut caller,
                target,
                "RUN",
                &["0", "0.001", "*OFF", "before  "]
            )
            .is_err()
        );
        result(invoke(&mut caller, target, "COUNT", &[]).unwrap(), "2");
    }
    let sent = trace.lock().unwrap().len();
    assert!(invoke(&mut caller, c, "RUN", &["4", "0.00", "*OFF", "before  "]).is_err());
    assert_eq!(trace.lock().unwrap().len(), sent);
    for _ in 0..2 {
        assert!(
            invoke(
                &mut other_caller,
                rpg,
                "RUN",
                &["0", "0.00", "*OFF", "before  "]
            )
            .is_err()
        );
    }
    assert_eq!(other_trace.lock().unwrap().len(), 1);
    assert_eq!(
        other_caller.session().transaction_state(),
        sql::TransactionState::Unknown
    );
    let trace_before_close = trace.lock().unwrap().clone();
    let unknown_before_close = other_trace.lock().unwrap().clone();
    dispose(&mut caller);
    dispose(&mut other_caller);
    assert_eq!(*trace.lock().unwrap(), trace_before_close);
    assert_eq!(*other_trace.lock().unwrap(), unknown_before_close);
    drop(caller);
    drop(other_caller);
    drop(host);
    c_image.close().unwrap();
    r_image.close().unwrap();
    assert!(r_image.process_resident());
    assert_eq!(
        c_image.status().unwrap().phase,
        crate::service::activation::binder::image::Phase::Closed
    );
    assert_eq!(
        r_image.status().unwrap().phase,
        crate::service::activation::binder::image::Phase::Closed
    );
    assert_eq!(
        bound
            .provider
            .revoke(&f.session, C_ROOT, &catalog)
            .unwrap()
            .epoch,
        2
    );
    bound.provider.check_pin(&set.c_program.root).unwrap();
    bound.finish(true).unwrap();
    mark(
        "c-rpg-pass",
        serde_json::json!({"candidate":report,"C_executed":true,"RPG_executed":true,"linked_Rust_STEP_executed":true,"jobs_isolated":true,"explicit_commit_rollback":true,"synthetic_SQL_only":true,"trace":trace_before_close,"unknown_trace":unknown_before_close,"uncertainty_not_replayed":true,"no_partial_output":true,"explicit_states_disposed":true,"RPG_NODELETE_logical_close":true,"installed_runtime":false,"metadata_admission_separate":true}),
    );
}

unsafe extern "C" {
    fn cob_is_initialized() -> i32;
    fn cob_init(argc: i32, argv: *mut *mut std::ffi::c_char);
    fn cob_tidy() -> i32;
}
fn cobol_scope(
    built: Built,
    context: &crate::context::ExecutionContext,
) -> Result<ScopedReviews, Error> {
    use crate::service::activation::binder::cobol::{Runtime, RuntimeOps};
    assert_eq!(unsafe { cob_is_initialized() }, 0);
    // SAFETY: existing linked GnuCOBOL3.2 libcob; this single test thread is the
    // sole user, all states/modules tracked and explicitly disposed before close.
    let scope = unsafe {
        Runtime::initialize(RuntimeOps {
            initialized: cob_is_initialized,
            init: cob_init,
            tidy: cob_tidy,
        })
    }
    .unwrap();
    let mut names = built
        .cobol()
        .receipt()
        .manifest
        .requirements
        .needed
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>();
    names.push("libcob.so.4");
    names.sort();
    names.dedup();
    let modules = runtime::capture_closure(&names).unwrap();
    for m in &modules {
        assert!(
            m.path.starts_with("/usr/lib")
                || m.path
                    .starts_with("/workspace/.linux400-env/sysroot/usr/lib")
        );
    }
    mark("cobol-runtime", serde_json::to_value(&modules).unwrap());
    // SAFETY: exact existing compatible libcob/dependencies and linked host ops,
    // inspected SONAME/closure/origin; no uncoordinated users, unload or threads.
    let runtimes = unsafe {
        runtime::Approval::reviewed_resident_modules(modules)
            .unwrap()
            .with_reviewed_cobol_host()
    };
    // SAFETY: only fixed reviewed LP1RUN/LP1COUNT IS INITIAL source and the exact
    // existing producer/copybooks/shims. No arbitrary catalog code or receipts.
    let approval =
        unsafe { images::cobol::Approval::reviewed_project_build(built.cobol().receipt().clone()) }
            .unwrap();
    let declaration = built
        .cobol_declaration(&approval, &runtimes, &scope)
        .unwrap();
    let path = context.root.join(COBOL_ROOT);
    fs::write(&path, &declaration).unwrap();
    crate::context::with_context(context, || {
        crate::object::catalog_object(&path, "*SRVPGM", Some("SRVRES3"), None)
    })
    .unwrap();
    let id = crate::service::filesystem::object_id(&path).unwrap();
    let files = tempfile::tempdir().unwrap();
    mark("cobol-before-load", built.report());
    let image = images::cobol::Image::open(
        &approval,
        &runtimes,
        &scope,
        built.cobol(),
        built.prepared().cobol(),
        files.path(),
    )
    .unwrap();
    assert_eq!(
        image.mixed_registry().unwrap().artifact().unwrap(),
        declaration
    );
    let host = Host::new(
        2,
        8,
        vec![
            Admission::new(
                STEP.into(),
                built.prepared.step.object_id.clone(),
                step::registry().unwrap(),
            )
            .unwrap(),
            Admission::new(COBOL_ROOT.into(), id, image.mixed_registry().unwrap()).unwrap(),
        ],
    )
    .unwrap();
    let peer = PeerCredentials {
        pid: std::process::id() as i32,
        uid: unsafe { libc::geteuid() },
        gid: unsafe { libc::getegid() },
    };
    let first = Session::create(&context.root, peer, None).unwrap();
    let second = Session::create(&context.root, peer, None).unwrap();
    let owner = first.resource_owner().unwrap();
    let other = second.resource_owner().unwrap();
    let trace = Arc::new(Mutex::new(vec![]));
    let other_trace = Arc::new(Mutex::new(vec![]));
    let mut sql = sql::Session::new(Driver {
        state: sql::TransactionState::Active,
        trace: trace.clone(),
        unknown: false,
    });
    let mut other_sql = sql::Session::new(Driver {
        state: sql::TransactionState::Active,
        trace: other_trace.clone(),
        unknown: true,
    });
    let target = root(&host, COBOL_ROOT);
    let mut caller = host.borrow(&owner, &mut sql).unwrap();
    let mut other_caller = host.borrow(&other, &mut other_sql).unwrap();
    result(invoke(&mut caller, target, "COUNT", &[]).unwrap(), "0");
    let reply = invoke(
        &mut caller,
        target,
        "RUN",
        &["0", "9007199254740992.03", "*OFF", "before  "],
    )
    .unwrap();
    assert_eq!(reply.values, vec![(1, "37.00".into()), (2, "*ON".into())]);
    result(reply, "0");
    result(invoke(&mut caller, target, "COUNT", &[]).unwrap(), "1");
    result(
        invoke(&mut other_caller, target, "COUNT", &[]).unwrap(),
        "0",
    );
    run(&mut caller, target, "1", "19.25");
    assert_eq!(
        caller.session().transaction_state(),
        sql::TransactionState::Idle
    );
    caller
        .session()
        .transaction(sql::Transaction::Begin)
        .unwrap();
    run(&mut caller, target, "2", "20.25");
    assert_eq!(
        caller.session().transaction_state(),
        sql::TransactionState::Idle
    );
    assert!(
        invoke(
            &mut caller,
            target,
            "RUN",
            &["0", "0.001", "*OFF", "before  "]
        )
        .is_err()
    );
    result(invoke(&mut caller, target, "COUNT", &[]).unwrap(), "3");
    for _ in 0..2 {
        assert!(
            invoke(
                &mut other_caller,
                target,
                "RUN",
                &["0", "0.00", "*OFF", "before  "]
            )
            .is_err()
        );
    }
    assert_eq!(other_trace.lock().unwrap().len(), 1);
    let trace_before_close = trace.lock().unwrap().clone();
    let unknown_before_close = other_trace.lock().unwrap().clone();
    dispose(&mut caller);
    dispose(&mut other_caller);
    drop(caller);
    drop(other_caller);
    drop(host);
    image.close().unwrap();
    assert!(image.process_resident());
    assert_eq!(
        image.status().unwrap().phase,
        crate::service::activation::binder::image::Phase::Closed
    );
    assert_eq!(*trace.lock().unwrap(), trace_before_close);
    assert_eq!(*other_trace.lock().unwrap(), unknown_before_close);
    // Compose the real generation using the production API, not a fake ID. The
    // returned scope is later closed by the existing Bound::finish owner path.
    let report = built.report();
    let scoped = match built.into_cobol_scope(approval, runtimes, scope) {
        Ok(s) => s,
        Err(mut failure) => {
            failure.runtime.close().unwrap();
            return Err(failure.error);
        }
    };
    mark(
        "cobol-native-pass",
        serde_json::json!({"candidate":report,"GnuCOBOL_executed":true,"program_ids":["LP1RUN","LP1COUNT"],"real_Runtime_generation":true,"private_states":true,"explicit_commit_rollback":true,"synthetic_SQL_only":true,"trace":trace_before_close,"unknown_trace":unknown_before_close,"uncertainty_not_replayed":true,"no_partial_output":true,"states_disposed":true,"NODELETE_logical_close":true,"installed_runtime":false,"scope_composed":true}),
    );
    Ok(scoped)
}
#[test]
fn concrete_cobol_composes_real_runtime_executes_and_closes_without_installed_host() {
    let f = Fixture::new();
    let built = build_own(&f);
    let context = f.session.context.clone();
    let pending = Mutex::new(Some(built));
    let embedding = ReviewedEmbedding::new(move || {
        let built = pending
            .lock()
            .map_err(|_| Error::Unavailable)?
            .take()
            .ok_or(Error::Closed)?;
        cobol_scope(built, &context)
    });
    let bound = embedding.open(f.root.path()).unwrap();
    assert_eq!(unsafe { cob_is_initialized() }, 1);
    let catalog = RwLock::new(());
    for reference in [STEP, COBOL_ROOT] {
        assert_eq!(
            bound
                .provider
                .revoke(&f.session, reference, &catalog)
                .unwrap()
                .epoch,
            0
        );
        assert_eq!(
            bound
                .provider
                .admit(&f.session, reference, &catalog)
                .unwrap()
                .epoch,
            1
        );
    }
    bound.finish(true).unwrap();
    assert_eq!(unsafe { cob_is_initialized() }, 0);
    assert!(embedding.open(f.root.path()).is_err());
    assert_eq!(unsafe { cob_is_initialized() }, 0);
    mark(
        "cobol-composition-pass",
        serde_json::json!({"existing_ReviewedEmbedding_Bound":true,"explicit_metadata_admission_separate":true,"Runtime_close_completed":true,"libcob_initialized_after_close":0,"factory_consumed_once":true,"no_recreation_or_replay":true,"NODELETE_not_unload":true}),
    );
}
