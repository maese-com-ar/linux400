//! Real thread dispatch, actual CLJOB1/RUNSQL/PG and live WRKJOB. A bounded
//! AFTER-close barrier only exposes the live diagnostic window; no timeout hook.
use super::*;
use crate::service::batch::{
    Manager,
    sql_dispatch_probe::{Boundary, Probe},
};
use std::sync::RwLock;
struct Dispatch {
    manager: Arc<Manager>,
    probe: Arc<Probe>,
    number: u64,
    stop: Arc<AtomicBool>,
}
fn scope<T>(session: &Session, run: impl FnOnce() -> T) -> T {
    crate::storage::with_runtime_lifetime(&session.lifetime, || {
        crate::context::with_context(&session.context, run)
    })
    .unwrap()
}
impl Dispatch {
    fn publish(f: &Fixture, queries: &[&str]) {
        let viewer = f.session.as_ref().unwrap();
        let mut source = String::from("PGM\n");
        for query in queries {
            source.push_str(&format!("RUNSQL SQL({})\n", crate::cl::quote_value(query)));
        }
        source.push_str("ENDPGM\n");
        scope(viewer, || {
            let path = f.root.join("QGPL/SQLBATCH");
            fs::write(
                &path,
                crate::compiler::cl_plan::Plan::artifact(&source).unwrap(),
            )
            .unwrap();
            crate::catalog_object(&path, "*PGM", Some("CLJOB1"), None).unwrap();
            crate::storage::write_toolchain_manifest(&path, "clc", env!("CARGO_PKG_VERSION"), None)
                .unwrap();
        });
    }
    fn submit(f: &Fixture, queries: &[&str], extra: &str) -> Self {
        Self::publish(f, queries);
        let viewer = f.session.as_ref().unwrap();
        let manager = f.service.as_ref().unwrap().batch.clone();
        let probe = Probe::new();
        manager.fixture_sql_dispatch_probe(probe.clone()).unwrap();
        let response = scope(viewer, || {
            manager.command(
                viewer,
                &Request {
                    version: PROTOCOL_VERSION,
                    command: "SBMJOB".into(),
                    arguments: crate::cl::tokenize(&format!(
                        "CMD(CALL PGM(QGPL/SQLBATCH)) JOB(SQLREAL) {extra}"
                    ))
                    .unwrap(),
                    structured: true,
                },
            )
        })
        .unwrap();
        let number = response
            .message
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        Self {
            manager,
            probe,
            number,
            stop: Arc::new(AtomicBool::new(false)),
        }
    }
    fn start(f: &Fixture, queries: &[&str]) -> Self {
        let dispatch = Self::submit(f, queries, "");
        dispatch.tick(f);
        dispatch
    }
    fn tick(&self, f: &Fixture) {
        let service = f.service.as_ref().unwrap();
        self.manager
            .tick(
                (
                    service.database.clone(),
                    None,
                    None,
                    service.lifetime_owner.lease().unwrap(),
                ),
                Arc::new(RwLock::new(())),
                None,
                self.stop.clone(),
            )
            .unwrap();
    }
    fn boundary(&self) -> Boundary {
        let b = self.probe.wait().unwrap();
        assert_eq!(b.number, self.number);
        b
    }
    fn view(&self, f: &Fixture) -> Response {
        lifecycle_query(f.session.as_ref().unwrap(), &self.manager, self.number)
    }
    fn finish(&self) {
        self.probe.release();
        self.manager.fixture_join_sql_dispatch().unwrap();
    }
}
impl Drop for Dispatch {
    fn drop(&mut self) {
        self.probe.release();
        let _ = self.manager.fixture_join_sql_dispatch();
    }
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn threaded_cl_sql_effect_and_close_reach_wrkjob_without_fake_process_exit() {
    let mut f = Fixture::new_lifecycle(None);
    let d = Dispatch::start(
        &f,
        &["INSERT INTO public.fixture_markers VALUES ('batch-real')"],
    );
    let b = d.boundary();
    assert!(
        b.response_succeeded && b.root_error.is_none() && !b.database_retained,
        "SQL dispatch failure: response={:?} root={:?} retained={}",
        b.response_error,
        b.root_error,
        b.database_retained
    );
    assert_ne!(b.session, f.session.as_ref().unwrap().job_id);
    assert_eq!(f.marker_count(), 1);
    let view = d.view(&f);
    keep_unknown(&view);
    assert_eq!(
        sql_fact(&view, "SQL_LOCAL_CLOSE_AT_BOUNDARY"),
        "RETURNED_SUCCESS"
    );
    assert_eq!(sql_fact(&view, "SQL_DRIVER_AT_BOUNDARY"), "COLLECTED_CLEAN");
    let before = d.manager.witness_job(d.number).unwrap();
    assert!(before.process.is_none() && before.result.is_none());
    d.finish();
    let after = d.manager.witness_job(d.number).unwrap();
    assert_eq!(
        after.state,
        crate::scheduler::JobState::Interrupted,
        "Executed SQL without a Child exit must remain uncertain, never a fabricated launch failure"
    );
    assert_eq!(after.result, Some(crate::scheduler::JobResult::Interrupted));
    assert!(after.process.is_none());
    assert_eq!(
        sql_fact(&d.view(&f), "SQL_LOCAL_CLOSE_AT_BOUNDARY"),
        "NOT_RECORDED"
    );
}

#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn threaded_commit_ack_cut_keeps_effect_and_uncertainty_without_replay() {
    let mut relay = Relay::new();
    let mut f = Fixture::new_lifecycle(Some(relay.path()));
    relay.arm(CUT_COMMIT);
    let d = Dispatch::start(
        &f,
        &[
            "BEGIN",
            "INSERT INTO public.fixture_markers VALUES ('threaded-ack-cut')",
            "COMMIT",
        ],
    );
    let b = d.boundary();
    assert!(!b.response_succeeded);
    assert_eq!(f.marker_count(), 1);
    let facts = relay.shared.snapshot();
    assert_eq!(facts.commit_requests, 1);
    assert_eq!(facts.marker_insert_requests, 1);
    assert_eq!(facts.server_commit_acks, 1);
    assert_eq!(facts.client_commit_acks, 0);
    assert_eq!(facts.job_connections, 2); // fixture's own Job plus real batch Job
    let view = d.view(&f);
    keep_unknown(&view);
    assert_ne!(
        sql_fact(&view, "SQL_LOCAL_CLOSE_AT_BOUNDARY"),
        "NOT_RECORDED"
    );
    println!(
        "REAL THREADED ACK CUT: {facts:?}; actual local close={}, retained_box={}, root_error_present={}",
        sql_fact(&view, "SQL_LOCAL_CLOSE_AT_BOUNDARY"),
        b.database_retained,
        b.root_error.is_some()
    );
    d.finish();
    let job = d.manager.witness_job(d.number).unwrap();
    assert_eq!(job.state, crate::scheduler::JobState::Interrupted);
    assert!(job.process.is_none());
    assert_eq!(relay.shared.snapshot().commit_requests, 1);
    relay.close().unwrap();
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn threaded_real_pending_reply_collects_after_abort_but_backend_is_separate() {
    let mut relay = Relay::new();
    let mut f = Fixture::new_lifecycle(Some(relay.path()));
    relay.arm(HOLD_REPLY);
    let d = Dispatch::start(
        &f,
        &[
            "INSERT INTO public.fixture_markers SELECT pg_backend_pid()::text",
            TAGGED_QUERY,
        ],
    );
    let ready = relay.shared.ready();
    d.stop.store(true, Ordering::Release);
    let b = d.boundary();
    assert!(ready && !b.response_succeeded && b.root_error.is_some() && b.database_retained);
    let view = d.view(&f);
    keep_unknown(&view);
    assert_eq!(
        sql_fact(&view, "SQL_LOCAL_CLOSE_AT_BOUNDARY"),
        "RETURNED_ERROR"
    );
    assert_eq!(
        sql_fact(&view, "SQL_DRIVER_AT_BOUNDARY"),
        "COLLECTED_AFTER_ABORT"
    );
    assert_eq!(
        sql_fact(&view, "SQL_JOIN_HANDLE_AT_BOUNDARY"),
        "NO_PENDING_JOIN_OBSERVED"
    );
    assert_eq!(sql_fact(&view, "SQL_CANCEL_AT_BOUNDARY"), "SENT_LOCALLY");
    let facts = relay.shared.snapshot();
    assert_eq!(facts.tagged_requests, 1);
    assert_eq!(facts.held_command_completes, 1);
    assert_eq!(facts.held_ready_idle, 1);
    assert!(facts.cancel_requests > 0);
    let pid: i32 = f
        .observer
        .as_mut()
        .unwrap()
        .query_one("SELECT value::integer FROM public.fixture_markers", &[])
        .unwrap()
        .get(0);
    let alive: i64 = f
        .observer
        .as_mut()
        .unwrap()
        .query_one(
            "SELECT count(*) FROM pg_stat_activity WHERE pid=$1 AND datname=$2 AND state='idle'",
            &[&pid, &f.name],
        )
        .unwrap()
        .get(0);
    assert_eq!(
        alive, 1,
        "exact worker backend must remain independently observed, not the fixture's idle Job"
    );
    println!(
        "REAL THREADED HOLD: {facts:?}; driver collected after abort; held backend independently alive={alive}; second collection timeout NOT observed"
    );
    d.finish();
    assert_eq!(
        d.manager.witness_job(d.number).unwrap().state,
        crate::scheduler::JobState::Interrupted
    );
    relay.close().unwrap();
    f.assert_backend_gone(pid);
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn threaded_worker_retains_original_after_owner_closes_and_rejects_view() {
    let mut f = Fixture::new_lifecycle(None);
    let d = Dispatch::start(
        &f,
        &["INSERT INTO public.fixture_markers VALUES ('before-revoke')"],
    );
    let b = d.boundary();
    assert!(b.response_succeeded);
    let viewer = f.session.take().unwrap();
    f.job.take();
    f.service.take();
    assert!(lifecycle_query_result(&viewer, &d.manager, d.number).is_err());
    drop(viewer);
    assert!(
        lock_catalog_root(&f.root).is_err(),
        "actual paused worker retains original after all external owners drop"
    );
    d.finish();
    assert!(
        lock_catalog_root(&f.root).is_ok(),
        "weak diagnostic must not retain root lock after worker destruction"
    );
    assert_eq!(f.marker_count(), 1);
    assert_eq!(
        d.manager.witness_job(d.number).unwrap().state,
        crate::scheduler::JobState::Interrupted
    );
}
fn lifecycle_query_result(
    viewer: &Session,
    manager: &Manager,
    number: u64,
) -> io::Result<Response> {
    crate::storage::with_runtime_lifetime(&viewer.lifetime, || {
        crate::context::with_context(&viewer.context, || {
            manager.command(
                viewer,
                &Request {
                    version: PROTOCOL_VERSION,
                    command: "WRKJOB".into(),
                    arguments: vec![format!("JOB({number})")],
                    structured: true,
                },
            )
        })
    })?
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn actual_batch_rejects_foreign_or_closed_original_before_opening_worker_sql() {
    for closed in [false, true] {
        let mut f = Fixture::new_lifecycle(None);
        let d = Dispatch::submit(
            &f,
            &["INSERT INTO public.fixture_markers VALUES ('forbidden')"],
            "",
        );
        let engine = f.service.as_ref().unwrap().database.clone();
        let original = f.service.as_ref().unwrap().lifetime_owner.lease().unwrap();
        let outer = tempfile::tempdir().unwrap();
        let path = outer.path().join("foreign");
        private_directory(&path).unwrap();
        let foreign = Service::bind(&path, &outer.path().join("foreign.sock")).unwrap();
        let lease = if closed {
            f.stop_owner();
            original
        } else {
            foreign.lifetime_owner.lease().unwrap()
        };
        assert!(
            d.manager
                .tick(
                    (engine, None, None, lease),
                    Arc::new(RwLock::new(())),
                    None,
                    d.stop.clone()
                )
                .is_err()
        );
        assert_eq!(f.marker_count(), 0);
        assert_eq!(
            d.manager.witness_job(d.number).unwrap().state,
            crate::scheduler::JobState::Queued
        );
    }
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn cl_batch_admission_rejects_unsupported_or_changed_artifacts_before_sequence() {
    let f = Fixture::new_lifecycle(None);
    Dispatch::publish(&f, &["SELECT 1"]);
    let viewer = f.session.as_ref().unwrap();
    let manager = &f.service.as_ref().unwrap().batch;
    let state = f.root.join(".scheduler/state.json");
    let before = fs::read(&state).unwrap();
    for (args, expected) in [
        ("CMD(CALL PGM(QGPL/SQLBATCH) PARM('x'))", "parameters"),
        (
            "CMD(CALL PGM(QGPL/SQLBATCH) DSPMODE(*CHANNEL))",
            "display channel",
        ),
        (
            "CMD(CALL PGM(QGPL/SQLBATCH)) AT(2030-01-01T00:00:00) TIMEZONE(Etc/UTC) REPEAT(*DAILY) COUNT(*UNBOUNDED) WINDOW(1) GRACE(30) MISSED(*SKIP)",
            "cursor materialization",
        ),
    ] {
        let error = scope(viewer, || {
            manager.command(
                viewer,
                &Request {
                    version: PROTOCOL_VERSION,
                    command: "SBMJOB".into(),
                    arguments: crate::cl::tokenize(args).unwrap(),
                    structured: true,
                },
            )
        })
        .unwrap_err();
        assert!(
            error.to_string().contains(expected),
            "wrong rejection branch: {error}"
        );
        assert_eq!(
            fs::read(&state).unwrap(),
            before,
            "rejected program must not allocate sequence/persist cursor"
        );
    }
    let path = f.root.join("QGPL/SQLBATCH");
    for (attribute, bytes) in [
        ("CLJOB1", &b"L400CLJOB1\nPGM\nINVALID\nENDPGM"[..]),
        ("CLJOB2", &b"L400CLJOB2\nnot-approved"[..]),
        (
            "CLJOB1",
            &b"L400CLJOB1\nPGM\nRUNSQL SQL('SELECT 9')\nENDPGM"[..],
        ),
    ] {
        fs::write(&path, bytes).unwrap();
        xattr::set(
            &path,
            crate::object::L400_OBJATTR_ATTR,
            attribute.as_bytes(),
        )
        .unwrap();
        assert!(
            scope(viewer, || manager.command(
                viewer,
                &Request {
                    version: PROTOCOL_VERSION,
                    command: "SBMJOB".into(),
                    arguments: crate::cl::tokenize("CMD(CALL PGM(QGPL/SQLBATCH))").unwrap(),
                    structured: true
                }
            ))
            .is_err()
        );
        assert_eq!(fs::read(&state).unwrap(), before);
    }
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn threaded_cl_sql_uses_explicit_jobd_library_context_and_same_original() {
    let mut f = Fixture::new_lifecycle(None);
    let viewer = f.session.as_ref().unwrap();
    for (command, args) in [
        (
            "L400CRTCLS",
            "CLS(QGPL/BOUND) CPUSEC(10) MEMMB(512) TIMEOUT(10)",
        ),
        (
            "L400CRTJOBD",
            "JOBD(QGPL/SQLDESC) CLS(QGPL/BOUND) CURLIB(QSYS) INLLIBL(QSYS QGPL)",
        ),
    ] {
        let response = scope(viewer, || {
            crate::service::batch::definitions::command(
                viewer,
                &Request {
                    version: PROTOCOL_VERSION,
                    command: command.into(),
                    arguments: crate::cl::tokenize(args).unwrap(),
                    structured: true,
                },
            )
        })
        .unwrap();
        assert!(response.succeeded());
    }
    let d = Dispatch::submit(
        &f,
        &["INSERT INTO public.fixture_markers VALUES ('jobd-context')"],
        "JOBD(QGPL/SQLDESC)",
    );
    d.tick(&f);
    assert!(d.boundary().response_succeeded);
    assert_eq!(f.marker_count(), 1);
    let job = d.manager.witness_job(d.number).unwrap();
    assert_eq!(job.context.current_library, "QSYS");
    keep_unknown(&d.view(&f));
    d.finish();
    assert_eq!(
        d.manager.witness_job(d.number).unwrap().state,
        crate::scheduler::JobState::Interrupted
    );
}
