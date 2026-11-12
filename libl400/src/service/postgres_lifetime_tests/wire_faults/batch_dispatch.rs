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
    fn start(f: &Fixture, queries: &[&str]) -> Self {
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
        let manager = f.service.as_ref().unwrap().batch.clone();
        let probe = Probe::new();
        manager.fixture_sql_dispatch_probe(probe.clone()).unwrap();
        let response = scope(viewer, || {
            manager.command(
                viewer,
                &Request {
                    version: PROTOCOL_VERSION,
                    command: "SBMJOB".into(),
                    arguments: crate::cl::tokenize("CMD(CALL PGM(QGPL/SQLBATCH)) JOB(SQLREAL)")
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
        let dispatch = Self {
            manager,
            probe,
            number,
            stop: Arc::new(AtomicBool::new(false)),
        };
        let service = f.service.as_ref().unwrap();
        dispatch
            .manager
            .tick(
                (
                    service.database.clone(),
                    None,
                    None,
                    service.lifetime_owner.lease().unwrap(),
                ),
                Arc::new(RwLock::new(())),
                None,
                dispatch.stop.clone(),
            )
            .unwrap();
        dispatch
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
    assert!(b.response_succeeded && b.root_error.is_none() && !b.database_retained);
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
