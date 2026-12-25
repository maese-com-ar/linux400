//! Real Rust/noSQL embedding factory, Job and Bound on fresh owned roots.
use super::*;
use crate::service::activation::{
    Error,
    binder::{Export, imports::resources},
};
use crate::service::{Service, Session};
use std::{
    fs,
    os::unix::net::UnixStream,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};
#[derive(Default)]
struct Probe {
    factory: AtomicUsize,
    created: AtomicUsize,
    invoked: AtomicUsize,
    dropped: AtomicUsize,
    panic_drop: AtomicBool,
    observations: Mutex<Vec<(bool, bool)>>,
}
struct State(Arc<Probe>);
impl Drop for State {
    fn drop(&mut self) {
        self.0.dropped.fetch_add(1, Ordering::SeqCst);
        assert!(
            !self.0.panic_drop.load(Ordering::SeqCst),
            "own finite embedding state disposal failure"
        );
    }
}
fn entry(
    s: &mut State,
    _: &mut crate::service::activation::binder::Arguments<'_>,
    _: &mut resources::Context<'_, '_, resources::mixed::State>,
) -> Result<Option<String>, String> {
    s.0.invoked.fetch_add(1, Ordering::SeqCst);
    Ok(None)
}
fn candidate(p: Arc<Probe>) -> ReviewedService {
    ReviewedService::rust("QGPL/EMBED".into(), "embed-id".into(), move || {
        let state = p.clone();
        resources::mixed::rust_registry(
            resources::descriptor(
                "EMBED".into(),
                "own-Rust-embedding".into(),
                vec![Export {
                    name: "RUN".into(),
                    native_symbol: "own_embed".into(),
                    semantic_version: 1,
                    parameters: vec![],
                    result: None,
                    context: resources::CONTEXT.into(),
                }],
            ),
            resources::profile(vec![]),
            resources::Requirements {
                cl: true,
                sql: false,
                display: None,
            },
            b"own-embedding-v1".to_vec(),
            entry,
            move || {
                state.created.fetch_add(1, Ordering::SeqCst);
                Ok(State(state.clone()))
            },
        )
    })
    .unwrap()
}
struct Fixture {
    session: Option<Session>,
    service: Option<Service>,
    root: tempfile::TempDir,
    probe: Arc<Probe>,
    catalog: Arc<RwLock<()>>,
    program: Program,
}
impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        crate::bootstrap_l400_root(root.path()).unwrap();
        let service = Service::bind(root.path(), &root.path().join("s")).unwrap();
        let (channel, _) = UnixStream::pair().unwrap();
        let session = Session::create_with_lifetime(
            root.path(),
            crate::service::peer_credentials(&channel).unwrap(),
            None,
            service.lifetime_owner.lease().unwrap(),
        )
        .unwrap();
        let probe = Arc::new(Probe::default());
        let c = candidate(probe.clone());
        let program =
            Program::from_service("QGPL/EMBED".into(), "embed-id".into(), c.artifact(), "RUN")
                .unwrap();
        crate::storage::with_runtime_lifetime(&session.lifetime, || {
            crate::context::with_context(&session.context, || {
                let path = crate::object::create_object_with_metadata(
                    &root.path().join("QGPL"),
                    "EMBED",
                    "*SRVPGM",
                    Some("SRVPGM"),
                    None,
                )
                .unwrap();
                fs::write(&path, c.artifact()).unwrap();
                xattr::set(&path, crate::object::L400_ID_ATTR, b"embed-id").unwrap();
            })
        })
        .unwrap();
        Self {
            session: Some(session),
            service: Some(service),
            root,
            probe,
            catalog: Arc::new(RwLock::new(())),
            program,
        }
    }
    fn session(&self) -> &Session {
        self.session.as_ref().unwrap()
    }
    fn session_mut(&mut self) -> &mut Session {
        self.session.as_mut().unwrap()
    }
    fn configure(&mut self, mode: &'static str, stop: Arc<AtomicBool>) -> Arc<ReviewedEmbedding> {
        let probe = self.probe.clone();
        let expected = self.session().context.clone();
        let factory = Arc::new(ReviewedEmbedding::new(move || {
            probe.factory.fetch_add(1, Ordering::SeqCst);
            let scoped = crate::storage::runtime_lifetime()
                .is_some_and(|l| l.check_root(&expected.root).is_ok());
            let context = crate::context::current().is_some_and(|c| {
                c.root == expected.root
                    && c.identity == expected.identity
                    && c.qtemp == expected.qtemp
            });
            probe.observations.lock().unwrap().push((scoped, context));
            match mode {
                "error" => return Err(Error::Invalid("own finite factory error")),
                "panic" => panic!("own finite factory unwind"),
                "cancel" => stop.store(true, Ordering::SeqCst),
                _ => {}
            }
            let mut services = ReviewedServices::new(vec![candidate(probe.clone())])?;
            if mode == "bind-error" {
                services.expected_namespace = Some((expected.root.join("other"), (0, 0)));
            }
            Ok(ScopedReviews::new(services))
        }));
        self.session_mut().own_embedding = Some(factory.clone());
        factory
    }
    fn calls(&self) -> usize {
        self.probe.factory.load(Ordering::SeqCst)
    }
    fn scope_observed(&self) {
        assert_eq!(*self.probe.observations.lock().unwrap(), [(true, true)]);
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.session.take();
        self.service.take();
        crate::storage::close_sled_under(self.root.path()).unwrap();
    }
}
fn flag() -> Arc<AtomicBool> {
    Arc::new(AtomicBool::new(false))
}
#[test]
fn real_factory_and_real_rust_job_use_original_scope_and_do_not_reopen_factory() {
    let mut f = Fixture::new();
    let factory = f.configure("ok", flag());
    let mut job = Job::for_channel();
    let before = crate::context::current();
    job.prepare_embedding(f.session_mut()).unwrap();
    f.scope_observed();
    assert!(crate::storage::runtime_lifetime().is_none());
    assert_eq!(
        crate::context::current().map(|c| c.root),
        before.map(|c| c.root)
    );
    let provider = f.session().own_services.clone().unwrap();
    provider
        .admit(f.session(), "QGPL/EMBED", &f.catalog)
        .unwrap();
    f.session_mut().writer_catalog = Some(f.catalog.clone());
    for _ in 0..2 {
        let program = f.program.clone();
        let catalog = f.catalog.clone();
        job.invoke(f.session_mut(), &program, &[], catalog).unwrap();
    }
    assert_eq!(f.calls(), 1);
    assert_eq!(f.probe.created.load(Ordering::SeqCst), 1);
    assert_eq!(f.probe.invoked.load(Ordering::SeqCst), 2);
    assert!(f.session().database.is_none());
    assert!(job.finish().unwrap().teardown.succeeded());
    assert_eq!(f.probe.dropped.load(Ordering::SeqCst), 1);
    assert!(factory.metadata_provider(f.session()).unwrap().is_some());
}
#[test]
fn closed_original_rejects_before_factory_callback() {
    let mut f = Fixture::new();
    f.configure("ok", flag());
    let mut job = Job::for_channel();
    f.service.take();
    assert!(job.prepare_embedding(f.session_mut()).is_err());
    assert_eq!(f.calls(), 0);
}
#[test]
fn cancelled_scope_rejects_before_factory_callback() {
    let mut f = Fixture::new();
    f.configure("ok", flag());
    let mut job = Job::for_channel();
    crate::cancellation::scope(Arc::new(AtomicBool::new(true)), || {
        assert!(job.prepare_embedding(f.session_mut()).is_err())
    });
    assert_eq!(f.calls(), 0);
}
#[test]
fn cancellation_of_a_bound_job_prevents_entry_after_the_scope_unwinds() {
    let mut f = Fixture::new();
    f.configure("ok", flag());
    let mut job = Job::for_channel();
    job.prepare_embedding(f.session_mut()).unwrap();
    f.session()
        .own_services
        .as_ref()
        .unwrap()
        .admit(f.session(), "QGPL/EMBED", &f.catalog)
        .unwrap();
    f.session_mut().writer_catalog = Some(f.catalog.clone());
    let program = f.program.clone();
    let catalog = f.catalog.clone();
    crate::cancellation::scope(Arc::new(AtomicBool::new(true)), || {
        assert!(
            job.invoke(f.session_mut(), &program, &[], catalog.clone())
                .is_err()
        );
    });
    assert!(!crate::cancellation::requested());
    assert!(job.invoke(f.session_mut(), &program, &[], catalog).is_err());
    assert_eq!(f.calls(), 1);
    assert_eq!(f.probe.created.load(Ordering::SeqCst), 0);
    assert_eq!(f.probe.invoked.load(Ordering::SeqCst), 0);
    assert!(job.finish().is_none());
    assert_eq!(f.probe.dropped.load(Ordering::SeqCst), 0);
}

