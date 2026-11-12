//! Direct production RunningJob/Active, no service wrapper to lend ambient authority.
use super::*;
use crate::service::activation::binder::imports::{
    Limits,
    resources::host::{
        admission::Active as RunningActive,
        lifecycle::{JobView, Registration, RunningJob},
    },
};
use std::cell::Cell;

fn registrations(active: &Active) -> Vec<Registration> {
    let leaf = registry(false, vec![], active.leaf.clone(), false, false).unwrap();
    let pin = Import {
        alias: "LEAF".into(),
        service: "QGPL/LEAF".into(),
        object_id: "leaf-close-id".into(),
        artifact_sha256: crate::spool::digest(&leaf.artifact().unwrap()),
        export: export(),
    };
    let root = registry(true, vec![pin], active.root.clone(), false, false).unwrap();
    vec![
        Registration::rust("QGPL/ACTIVE".into(), "root-close-id".into(), root).unwrap(),
        Registration::rust("QGPL/LEAF".into(), "leaf-close-id".into(), leaf).unwrap(),
    ]
}
fn start(f: &mut Fixture, a: &Active) -> RunningJob {
    f.worker
        .as_mut()
        .unwrap()
        .start_resource_host_guarded(registrations(a), a.catalog.clone(), None)
        .unwrap_or_else(|e| panic!("{}", e.error))
}
fn active_start(f: &mut Fixture, a: &Active) -> RunningActive {
    let session = f.worker.as_mut().unwrap();
    session
        .own_services
        .clone()
        .unwrap()
        .start(session, "QGPL/ACTIVE", a.catalog.clone())
        .unwrap_or_else(|e| panic!("{}", e.error))
}
fn invoke(view: &mut JobView<'_>, output: &mut [u8]) -> Result<usize, Error> {
    let index = view
        .roots()
        .iter()
        .position(|r| r.reference() == "QGPL/ACTIVE")
        .unwrap();
    view.invoke(
        index,
        "RUN",
        &[],
        Limits {
            work: 100,
            calls: 8,
            depth: 4,
        },
        output,
        None,
    )
}
#[test]
fn direct_running_constructor_rejects_closed_original_before_creating_a_job() {
    let mut f = Fixture::new();
    let a = Active::new(&mut f, false, false, false);
    let regs = registrations(&a);
    f.service.take();
    let result =
        f.worker
            .as_mut()
            .unwrap()
            .start_resource_host_guarded(regs, a.catalog.clone(), None);
    assert!(result.is_err());
    assert!(f.worker.as_ref().unwrap().resource_job.is_none());
    a.counts(0, 0, 0);
}
#[test]
fn direct_active_constructor_rejects_closed_original() {
    let mut f = Fixture::new();
    let a = Active::new(&mut f, false, false, false);
    let provider = f.worker.as_ref().unwrap().own_services.clone().unwrap();
    f.service.take();
    assert!(
        provider
            .start(f.worker.as_mut().unwrap(), "QGPL/ACTIVE", a.catalog.clone())
            .is_err()
    );
    assert!(f.worker.as_ref().unwrap().resource_job.is_none());
    a.counts(0, 0, 0);
}
#[test]
fn direct_entry_installs_original_scope_and_restores_empty_caller_scope() {
    let mut f = Fixture::new();
    let a = Active::new(&mut f, false, false, false);
    let mut job = start(&mut f, &a);
    assert!(crate::storage::runtime_lifetime().is_none());
    let before = crate::context::current();
    let lease = f.worker.as_ref().unwrap().lifetime.clone();
    let expected = f.worker.as_ref().unwrap().context.clone();
    job.enter(f.worker.as_mut().unwrap(), |v| {
        assert!(
            crate::storage::runtime_lifetime()
                .unwrap()
                .same_original(&lease)
        );
        let current = crate::context::current().unwrap();
        assert_eq!(current.root, expected.root);
        assert_eq!(current.identity, expected.identity);
        invoke(v, &mut [165; 512]).map(|_| ())
    })
    .unwrap();
    assert!(crate::storage::runtime_lifetime().is_none());
    assert_eq!(
        crate::context::current().map(|c| c.root),
        before.map(|c| c.root)
    );
    assert!(job.complete(Ok(())).teardown.succeeded());
    a.counts(1, 1, 1);
}
#[test]
fn foreign_ambient_original_cannot_be_replaced_at_constructor_or_entry() {
    let mut f = Fixture::new();
    let a = Active::new(&mut f, false, false, false);
    let other = Fixture::new();
    let lease = other.viewer().lifetime.clone();
    crate::storage::with_runtime_lifetime(&lease, || {
        let result = f.worker.as_mut().unwrap().start_resource_host_guarded(
            registrations(&a),
            a.catalog.clone(),
            None,
        );
        assert!(result.is_err());
        assert!(f.worker.as_ref().unwrap().resource_job.is_none());
        assert!(
            crate::storage::runtime_lifetime()
                .unwrap()
                .same_original(&lease)
        );
    })
    .unwrap();
    let mut job = start(&mut f, &a);
    let called = Cell::new(false);
    crate::storage::with_runtime_lifetime(&lease, || {
        assert!(
            job.enter(f.worker.as_mut().unwrap(), |_| {
                called.set(true);
                Ok(())
            })
            .is_err()
        );
        assert!(
            crate::storage::runtime_lifetime()
                .unwrap()
                .same_original(&lease)
        );
    })
    .unwrap();
    assert!(!called.get());
    assert!(job.complete(Ok(())).teardown.succeeded());
    a.counts(0, 0, 0);
}
#[test]
fn same_metadata_with_another_original_lease_does_not_adopt_running_job() {
    let mut f = Fixture::new();
    let a = Active::new(&mut f, false, false, false);
    let mut job = start(&mut f, &a);
    let other = Fixture::new();
    let original = f.worker.as_ref().unwrap().lifetime.clone();
    f.worker.as_mut().unwrap().lifetime = other.viewer().lifetime.clone();
    let called = Cell::new(false);
    assert!(
        job.enter(f.worker.as_mut().unwrap(), |_| {
            called.set(true);
            Ok(())
        })
        .is_err()
    );
    assert!(job.no_sql_close_owner(f.worker.as_ref().unwrap()).is_err());
    assert!(!called.get());
    f.worker.as_mut().unwrap().lifetime = original;
    assert!(job.complete(Ok(())).teardown.succeeded());
}
#[test]
fn active_entry_after_original_close_runs_no_callback_but_can_finish_local_states() {
    let mut f = Fixture::new();
    let a = Active::new(&mut f, false, false, false);
    let mut active = active_start(&mut f, &a);
    active
        .enter(f.worker.as_mut().unwrap(), |v| {
            invoke(v, &mut [165; 512]).map(|_| ())
        })
        .unwrap();
    a.counts(1, 1, 0);
    f.service.take();
    let called = Cell::new(false);
    assert!(
        active
            .enter(f.worker.as_mut().unwrap(), |_| {
                called.set(true);
                Ok(())
            })
            .is_err()
    );
    assert!(!called.get());
    let done = active.complete(Ok(()));
    assert!(done.teardown.succeeded());
    assert_eq!(done.teardown.states_attempted, 2);
    a.counts(1, 1, 1);
}
#[test]
fn borrowed_view_rejects_revocation_and_enclosing_body_cannot_accept_it() {
    let mut f = Fixture::new();
    let a = Active::new(&mut f, false, false, false);
    let mut job = start(&mut f, &a);
    let service = f.service.take().unwrap();
    let mut output = [165; 512];
    let result = job.enter(f.worker.as_mut().unwrap(), |v| {
        invoke(v, &mut [165; 512])?;
        drop(service);
        assert!(invoke(v, &mut output).is_err());
        Ok(()) // Deliberately catch the rejection.
    });
    assert!(result.is_err());
    assert_eq!(output, [165; 512]);
    let done = job.complete(Ok(()));
    assert!(done.teardown.succeeded());
    a.counts(1, 1, 1);
}
#[test]
fn cancellation_during_guard_never_creates_a_job_or_runs_a_factory() {
    let mut f = Fixture::new();
    let a = Active::new(&mut f, false, false, false);
    let flag = Arc::new(AtomicBool::new(false));
    let stop = flag.clone();
    let guard = Arc::new(move || {
        stop.store(true, Ordering::SeqCst);
        Ok(())
    });
    crate::cancellation::scope(flag, || {
        assert!(
            f.worker
                .as_mut()
                .unwrap()
                .start_resource_host_guarded(registrations(&a), a.catalog.clone(), Some(guard))
                .is_err()
        );
    });
    assert!(f.worker.as_ref().unwrap().resource_job.is_none());
    a.counts(0, 0, 0);
}
#[test]
fn direct_body_unwind_restores_scope_and_poisoned_job_cannot_reenter() {
    let mut f = Fixture::new();
    let a = Active::new(&mut f, false, false, false);
    let mut job = start(&mut f, &a);
    let before = crate::context::current();
    assert!(
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _: Result<(), Error> = job.enter(f.worker.as_mut().unwrap(), |v| {
                invoke(v, &mut [165; 512])?;
                panic!("own direct body unwind")
            });
        }))
        .is_err()
    );
    assert!(crate::storage::runtime_lifetime().is_none());
    assert_eq!(
        crate::context::current().map(|c| c.root),
        before.map(|c| c.root)
    );
    assert!(job.enter(f.worker.as_mut().unwrap(), |_| Ok(())).is_err());
    assert!(job.complete(Ok(())).teardown.succeeded());
    a.counts(1, 1, 1);
}
#[test]
fn running_context_retains_original_lock_after_sessions_service_and_cache_are_gone() {
    let mut f = Fixture::new();
    let a = Active::new(&mut f, false, false, false);
    let mut job = start(&mut f, &a);
    job.enter(f.worker.as_mut().unwrap(), |v| {
        invoke(v, &mut [165; 512]).map(|_| ())
    })
    .unwrap();
    f.worker.take();
    f.viewer.take();
    f.service.take();
    f.control.take();
    f.manager.take();
    crate::storage::close_sled_under(f.root.path()).unwrap();
    assert!(crate::service::lifetime::Owner::acquire(f.root.path()).is_err());
    assert!(job.complete(Ok(())).teardown.succeeded());
    a.counts(1, 1, 1);
    assert!(crate::service::lifetime::Owner::acquire(f.root.path()).is_ok());
}
#[test]
fn replacing_original_lock_permanently_revokes_direct_entry_without_replay() {
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = Fixture::new();
    let a = Active::new(&mut f, false, false, false);
    let mut job = start(&mut f, &a);
    job.enter(f.worker.as_mut().unwrap(), |v| {
        invoke(v, &mut [165; 512]).map(|_| ())
    })
    .unwrap();
    let lock = f.root.path().join(".runtime.lock");
    let old = f.root.path().join("original-lock");
    fs::rename(&lock, &old).unwrap();
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&lock)
        .unwrap();
    assert!(job.enter(f.worker.as_mut().unwrap(), |_| Ok(())).is_err());
    fs::remove_file(&lock).unwrap();
    fs::rename(&old, &lock).unwrap();
    assert!(job.enter(f.worker.as_mut().unwrap(), |_| Ok(())).is_err());
    assert!(job.complete(Ok(())).teardown.succeeded());
    a.counts(1, 1, 1);
}

