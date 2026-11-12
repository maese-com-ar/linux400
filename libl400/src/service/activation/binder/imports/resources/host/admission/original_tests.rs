//! Actual administrative effects, real Service originals and own product metadata.
use super::*;
use crate::service::{
    PeerCredentials, Service, Session,
    own_services::{Job, ReviewedEmbedding, ReviewedServices, ScopedReviews},
};
use std::{cell::RefCell, fs, os::unix::net::UnixStream, sync::atomic::AtomicBool};
thread_local! {static AFTER:RefCell<Option<Box<dyn FnOnce()>>>=const {RefCell::new(None)};}
pub(super) fn after_epoch() {
    if let Some(f) = AFTER.with(|s| s.borrow_mut().take()) {
        f();
    }
}
struct ClearHook;
impl Drop for ClearHook {
    fn drop(&mut self) {
        AFTER.with(|s| s.borrow_mut().take());
    }
}
fn candidate() -> Candidate {
    Candidate::rust("QGPL/ADMIN".into(), "admin-id".into(), || {
        super::super::super::mixed::rust_registry(
            super::super::super::descriptor(
                "ADMIN".into(),
                "own-admin-Rust".into(),
                vec![Export {
                    name: "RUN".into(),
                    native_symbol: "own_admin".into(),
                    semantic_version: 1,
                    parameters: vec![],
                    result: None,
                    context: super::super::super::CONTEXT.into(),
                }],
            ),
            super::super::super::profile(vec![]),
            Requirements {
                cl: true,
                sql: false,
                display: None,
            },
            b"own-admin1".to_vec(),
            |_: &mut (), _, _| Ok(None),
            || Ok(()),
        )
    })
    .unwrap()
}
struct Fixture {
    session: Option<Session>,
    service: Option<Service>,
    provider: Option<Provisioner>,
    root: tempfile::TempDir,
    catalog: Arc<RwLock<()>>,
    peer: PeerCredentials,
}
impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        crate::bootstrap_l400_root(root.path()).unwrap();
        let service = Service::bind(root.path(), &root.path().join("s")).unwrap();
        let (channel, _) = UnixStream::pair().unwrap();
        let peer = crate::service::peer_credentials(&channel).unwrap();
        let session = Session::create_with_lifetime(
            root.path(),
            peer,
            None,
            service.lifetime_owner.lease().unwrap(),
        )
        .unwrap();
        let c = candidate();
        crate::storage::with_runtime_lifetime(&session.lifetime, || {
            crate::context::with_context(&session.context, || {
                let path = crate::object::create_object_with_metadata(
                    &root.path().join("QGPL"),
                    "ADMIN",
                    "*SRVPGM",
                    Some("SRVPGM"),
                    None,
                )
                .unwrap();
                fs::write(&path, c.artifact()).unwrap();
                xattr::set(&path, crate::object::L400_ID_ATTR, b"admin-id").unwrap();
            })
        })
        .unwrap();
        let provider = Provisioner::new(&session, vec![c]).unwrap();
        Self {
            session: Some(session),
            service: Some(service),
            provider: Some(provider),
            root,
            catalog: Arc::new(RwLock::new(())),
            peer,
        }
    }
    fn s(&self) -> &Session {
        self.session.as_ref().unwrap()
    }
    fn p(&self) -> &Provisioner {
        self.provider.as_ref().unwrap()
    }
    fn epoch(&self) -> u64 {
        self.p().slots[0].epoch.load(Ordering::SeqCst)
    }
    fn embedding(&mut self) -> (Arc<ReviewedEmbedding>, Job) {
        let factory = Arc::new(ReviewedEmbedding::new(|| {
            Ok(ScopedReviews::new(ReviewedServices::new(
                vec![candidate()],
            )?))
        }));
        self.session.as_mut().unwrap().own_embedding = Some(factory.clone());
        let mut job = Job::for_channel();
        job.prepare_embedding(self.session.as_mut().unwrap())
            .unwrap();
        (factory, job)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.provider.take();
        self.session.take();
        self.service.take();
        crate::storage::close_sled_under(self.root.path()).unwrap();
    }
}
#[test]
fn actual_admit_revoke_preserve_admin_identity_and_monotonic_epoch() {
    let f = Fixture::new();
    assert_eq!(
        f.p().admit(f.s(), "QGPL/ADMIN", &f.catalog).unwrap().epoch,
        1
    );
    assert_eq!(
        f.p().revoke(f.s(), "QGPL/ADMIN", &f.catalog).unwrap().epoch,
        2
    );
    assert_eq!(
        f.p().admit(f.s(), "QGPL/ADMIN", &f.catalog).unwrap().epoch,
        3
    );
    assert_eq!(f.epoch(), 3);
    assert_eq!(f.p().owner(f.s()).unwrap().uid, f.peer.uid);
}
#[test]
fn closed_original_rejects_owner_admit_and_revoke_without_epoch_effect() {
    let mut f = Fixture::new();
    f.service.take();
    assert!(f.p().owner(f.s()).is_err());
    assert!(f.p().admit(f.s(), "QGPL/ADMIN", &f.catalog).is_err());
    assert!(f.p().revoke(f.s(), "QGPL/ADMIN", &f.catalog).is_err());
    assert_eq!(f.epoch(), 0);
}
#[test]
fn cancellation_rejects_before_admin_effect_but_does_not_revoke_original() {
    let f = Fixture::new();
    crate::cancellation::scope(Arc::new(AtomicBool::new(true)), || {
        assert!(f.p().admit(f.s(), "QGPL/ADMIN", &f.catalog).is_err());
        assert_eq!(f.epoch(), 0);
    });
    assert_eq!(
        f.p().admit(f.s(), "QGPL/ADMIN", &f.catalog).unwrap().epoch,
        1
    );
}
#[test]
fn foreign_runtime_rejects_before_admin_epoch() {
    let f = Fixture::new();
    let other = Fixture::new();
    crate::storage::with_runtime_lifetime(&other.s().lifetime, || {
        assert!(f.p().admit(f.s(), "QGPL/ADMIN", &f.catalog).is_err())
    })
    .unwrap();
    assert_eq!(f.epoch(), 0);
}
#[test]
fn structural_namespace_cannot_adopt_another_original_session() {
    let f = Fixture::new();
    let mut other = Fixture::new();
    other.session.as_mut().unwrap().context.root = f.root.path().into();
    assert!(f.p().owner(other.s()).is_err());
    assert!(f.p().admit(other.s(), "QGPL/ADMIN", &f.catalog).is_err());
    assert_eq!(f.epoch(), 0);
}
#[test]
fn revocation_after_real_epoch_effect_returns_error_without_rollback_or_repeat() {
    let mut f = Fixture::new();
    let service = f.service.take().unwrap();
    AFTER.with(|s| *s.borrow_mut() = Some(Box::new(move || drop(service))));
    let _clear = ClearHook;
    let error = f.p().admit(f.s(), "QGPL/ADMIN", &f.catalog).unwrap_err();
    assert!(error.to_string().contains("epoch operation completed"));
    assert_eq!(f.epoch(), 1);
    assert!(f.p().admit(f.s(), "QGPL/ADMIN", &f.catalog).is_err());
    assert_eq!(f.epoch(), 1);
}
#[test]
fn use_does_not_replace_all_admin_and_revocation_is_observed() {
    let f = Fixture::new();
    let path = f.root.path().join("QGPL/ADMIN");
    let (uid, _) = crate::identity::named_account("DAEMON").unwrap().unwrap();
    xattr::set(&path, crate::object::L400_OWNER_ATTR, b"DAEMON").unwrap();
    xattr::set(
        &path,
        crate::object::L400_OWNER_UID_ATTR,
        uid.to_string().as_bytes(),
    )
    .unwrap();
    let rights = |level| {
        crate::auth::set_object_authorities(
            &path,
            &[
                (f.s().context.identity.profile.clone(), level),
                ("*PUBLIC".into(), L400Authority::Exclude),
            ]
            .into(),
        )
        .unwrap()
    };
    rights(L400Authority::Use);
    assert!(f.p().admit(f.s(), "QGPL/ADMIN", &f.catalog).is_err());
    assert_eq!(f.epoch(), 0);
    rights(L400Authority::All);
    assert_eq!(
        f.p().admit(f.s(), "QGPL/ADMIN", &f.catalog).unwrap().epoch,
        1
    );
    rights(L400Authority::Use);
    assert!(f.p().revoke(f.s(), "QGPL/ADMIN", &f.catalog).is_err());
    assert_eq!(f.epoch(), 1);
}
#[test]
fn same_original_providers_share_real_admission_and_revocation() {
    let mut f = Fixture::new();
    f.p().admit(f.s(), "QGPL/ADMIN", &f.catalog).unwrap();
    let mut shared = None;
    shared = Some(f.provider.as_mut().unwrap().share_admissions(&shared));
    let mut second = Provisioner::new(f.s(), vec![candidate()]).unwrap();
    shared = Some(second.share_admissions(&shared));
    assert!(shared.as_ref().unwrap().original.matches(&second.lifetime));
    assert_eq!(second.slots[0].epoch.load(Ordering::SeqCst), 1);
    second.revoke(f.s(), "QGPL/ADMIN", &f.catalog).unwrap();
    assert_eq!(f.epoch(), 2);
}
#[test]
fn a_new_root_lock_original_on_same_inode_does_not_inherit_admission() {
    let mut f = Fixture::new();
    f.p().admit(f.s(), "QGPL/ADMIN", &f.catalog).unwrap();
    let mut shared = None;
    shared = Some(f.provider.as_mut().unwrap().share_admissions(&shared));
    f.provider.take();
    f.session.take();
    f.service.take();
    crate::storage::close_sled_under(f.root.path()).unwrap();
    let original = crate::service::lifetime::Owner::acquire(f.root.path()).unwrap();
    let session =
        Session::create_with_lifetime(f.root.path(), f.peer, None, original.lease().unwrap())
            .unwrap();
    let mut next = Provisioner::new(&session, vec![candidate()]).unwrap();
    shared = Some(next.share_admissions(&shared));
    assert!(shared.as_ref().unwrap().original.matches(&next.lifetime));
    assert_eq!(next.slots[0].epoch.load(Ordering::SeqCst), 0);
    drop(next);
    drop(session);
    drop(original);
}
#[test]
fn metadata_provider_cannot_return_closed_original_provider() {
    let mut f = Fixture::new();
    let (factory, _job) = f.embedding();
    f.service.take();
    assert!(factory.metadata_provider(f.s()).is_err());
}
#[test]
fn metadata_provider_does_not_accept_a_different_original_by_namespace() {
    let mut f = Fixture::new();
    let (factory, _job) = f.embedding();
    let mut other = Fixture::new();
    other.session.as_mut().unwrap().context.root = f.root.path().into();
    crate::storage::with_runtime_lifetime(&other.s().lifetime, || {
        assert!(factory.metadata_provider(f.s()).is_err())
    })
    .unwrap();
}
