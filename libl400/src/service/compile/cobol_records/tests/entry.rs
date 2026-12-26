//! Exact OWN linked fixture objects only, real GnuCOBOL/retained Job and finite
//! SQL/storage port. No installed entry/worker/CALL, engine, network or F09.
use super::*;
use crate::{
    cobol_records::tests::entry_fixture,
    service::{
        activation::binder::cobol::{Runtime, RuntimeOps},
        compile::CobolContext2,
        own_services::Job,
    },
};
use l400_rpg_frontend::cobol_records::Context2;
use l400_sql_session::Transaction;

unsafe extern "C" {
    fn cob_is_initialized() -> i32;
    fn cob_init(argc: i32, argv: *mut *mut std::ffi::c_char);
    fn cob_tidy() -> i32;
    fn SCANSQL(ctx: *const *mut Context2) -> i32;
    fn EDITSQL(ctx: *const *mut Context2) -> i32;
}
fn attach(session: &mut Session) -> entry_fixture::View {
    assert!(
        session.database.is_none() && session.interactive_log.is_none() && session.batch.is_none()
    );
    let (port, view) = entry_fixture::port(crate::data::ResourceBinding {
        uid: session.peer.uid,
        job_id: session.job_id.clone(),
        dialect: crate::data::ResourceDialect::PostgreSqlJobV1,
    });
    session.database = Some(port);
    view
}
fn runtime() -> Runtime {
    // SAFETY: existing reviewed linked libcob, exclusive same-thread scope.
    unsafe {
        Runtime::initialize(RuntimeOps {
            initialized: cob_is_initialized,
            init: cob_init,
            tidy: cob_tidy,
        })
    }
    .unwrap()
}
fn fixture(name: &str) -> (Fixture, Program, String) {
    let t = Fixture::new();
    // Empty prerequisite directory only; never run catalog recovery/history.
    crate::service::private_directory(&t.root.path().join(".catalog-pending")).unwrap();
    let (source, config, object) = match name {
        "scan" => (SOURCE, CONFIG, env!("L400_CONTEXT2_SCANSQL_MODULE")),
        "edit" => (
            include_str!("../../../../../../cob400_compiler/tests/record_programs/editsql.cob"),
            include_str!("../../../../../../cob400_compiler/tests/record_programs/editsql.json"),
            env!("L400_CONTEXT2_EDITSQL_MODULE"),
        ),
        _ => panic!("own reviewed fixture only"),
    };
    let program = Program::compile(source, Config::decode(config.as_bytes()).unwrap()).unwrap();
    let id = crate::context::with_context(&t.session.context, || {
        fs::write(t.member("SCANSQL"), source).unwrap();
        fs::write(t.member("SETUP"), config).unwrap();
        let snapshot = t.capture(&Fixture::fields());
        let bytes = fs::read(object).unwrap();
        let path = t.root.path().join("APP/MOD");
        fs::write(&path, &bytes).unwrap();
        crate::catalog_object(&path, "*MODULE", Some("CBL"), None).unwrap();
        let mut inputs = super::super::super::inputs::manifest(&snapshot.main.source, &[]).unwrap();
        manifest(Some(&snapshot), &mut inputs).unwrap();
        let mut descriptor = crate::storage::build_toolchain_manifest(
            &path,
            "cob400c",
            env!("CARGO_PKG_VERSION"),
            Some(&snapshot.main.source.reference),
        )
        .unwrap();
        descriptor
            .push_str("module_origin=CRTCBLMOD\nmodule_abi=gnucobol-native\nmodule_format=*FREE\n");
        descriptor.push_str(&inputs.unwrap());
        crate::storage::write_string_attr(
            &path,
            crate::storage::L400_TOOLCHAIN_MANIFEST_ATTR,
            &descriptor,
        )
        .unwrap();
        crate::storage::read_string_attr(&path, crate::object::L400_ID_ATTR)
            .unwrap()
            .unwrap()
    });
    (t, program, id)
}
fn select<'r>(t: &Fixture, p: Program, id: &str, runtime: &'r Runtime) -> CobolContext2<'r> {
    CobolContext2::select(&t.session, "APP/MOD", id, p, runtime).unwrap()
}