#[test]
fn borrowed_view_cannot_use_a_foreign_execution_context_inside_the_same_runtime() {
    let mut f = Fixture::new();
    let a = Active::new(&mut f, false, false, false);
    let mut job = start(&mut f, &a);
    let other = Fixture::new();
    let mut output = [165; 512];
    job.enter(f.worker.as_mut().unwrap(), |view| {
        crate::context::with_context(&other.viewer().context, || {
            assert!(invoke(view, &mut output).is_err())
        });
        assert_eq!(output, [165; 512]);
        Ok(())
    })
    .unwrap();
    assert!(job.complete(Ok(())).teardown.succeeded());
    a.counts(0, 0, 0);
}
#[test]
fn context_refresh_is_origin_bound_and_restored_without_claiming_a_sql_transition() {
    let mut f = Fixture::new();
    let a = Active::new(&mut f, false, false, false);
    let mut job = start(&mut f, &a);
    let caller = crate::context::current();
    let original = f.worker.as_ref().unwrap().context.clone();
    assert!(crate::context::update_scoped_context(&original, &original).is_err());
    job.enter(f.worker.as_mut().unwrap(), |_| {
        let mut next = original.clone();
        next.current_library = "OTHER".into();
        crate::context::update_scoped_context(&original, &next)?;
        assert_eq!(crate::context::current().unwrap().current_library, "OTHER");
        let mut foreign = next.clone();
        foreign.root = foreign.root.join("foreign");
        assert!(crate::context::update_scoped_context(&next, &foreign).is_err());
        assert_eq!(crate::context::current().unwrap().root, original.root);
        crate::context::update_scoped_context(&next, &original)?;
        Ok(())
    })
    .unwrap();
    assert_eq!(
        crate::context::current().map(|c| c.root),
        caller.map(|c| c.root)
    );
    assert!(job.complete(Ok(())).teardown.succeeded());
    a.counts(0, 0, 0);
}
#[test]
fn actual_failed_disposal_retains_original_lock_until_retained_context_drop() {
    let mut f = Fixture::new();
    let a = Active::new(&mut f, true, false, false);
    let mut active = active_start(&mut f, &a);
    active
        .enter(f.worker.as_mut().unwrap(), |v| {
            invoke(v, &mut [165; 512]).map(|_| ())
        })
        .unwrap();
    let mut done = active.complete(Ok(()));
    assert!(!done.teardown.succeeded());
    assert_eq!(done.teardown.states_attempted, 2);
    let retained = done.retained.take().unwrap();
    a.counts(1, 1, 1);
    f.worker.take();
    f.viewer.take();
    f.service.take();
    f.control.take();
    f.manager.take();
    crate::storage::close_sled_under(f.root.path()).unwrap();
    assert!(crate::service::lifetime::Owner::acquire(f.root.path()).is_err());
    drop(retained);
    assert!(crate::service::lifetime::Owner::acquire(f.root.path()).is_ok());
    a.counts(1, 1, 1);
}