#[test]
fn foreign_original_scope_is_not_replaced_and_does_not_call_factory() {
    let mut f = Fixture::new();
    let other = Fixture::new();
    f.configure("ok", flag());
    let mut job = Job::for_channel();
    let lease = other.session().lifetime.clone();
    crate::storage::with_runtime_lifetime(&lease, || {
        assert!(job.prepare_embedding(f.session_mut()).is_err());
        assert!(
            crate::storage::runtime_lifetime()
                .unwrap()
                .same_original(&lease)
        );
    })
    .unwrap();
    assert_eq!(f.calls(), 0);
}
#[test]
fn factory_error_restores_scopes_and_same_job_never_replays_it() {
    let mut f = Fixture::new();
    let factory = f.configure("error", flag());
    let mut job = Job::for_channel();
    assert!(job.prepare_embedding(f.session_mut()).is_err());
    f.scope_observed();
    assert!(job.prepare_embedding(f.session_mut()).is_err());
    assert_eq!(f.calls(), 1);
    assert!(f.session().own_services.is_none());
    assert!(factory.metadata_provider(f.session()).unwrap().is_none());
    assert!(crate::storage::runtime_lifetime().is_none());
}
#[test]
fn factory_unwind_restores_scopes_and_same_job_stays_failed() {
    let mut f = Fixture::new();
    f.configure("panic", flag());
    let mut job = Job::for_channel();
    let before = crate::context::current();
    assert!(
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(
            || job.prepare_embedding(f.session_mut())
        ))
        .is_err()
    );
    f.scope_observed();
    assert!(crate::storage::runtime_lifetime().is_none());
    assert_eq!(
        crate::context::current().map(|c| c.root),
        before.map(|c| c.root)
    );
    let second = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        job.prepare_embedding(f.session_mut())
    }));
    assert!(second.is_ok_and(|r| r.is_err()));
    assert_eq!(f.calls(), 1);
}
#[test]
fn cancellation_after_factory_return_does_not_publish_provider_or_adopt_services() {
    let mut f = Fixture::new();
    let stop = flag();
    let factory = f.configure("cancel", stop.clone());
    let mut job = Job::for_channel();
    crate::cancellation::scope(stop, || {
        assert!(job.prepare_embedding(f.session_mut()).is_err())
    });
    f.scope_observed();
    assert_eq!(f.calls(), 1);
    assert!(f.session().own_services.is_none());
    assert!(factory.metadata_provider(f.session()).unwrap().is_none());
    assert!(job.prepare_embedding(f.session_mut()).is_err());
    assert_eq!(f.calls(), 1);
}
#[test]
fn bind_failure_keeps_metadata_absent_and_cannot_retry_same_job() {
    let mut f = Fixture::new();
    let factory = f.configure("bind-error", flag());
    let mut job = Job::for_channel();
    assert!(job.prepare_embedding(f.session_mut()).is_err());
    f.scope_observed();
    assert!(factory.metadata_provider(f.session()).unwrap().is_none());
    assert!(job.prepare_embedding(f.session_mut()).is_err());
    assert_eq!(f.calls(), 1);
}
#[test]
fn bound_rejects_a_different_authenticated_session_in_same_original() {
    let mut f = Fixture::new();
    f.configure("ok", flag());
    let mut job = Job::for_channel();
    job.prepare_embedding(f.session_mut()).unwrap();
    let (channel, _) = UnixStream::pair().unwrap();
    let mut other = Session::create_with_lifetime(
        f.root.path(),
        crate::service::peer_credentials(&channel).unwrap(),
        None,
        f.service.as_ref().unwrap().lifetime_owner.lease().unwrap(),
    )
    .unwrap();
    other.own_services = f.session().own_services.clone();
    assert!(job.prepare_embedding(&mut other).is_err());
    assert_eq!(f.calls(), 1);
    assert!(job.finish().is_none());
}
#[test]
fn bound_reuse_rejects_original_close_and_missing_or_replaced_provider() {
    for mode in 0..3 {
        let mut f = Fixture::new();
        f.configure("ok", flag());
        let mut job = Job::for_channel();
        job.prepare_embedding(f.session_mut()).unwrap();
        match mode {
            0 => {
                f.service.take();
            }
            1 => f.session_mut().own_services = None,
            _ => {
                f.session_mut().own_services = Some(
                    ReviewedServices::new(vec![candidate(f.probe.clone())])
                        .unwrap()
                        .bind(f.root.path(), &f.session().lifetime)
                        .unwrap(),
                )
            }
        }
        assert!(job.prepare_embedding(f.session_mut()).is_err());
        assert_eq!(f.calls(), 1);
        assert!(job.finish().is_none());
    }
}
#[test]
fn bound_itself_keeps_original_lock_after_service_sessions_and_cache_drop() {
    let mut f = Fixture::new();
    f.configure("ok", flag());
    let mut job = Job::for_channel();
    job.prepare_embedding(f.session_mut()).unwrap();
    let bound = job.embedding.take().unwrap();
    drop(job);
    f.session.take();
    f.service.take();
    crate::storage::close_sled_under(f.root.path()).unwrap();
    assert!(crate::service::lifetime::Owner::acquire(f.root.path()).is_err());
    drop(bound);
    assert!(crate::service::lifetime::Owner::acquire(f.root.path()).is_ok());
}