#[test]
fn exact_linked_modules_execute_context2_through_one_retained_caller_and_logical_completion() {
    let mut r = runtime();
    for (name, entry) in [
        (
            "scan",
            SCANSQL as unsafe extern "C" fn(*const *mut Context2) -> i32,
        ),
        ("edit", EDITSQL),
    ] {
        let (mut t, p, id) = fixture(name);
        let view = attach(&mut t.session);
        let mut job = Job::for_channel();
        job.with_sql(&mut t.session, |s| {
            s.execute_raw(l400_sql_session::Request {
                query: "select 7",
                parameters: &[],
                mode: l400_rpg_frontend::sql::Mode::SelectInto,
                expected_columns: 1,
                limits: l400_sql_session::Limits::default(),
            })
            .unwrap();
            if name == "scan" {
                s.transaction(Transaction::Begin).unwrap();
            }
            Ok(())
        })
        .unwrap();
        let mut selected = select(&t, p, &id, &r);
        // SAFETY: build.rs linked the exact bytes copied into this temporary
        // catalog, from fixed reviewed sources+bridges and existing libcob.
        let done = unsafe { selected.invoke_linked(&mut t.session, &mut job, entry) }.unwrap();
        assert_eq!(done.native.program_return, Some(0));
        assert!(done.native.succeeded());
        assert!(done.native.sql_steps >= 6);
        assert!(done.retained_record.is_none());
        assert!(done.sql.open_cursors.is_empty());
        job.with_sql(&mut t.session, |s| {
            assert_eq!(
                s.transaction_state(),
                l400_sql_session::TransactionState::Idle
            );
            s.execute_raw(l400_sql_session::Request {
                query: "select 7",
                parameters: &[],
                mode: l400_rpg_frontend::sql::Mode::SelectInto,
                expected_columns: 1,
                limits: l400_sql_session::Limits::default(),
            })
            .unwrap();
            Ok(())
        })
        .unwrap();
        assert_eq!(
            view.statuses(),
            1,
            "caller facade must not be recreated at native entry or return"
        );
        let trace = view.trace();
        assert_eq!(trace.iter().filter(|x| x.as_str() == "SQL").count(), 2);
        assert_eq!(trace.iter().filter(|x| x.as_str() == "Commit").count(), 1);
        assert_eq!(
            trace.iter().filter(|x| x.as_str() == "Rollback").count(),
            usize::from(name == "edit")
        );
        if name == "edit" {
            assert_eq!(view.amount().as_deref(), Some("4.25"));
        }
        selected.close();
        assert!(unsafe { selected.invoke_linked(&mut t.session, &mut job, entry) }.is_err());
        assert_eq!(view.trace(), trace);
        drop(selected);
    }
    r.close().unwrap();
    assert_eq!(unsafe { cob_is_initialized() }, 0);
}

#[test]
fn stale_descriptor_module_ownership_and_replaced_bytes_fail_before_facade_or_native_entry() {
    let mut r = runtime();
    for mode in ["descriptor", "owner", "replacement", "id"] {
        let (mut t, p, id) = fixture("edit");
        let view = attach(&mut t.session);
        let mut selected = select(&t, p, &id, &r);
        let path = t.root.path().join("APP/MOD");
        match mode {
            "descriptor" => {
                let key = crate::storage::L400_TOOLCHAIN_MANIFEST_ATTR;
                let value = crate::storage::read_string_attr(&path, key)
                    .unwrap()
                    .unwrap();
                crate::storage::write_string_attr(
                    &path,
                    key,
                    &value.replace(
                        concat!("toolchain_version=", env!("CARGO_PKG_VERSION")),
                        "toolchain_version=changed",
                    ),
                )
                .unwrap();
            }
            "owner" => xattr::remove(&path, crate::object::L400_OWNER_UID_ATTR).unwrap(),
            "replacement" => {
                let bytes = fs::read(&path).unwrap();
                fs::write(&path, bytes).unwrap();
            }
            "id" => xattr::set(
                &path,
                crate::object::L400_ID_ATTR,
                b"different-own-fixture-id",
            )
            .unwrap(),
            _ => unreachable!(),
        }
        assert!(
            unsafe { selected.invoke_linked(&mut t.session, &mut Job::for_channel(), EDITSQL) }
                .is_err(),
            "{mode}"
        );
        assert_eq!(view.statuses(), 0);
        assert!(view.trace().is_empty());
    }
    r.close().unwrap();
}