struct Builders {
    armed: Arc<AtomicBool>,
    observations: Arc<std::sync::Mutex<Vec<(bool, bool)>>>,
    stop: Arc<AtomicBool>,
}
fn instrument_builders(f: &mut Fixture, a: &Active, cancel: bool, fail: bool) -> Builders {
    let armed = Arc::new(AtomicBool::new(false));
    let observations = Arc::new(std::sync::Mutex::new(Vec::new()));
    let stop = Arc::new(AtomicBool::new(false));
    let expected = f.worker.as_ref().unwrap().context.clone();
    let make = |root: bool, imports: Vec<Import>, probe: Arc<Probe>| {
        let armed = armed.clone();
        let observations = observations.clone();
        let stop = stop.clone();
        let expected = expected.clone();
        move || {
            if armed.load(Ordering::SeqCst) {
                let scoped = crate::storage::runtime_lifetime().is_some();
                let context = crate::context::current().is_some_and(|c| {
                    c.root == expected.root
                        && c.identity == expected.identity
                        && c.qtemp == expected.qtemp
                });
                observations.lock().unwrap().push((scoped, context));
                if root && cancel {
                    stop.store(true, Ordering::SeqCst);
                }
                if root && fail {
                    return Err(Error::Invalid("own finite builder failure"));
                }
            }
            registry(root, imports.clone(), probe.clone(), false, false)
        }
    };
    let leaf = ReviewedService::rust(
        "QGPL/LEAF".into(),
        "leaf-close-id".into(),
        make(false, vec![], a.leaf.clone()),
    )
    .unwrap();
    let pin = Import {
        alias: "LEAF".into(),
        service: "QGPL/LEAF".into(),
        object_id: "leaf-close-id".into(),
        artifact_sha256: crate::spool::digest(leaf.artifact()),
        export: export(),
    };
    let root = ReviewedService::rust(
        "QGPL/ACTIVE".into(),
        "root-close-id".into(),
        make(true, vec![pin], a.root.clone()),
    )
    .unwrap();
    let provider = ReviewedServices::new(vec![root, leaf])
        .unwrap()
        .bind(f.root.path(), &f.viewer().lifetime)
        .unwrap();
    let session = f.worker.as_mut().unwrap();
    original_scope(session, || {
        provider.admit(session, "QGPL/ACTIVE", &a.catalog)
    })
    .unwrap();
    original_scope(session, || provider.admit(session, "QGPL/LEAF", &a.catalog)).unwrap();
    session.own_services = Some(provider);
    armed.store(true, Ordering::SeqCst);
    Builders {
        armed,
        observations,
        stop,
    }
}
#[test]
fn provisioning_builders_receive_original_scope_before_registration() {
    let mut f = Fixture::new();
    let a = Active::new(&mut f, false, false, false);
    let builders = instrument_builders(&mut f, &a, false, false);
    let mut active = active_start(&mut f, &a);
    assert_eq!(
        *builders.observations.lock().unwrap(),
        [(true, true), (true, true)]
    );
    assert!(crate::storage::runtime_lifetime().is_none());
    assert!(builders.armed.load(Ordering::SeqCst));
    active
        .enter(f.worker.as_mut().unwrap(), |v| {
            invoke(v, &mut [165; 512]).map(|_| ())
        })
        .unwrap();
    assert!(active.complete(Ok(())).teardown.succeeded());
    a.counts(1, 1, 1);
}
#[test]
fn provisioning_cancellation_stops_before_the_next_builder_or_job_creation() {
    let mut f = Fixture::new();
    let a = Active::new(&mut f, false, false, false);
    let builders = instrument_builders(&mut f, &a, true, false);
    let provider = f.worker.as_ref().unwrap().own_services.clone().unwrap();
    crate::cancellation::scope(builders.stop.clone(), || {
        assert!(
            provider
                .start(f.worker.as_mut().unwrap(), "QGPL/ACTIVE", a.catalog.clone())
                .is_err()
        );
    });
    assert_eq!(*builders.observations.lock().unwrap(), [(true, true)]);
    assert!(f.worker.as_ref().unwrap().resource_job.is_none());
    a.counts(0, 0, 0);
    assert!(crate::storage::runtime_lifetime().is_none());
}
#[test]
fn provisioning_builder_failure_restores_scope_and_runs_no_later_builder_or_state() {
    let mut f = Fixture::new();
    let a = Active::new(&mut f, false, false, false);
    let builders = instrument_builders(&mut f, &a, false, true);
    let provider = f.worker.as_ref().unwrap().own_services.clone().unwrap();
    let before = crate::context::current();
    assert!(
        provider
            .start(f.worker.as_mut().unwrap(), "QGPL/ACTIVE", a.catalog.clone())
            .is_err()
    );
    assert_eq!(*builders.observations.lock().unwrap(), [(true, true)]);
    assert!(f.worker.as_ref().unwrap().resource_job.is_none());
    a.counts(0, 0, 0);
    assert!(crate::storage::runtime_lifetime().is_none());
    assert_eq!(
        crate::context::current().map(|c| c.root),
        before.map(|c| c.root)
    );
}
#[test]
fn provisioning_foreign_runtime_is_rejected_before_any_builder() {
    let mut f = Fixture::new();
    let a = Active::new(&mut f, false, false, false);
    let builders = instrument_builders(&mut f, &a, false, false);
    let other = Fixture::new();
    let provider = f.worker.as_ref().unwrap().own_services.clone().unwrap();
    crate::storage::with_runtime_lifetime(&other.viewer().lifetime, || {
        assert!(
            provider
                .start(f.worker.as_mut().unwrap(), "QGPL/ACTIVE", a.catalog.clone())
                .is_err()
        );
    })
    .unwrap();
    assert!(builders.observations.lock().unwrap().is_empty());
    assert!(f.worker.as_ref().unwrap().resource_job.is_none());
    a.counts(0, 0, 0);
}