#[test]
fn metadata_lock_rejection_does_not_publish_provider_or_shared_epochs() {
    let mut f = Fixture::new();
    let factory = f.configure("ok", flag());
    let mut job = Job::for_channel();
    let lock = factory.current.lock().unwrap();
    assert!(job.prepare_embedding(f.session_mut()).is_err());
    assert!(factory.admissions.lock().unwrap().is_none());
    drop(lock);
    assert!(factory.metadata_provider(f.session()).unwrap().is_none());
    assert!(f.session().own_services.is_none());
    assert!(job.prepare_embedding(f.session_mut()).is_err());
    assert_eq!(f.calls(), 1);
    f.scope_observed();
}
fn retained_fixture(
    f: &mut Fixture,
) -> (
    Bound,
    crate::service::activation::binder::imports::resources::host::lifecycle::Retained,
) {
    f.configure("ok", flag());
    let mut job = Job::for_channel();
    job.prepare_embedding(f.session_mut()).unwrap();
    let provider = f.session().own_services.clone().unwrap();
    provider
        .admit(f.session(), "QGPL/EMBED", &f.catalog)
        .unwrap();
    f.session_mut().writer_catalog = Some(f.catalog.clone());
    let program = f.program.clone();
    let catalog = f.catalog.clone();
    job.invoke(f.session_mut(), &program, &[], catalog).unwrap();
    let bound = job.embedding.take().unwrap();
    f.probe.panic_drop.store(true, Ordering::SeqCst);
    let done = job.finish().unwrap();
    assert!(!done.teardown.succeeded());
    assert_eq!(f.probe.dropped.load(Ordering::SeqCst), 1);
    (bound, done.retained.unwrap())
}
#[test]
fn no_sql_bound_can_retain_only_its_exact_original_job_after_owner_close() {
    let mut f = Fixture::new();
    let (bound, mut pending) = retained_fixture(&mut f);
    f.service.take();
    assert!(bound.retain(&mut pending).is_ok());
    assert!(!pending.finish_pending().succeeded());
    assert_eq!(f.probe.dropped.load(Ordering::SeqCst), 1);
}
#[test]
fn no_sql_bound_cannot_transfer_to_another_original_retained_job() {
    let mut f = Fixture::new();
    let (bound, pending) = retained_fixture(&mut f);
    let mut other = Fixture::new();
    let (other_bound, mut other_pending) = retained_fixture(&mut other);
    assert!(bound.retain(&mut other_pending).is_err());
    assert_eq!(f.probe.dropped.load(Ordering::SeqCst), 1);
    assert_eq!(other.probe.dropped.load(Ordering::SeqCst), 1);
    assert!(other_bound.retain(&mut other_pending).is_ok());
    drop(pending);
    drop(other_pending);
}