#[test]
fn contract_session_and_cancel_mismatch_never_borrow_foreign_caller_or_mint_authority() {
    let mut r = runtime();
    let (mut t, p, id) = fixture("edit");
    let view = attach(&mut t.session);
    assert!(CobolContext2::select(&t.session, "APP/MOD", "wrong-id", p, &r).is_err());
    let wrong = Program::compile(SOURCE, Config::decode(CONFIG.as_bytes()).unwrap()).unwrap();
    assert!(CobolContext2::select(&t.session, "APP/MOD", &id, wrong, &r).is_err());
    let p = Program::compile(
        include_str!("../../../../../../cob400_compiler/tests/record_programs/editsql.cob"),
        Config::decode(include_bytes!(
            "../../../../../../cob400_compiler/tests/record_programs/editsql.json"
        ))
        .unwrap(),
    )
    .unwrap();
    let mut selected = select(&t, p, &id, &r);
    let mut other = Fixture::session(t.root.path());
    let other_view = attach(&mut other);
    assert!(
        unsafe { selected.invoke_linked(&mut other, &mut Job::for_channel(), EDITSQL) }.is_err()
    );
    assert_eq!(other_view.statuses(), 0);
    assert_eq!(view.statuses(), 0);
    let flag = Arc::new(AtomicBool::new(true));
    crate::cancellation::scope(flag, || {
        assert!(
            unsafe { selected.invoke_linked(&mut t.session, &mut Job::for_channel(), EDITSQL) }
                .is_err()
        );
    });
    assert_eq!(view.statuses(), 0);
    assert!(view.trace().is_empty());
    drop(selected);
    r.close().unwrap();
}

#[test]
fn native_failure_or_unknown_receipt_is_sticky_without_replay_cleanup_or_new_facade() {
    let mut r = runtime();
    for mode in ["cancel", "unknown", "bad-type"] {
        let (mut t, p, id) = fixture("edit");
        let view = attach(&mut t.session);
        view.faults(mode);
        let mut job = Job::for_channel();
        let mut selected = select(&t, p, &id, &r);
        let error = unsafe { selected.invoke_linked(&mut t.session, &mut job, EDITSQL) }
            .err()
            .expect("native logical failure cannot be hidden by INITIAL raw return");
        assert!(
            error.to_string().contains("logical return"),
            "{mode}: {error}"
        );
        let trace = view.trace();
        assert!(
            !trace
                .iter()
                .any(|x| x == "Rollback" || x == "Commit" || x.starts_with("CLOSE:"))
        );
        assert!(unsafe { selected.invoke_linked(&mut t.session, &mut job, EDITSQL) }.is_err());
        assert_eq!(view.trace(), trace);
        assert_eq!(view.statuses(), 1);
        if mode == "unknown" {
            assert_eq!(
                view.amount().as_deref(),
                Some("5.00"),
                "prior synthetic SQL effect is not undone"
            );
            assert!(job.with_sql(&mut t.session, |_| Ok(())).is_err());
            assert_eq!(view.trace(), trace);
            assert_eq!(view.statuses(), 1);
        }
    }
    r.close().unwrap();
}

#[test]
fn late_owner_change_withholds_report_preserves_prior_effects_and_never_replays() {
    let mut r = runtime();
    let (mut t, p, id) = fixture("edit");
    let view = attach(&mut t.session);
    let path = t.root.path().join("APP/MOD");
    view.after_sql(Box::new(move || {
        xattr::remove(path, crate::object::L400_OWNER_UID_ATTR).unwrap()
    }));
    let mut selected = select(&t, p, &id, &r);
    let mut job = Job::for_channel();
    assert!(unsafe { selected.invoke_linked(&mut t.session, &mut job, EDITSQL) }.is_err());
    assert_eq!(view.amount().as_deref(), Some("4.25"));
    let trace = view.trace();
    assert_eq!(trace.iter().filter(|x| x.as_str() == "Commit").count(), 1);
    assert!(unsafe { selected.invoke_linked(&mut t.session, &mut job, EDITSQL) }.is_err());
    assert_eq!(view.trace(), trace);
    drop(selected);
    r.close().unwrap();
}
