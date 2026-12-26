//! Actual linked Rust state, authenticated provider and Resource Job. No SQL,
//! compiler, native worker, controlled ending or historical namespace is used.
use super::*;
use crate::service::{
    activation::{
        Error,
        binder::{
            Arguments, Export,
            imports::{
                Import,
                resources::{self, mixed},
            },
        },
    },
    own_services::{Job, Program, ReviewedService, ReviewedServices},
};
use std::sync::{
    RwLock,
    atomic::{AtomicUsize, Ordering},
};

#[derive(Default)]
struct Probe {
    created: AtomicUsize,
    invoked: AtomicUsize,
    dropped: AtomicUsize,
    cancel_on_drop: std::sync::Mutex<Option<Arc<AtomicBool>>>,
}
struct State {
    probe: Arc<Probe>,
    root: bool,
    panic_drop: bool,
}
impl Drop for State {
    fn drop(&mut self) {
        self.probe.dropped.fetch_add(1, Ordering::SeqCst);
        if let Some(stop) = self.probe.cancel_on_drop.lock().unwrap().as_ref() {
            stop.store(true, Ordering::SeqCst);
        }
        assert!(!self.panic_drop, "own finite linked Rust disposal failure");
    }
}
fn entry(
    state: &mut State,
    _: &mut Arguments<'_>,
    context: &mut resources::Context<'_, '_, mixed::State>,
) -> Result<Option<String>, String> {
    state.probe.invoked.fetch_add(1, Ordering::SeqCst);
    if state.root {
        context.invoke("LEAF", &[], |_| ())?;
    }
    Ok(None)
}
fn export() -> Export {
    Export {
        name: "RUN".into(),
        native_symbol: "own_close_probe".into(),
        semantic_version: 1,
        parameters: vec![],
        result: None,
        context: resources::CONTEXT.into(),
    }
}
fn registry(
    root: bool,
    imports: Vec<Import>,
    probe: Arc<Probe>,
    panic_drop: bool,
    fail_create: bool,
) -> Result<crate::service::activation::binder::Registry<mixed::State>, Error> {
    mixed::rust_registry(
        resources::descriptor(
            if root { "ACTIVE" } else { "LEAF" }.into(),
            "own-linked-Rust-close-probe".into(),
            vec![export()],
        ),
        resources::profile(imports),
        resources::Requirements {
            cl: true,
            sql: false,
            display: None,
        },
        b"linked-close-probe-v1".to_vec(),
        entry,
        move || {
            if fail_create {
                return Err("own finite constructor failure".into());
            }
            probe.created.fetch_add(1, Ordering::SeqCst);
            Ok(State {
                probe: probe.clone(),
                root,
                panic_drop,
            })
        },
    )
}
struct Active {
    job: Job,
    program: Program,
    catalog: Arc<RwLock<()>>,
    root: Arc<Probe>,
    leaf: Arc<Probe>,
}
impl Active {
    fn new(f: &mut Fixture, root_panic: bool, leaf_panic: bool, leaf_fail: bool) -> Self {
        let root = Arc::new(Probe::default());
        let leaf = Arc::new(Probe::default());
        let lp = leaf.clone();
        let leaf_candidate =
            ReviewedService::rust("QGPL/LEAF".into(), "leaf-close-id".into(), move || {
                registry(false, vec![], lp.clone(), leaf_panic, leaf_fail)
            })
            .unwrap();
        let pin = Import {
            alias: "LEAF".into(),
            service: "QGPL/LEAF".into(),
            object_id: "leaf-close-id".into(),
            artifact_sha256: crate::spool::digest(leaf_candidate.artifact()),
            export: export(),
        };
        let rp = root.clone();
        let root_candidate =
            ReviewedService::rust("QGPL/ACTIVE".into(), "root-close-id".into(), move || {
                registry(true, vec![pin.clone()], rp.clone(), root_panic, false)
            })
            .unwrap();
        let program = Program::from_service(
            "QGPL/ACTIVE".into(),
            "root-close-id".into(),
            root_candidate.artifact(),
            "RUN",
        )
        .unwrap();
        original_scope(f.viewer(), || {
            for (name, id, bytes) in [
                ("ACTIVE", "root-close-id", root_candidate.artifact()),
                ("LEAF", "leaf-close-id", leaf_candidate.artifact()),
            ] {
                let path = crate::object::create_object_with_metadata(
                    &f.root.path().join("QGPL"),
                    name,
                    "*SRVPGM",
                    Some("SRVPGM"),
                    None,
                )
                .unwrap();
                fs::write(&path, bytes).unwrap();
                xattr::set(&path, crate::object::L400_ID_ATTR, id.as_bytes()).unwrap();
            }
        });
        let provider = ReviewedServices::new(vec![root_candidate, leaf_candidate])
            .unwrap()
            .bind(f.root.path(), &f.viewer().lifetime)
            .unwrap();
        let catalog = Arc::new(RwLock::new(()));
        let session = f.worker.as_mut().unwrap();
        original_scope(session, || provider.admit(session, "QGPL/ACTIVE", &catalog)).unwrap();
        original_scope(session, || provider.admit(session, "QGPL/LEAF", &catalog)).unwrap();
        session.writer_catalog = Some(catalog.clone());
        session.own_services = Some(provider);
        Self {
            job: Job::for_channel(),
            program,
            catalog,
            root,
            leaf,
        }
    }
    fn invoke(&mut self, f: &mut Fixture) -> io::Result<String> {
        let session = f.worker.as_mut().unwrap();
        let lease = session.lifetime.clone();
        let context = session.context.clone();
        crate::storage::with_runtime_lifetime(&lease, || {
            crate::context::with_context(&context, || {
                self.job
                    .invoke(session, &self.program, &[], self.catalog.clone())
            })
        })?
    }
    fn finish(
        &mut self,
        f: &Fixture,
    ) -> Option<
        crate::service::activation::binder::imports::resources::host::lifecycle::Completed<()>,
    > {
        let (completed, report) = self.job.finish_with_report(f.worker.as_ref().unwrap());
        f.control().note_resource_cleanup(report);
        completed
    }
    fn counts(&self, created: usize, invoked: usize, dropped: usize) {
        for p in [&self.root, &self.leaf] {
            assert_eq!(p.created.load(Ordering::SeqCst), created);
            assert_eq!(p.invoked.load(Ordering::SeqCst), invoked);
            assert_eq!(p.dropped.load(Ordering::SeqCst), dropped);
        }
    }
}
fn observed(f: &Fixture, resource: &str) {
    let response = f.query().unwrap();
    Fixture::conservative(&response);
    assert_eq!(
        Fixture::fact(&response, "LAST_RESOURCE_FINISH_BOUNDARY"),
        resource
    );
    assert_eq!(
        Fixture::fact(&response, "SQL_FINISH_BOUNDARY"),
        "NO_SQL_AT_FINISH_BOUNDARY"
    );
}
#[test]
fn actual_active_linked_rust_finish_closes_two_invoked_states_once_and_reports_boundary() {
    let mut f = Fixture::new();
    let mut active = Active::new(&mut f, false, false, false);
    active.invoke(&mut f).unwrap();
    active.counts(1, 1, 0);
    assert!(f.worker.as_ref().unwrap().database.is_none());
    assert!(f.worker.as_ref().unwrap().resource_job.is_some());
    let completed = active.finish(&f).unwrap();
    assert!(completed.value.is_ok() && completed.teardown.succeeded());
    assert_eq!(completed.teardown.states_attempted, 2);
    assert_eq!(completed.teardown.images_attempted, 0);
    assert!(completed.retained.is_none());
    active.counts(1, 1, 1);
    observed(&f, "TEARDOWN_RETURNED_SUCCESS");
    assert!(active.invoke(&mut f).is_err());
    assert!(active.job.finish().is_none());
    active.counts(1, 1, 1);
    assert!(
        f.root
            .path()
            .join(".jobs")
            .join(&f.worker.as_ref().unwrap().job_id)
            .exists()
    );
}
#[test]
fn actual_two_disposal_panics_are_errors_not_abort_success_or_replay() {
    const {
        assert!(
            cfg!(panic = "unwind"),
            "This fixture qualifies unwind, never panic=abort"
        );
    }
    let mut f = Fixture::new();
    let mut active = Active::new(&mut f, true, true, false);
    active.invoke(&mut f).unwrap();
    let mut completed = active.finish(&f).unwrap();
    assert!(!completed.teardown.succeeded());
    assert_eq!(completed.teardown.states_attempted, 2);
    assert_eq!(completed.teardown.errors.len(), 2);
    active.counts(1, 1, 1);
    observed(&f, "TEARDOWN_FAILURE_OBSERVED");
    assert!(
        !completed
            .retained
            .as_mut()
            .unwrap()
            .finish_pending()
            .succeeded()
    );
    assert!(active.job.finish().is_none());
    assert!(active.invoke(&mut f).is_err());
    active.counts(1, 1, 1);
}
#[test]
fn actual_single_disposal_panic_does_not_skip_the_other_state() {
    let mut f = Fixture::new();
    let mut active = Active::new(&mut f, true, false, false);
    active.invoke(&mut f).unwrap();
    let completed = active.finish(&f).unwrap();
    assert_eq!(completed.teardown.errors.len(), 1);
    assert_eq!(completed.teardown.states_attempted, 2);
    assert!(completed.retained.is_some());
    active.counts(1, 1, 1);
    observed(&f, "TEARDOWN_FAILURE_OBSERVED");
}
#[test]
fn actual_constructor_failure_does_not_certify_entry_or_constructed_leaf() {
    let mut f = Fixture::new();
    let mut active = Active::new(&mut f, false, false, true);
    assert!(active.invoke(&mut f).is_err());
    assert_eq!(active.leaf.created.load(Ordering::SeqCst), 0);
    assert_eq!(active.leaf.invoked.load(Ordering::SeqCst), 0);
    let completed = active.finish(&f).unwrap();
    assert!(completed.teardown.succeeded());
    assert_eq!(completed.teardown.states_attempted, 1);
    assert_eq!(active.root.dropped.load(Ordering::SeqCst), 1);
    observed(&f, "TEARDOWN_RETURNED_SUCCESS");
    // Only teardown returned; the failed invocation was never successful delivery.
}
#[test]
fn actual_active_finish_cannot_be_associated_to_another_session() {
    let mut f = Fixture::new();
    let mut active = Active::new(&mut f, false, false, false);
    active.invoke(&mut f).unwrap();
    let (completed, report) = active.job.finish_with_report(f.viewer());
    assert!(completed.unwrap().teardown.succeeded());
    active.counts(1, 1, 1);
    f.control().note_resource_cleanup(report);
    assert_eq!(
        Fixture::fact(&f.query().unwrap(), "LAST_RESOURCE_FINISH_BOUNDARY"),
        "NOT_RECORDED"
    );
}
#[test]
fn cancelled_observer_cannot_deliver_a_real_active_finish_observation() {
    let mut f = Fixture::new();
    let mut active = Active::new(&mut f, false, false, false);
    active.invoke(&mut f).unwrap();
    active.finish(&f).unwrap();
    crate::cancellation::scope(Arc::new(AtomicBool::new(true)), || {
        assert!(f.query().is_err())
    });
    observed(&f, "TEARDOWN_RETURNED_SUCCESS");
    active.counts(1, 1, 1);
}
#[test]
fn original_owner_loss_withholds_observation_but_local_teardown_still_runs() {
    let mut f = Fixture::new();
    let mut active = Active::new(&mut f, false, false, false);
    active.invoke(&mut f).unwrap();
    f.service.take();
    assert!(active.invoke(&mut f).is_err());
    // Teardown drops only its already-owned in-process states. No new entry or IO.
    let completed = active.finish(&f).unwrap();
    assert!(completed.teardown.succeeded());
    assert_eq!(completed.teardown.states_attempted, 2);
    assert!(completed.retained.is_none());
    active.counts(1, 1, 1);
    assert!(f.query().is_err());
}

#[test]
fn cancellation_during_actual_disposal_withholds_delivery_without_replaying_close() {
    let mut f = Fixture::new();
    let mut active = Active::new(&mut f, false, false, false);
    active.invoke(&mut f).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    *active.root.cancel_on_drop.lock().unwrap() = Some(stop.clone());
    crate::cancellation::scope(stop.clone(), || {
        let completed = active.finish(&f).unwrap();
        assert!(completed.teardown.succeeded());
        assert_eq!(completed.teardown.states_attempted, 2);
        assert!(stop.load(Ordering::SeqCst));
        assert!(f.query().is_err());
    });
    active.counts(1, 1, 1);
    observed(&f, "TEARDOWN_RETURNED_SUCCESS");
    assert!(active.job.finish().is_none());
    active.counts(1, 1, 1);
}

#[path = "active_resource/lifetime.rs"]
mod lifetime;
