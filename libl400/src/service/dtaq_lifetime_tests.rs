//! Real DTAQ resources and health registry, with the original bound Service.
use super::*;
use crate::{
    dtaq::{DataQueue, KeyOrder, crtdtaq, crtdtaq_keyed},
    storage::with_runtime_lifetime,
};
#[cfg(feature = "berkeleydb")]
use std::rc::Rc as Shared;
#[cfg(not(feature = "berkeleydb"))]
use std::sync::Arc as Shared;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Instant;

struct Fixture {
    _outer: tempfile::TempDir,
    root: PathBuf,
    session: Option<Session>,
    service: Option<Service>,
}
impl Fixture {
    fn new() -> Self {
        let outer = tempfile::tempdir().unwrap();
        let root = outer.path().join("root");
        private_directory(&root).unwrap();
        let service = Service::bind(&root, &outer.path().join("s")).unwrap();
        let (channel, _peer) = UnixStream::pair().unwrap();
        let session = Session::create_with_lifetime(
            &root,
            peer_credentials(&channel).unwrap(),
            None,
            service.lifetime_owner.lease().unwrap(),
        )
        .unwrap();
        Self {
            _outer: outer,
            root,
            session: Some(session),
            service: Some(service),
        }
    }
    fn library(&self) -> PathBuf {
        self.session.as_ref().unwrap().context.qtemp.clone()
    }
    fn scope<T>(&self, run: impl FnOnce() -> T) -> T {
        let session = self.session.as_ref().unwrap();
        with_runtime_lifetime(&session.lifetime, || {
            crate::context::with_context(&session.context, run)
        })
        .unwrap()
    }
    fn queue(&self) -> DataQueue {
        self.scope(|| crtdtaq(&self.library(), "FIFO")).unwrap()
    }
    fn keyed(&self) -> DataQueue {
        self.scope(|| crtdtaq_keyed(&self.library(), "KEYED", 2))
            .unwrap()
    }
    fn evict(&self) {
        crate::storage::close_sled_under(&self.root).unwrap();
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.session.take();
        self.service.take();
        self.evict();
    }
}

#[test]
fn queue_survives_session_but_owner_closure_refuses_fifo_without_consuming() {
    let mut f = Fixture::new();
    let q = f.queue();
    q.snddtaq(b"kept").unwrap();
    f.session.take();
    assert_eq!(q.read_all().unwrap()[0].1, b"kept");
    let q = Shared::new(q);
    let survivor = q.clone();
    f.service.take();
    assert!(q.snddtaq(b"bad").is_err());
    assert!(q.rcvdtaq(0).is_err());
    assert!(q.receive_fifo_bounded(8).is_err());
    assert!(q.read_all().is_err());
    assert!(q.maximum_entry_length().is_err());
    assert!(q.maximum_entries().is_err());
    assert!(q.maximum_bytes().is_err());
    drop(q);
    assert!(crate::storage::close_sled_under(&f.root).is_err());
    assert_eq!(
        lock_catalog_root(&f.root).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    drop(survivor);
    f.evict();
    assert!(lock_catalog_root(&f.root).is_ok());
}

#[test]
fn scoped_reopen_shares_health_and_refuses_standalone_adoption_both_directions() {
    let f = Fixture::new();
    let q = f.queue();
    let path = f.library().join("FIFO");
    let reopened = f.scope(|| DataQueue::open(&path)).unwrap();
    q.snddtaq(b"same").unwrap();
    assert_eq!(reopened.rcvdtaq(0).unwrap(), b"same");
    assert!(DataQueue::open(&path).is_err());
    let standalone = crtdtaq(&f.library(), "LEGACY").unwrap();
    assert!(
        f.scope(|| DataQueue::open(&f.library().join("LEGACY")))
            .is_err()
    );
    assert!(f.scope(|| standalone.snddtaq(b"bad")).is_err());
    standalone.snddtaq(b"embedding").unwrap();
}

#[test]
fn foreign_scope_and_foreign_root_do_not_borrow_queue_authority() {
    let f = Fixture::new();
    let other = Fixture::new();
    let q = f.queue();
    assert!(other.scope(|| q.snddtaq(b"bad")).is_err());
    assert!(
        other
            .scope(|| DataQueue::open(&f.library().join("FIFO")))
            .is_err()
    );
    q.snddtaq(b"original").unwrap();
    assert_eq!(q.rcvdtaq(0).unwrap(), b"original");
}

#[test]
fn keyed_operations_and_shared_clones_refuse_revocation() {
    let mut f = Fixture::new();
    let q = Shared::new(f.keyed());
    q.send_keyed(b"AA", b"kept").unwrap();
    let peer = q.clone();
    f.service.take();
    assert!(peer.send_keyed(b"BB", b"bad").is_err());
    assert!(q.receive_keyed(b"AA", KeyOrder::Eq, 0, true).is_err());
    assert!(q.receive_keyed_eq(b"AA", 0, false).is_err());
    assert!(q.read_keyed_eq_bounded(b"AA", 8, 32).is_err());
    assert!(q.read_keyed_bounded(b"AA", KeyOrder::Eq, 8, 32).is_err());
}

#[test]
fn cancelled_queue_calls_do_not_revoke_original_or_mutate() {
    let f = Fixture::new();
    let q = f.queue();
    q.snddtaq(b"kept").unwrap();
    crate::cancellation::scope(Arc::new(AtomicBool::new(true)), || {
        assert!(q.rcvdtaq(1).is_err());
        assert!(q.snddtaq(b"bad").is_err());
        assert!(q.read_all().is_err());
    });
    assert_eq!(q.rcvdtaq(0).unwrap(), b"kept");
}

#[test]
fn failed_constructor_after_registration_keeps_original_until_explicit_close() {
    let mut f = Fixture::new();
    let service = f.service.take().unwrap();
    let result = f.scope(|| {
        crate::dtaq::with_registration_observer(
            move || drop(service),
            || crtdtaq(&f.library(), "FAIL"),
        )
    });
    assert!(result.is_err());
    assert!(!f.library().join("FAIL").exists());
    f.session.take();
    assert_eq!(
        lock_catalog_root(&f.root).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    f.evict();
    assert!(lock_catalog_root(&f.root).is_ok());
}

#[test]
fn constructor_error_before_registration_leaks_no_owner() {
    let mut f = Fixture::new();
    assert!(f.scope(|| crtdtaq(&f.library(), "../bad")).is_err());
    f.session.take();
    f.service.take();
    assert!(lock_catalog_root(&f.root).is_ok());
}

#[test]
fn registration_observer_unwind_restores_scope_and_releases_inflight_handle() {
    let f = Fixture::new();
    let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        f.scope(|| {
            crate::dtaq::with_registration_observer(
                || panic!("after registration"),
                || crtdtaq(&f.library(), "FAIL"),
            )
        })
    }));
    assert!(failed.is_err());
    assert!(!f.library().join("FAIL").exists());
    f.evict();
    let q = f.queue();
    q.snddtaq(b"works").unwrap();
}

#[test]
fn resource_replacement_is_latched_and_cannot_revive_original_queue() {
    let f = Fixture::new();
    let q = f.queue();
    let path = f.library().join("FIFO");
    let held = f.library().join("HELD");
    std::fs::rename(&path, &held).unwrap();
    std::fs::create_dir(&path).unwrap();
    assert!(q.snddtaq(b"bad").is_err());
    std::fs::remove_dir(&path).unwrap();
    std::fs::rename(&held, &path).unwrap();
    assert!(q.snddtaq(b"revived").is_err());
}

#[test]
fn queue_cannot_redirect_via_public_backend_or_persisted_type() {
    let f = Fixture::new();
    let mut q = f.queue();
    let path = f.library().join("FIFO");
    q.backend = crate::storage::StorageBackend::BerkeleyDb;
    assert!(q.snddtaq(b"bad").is_err());
    q.backend = crate::storage::StorageBackend::Sled;
    xattr::set(&path, "user.l400.objtype", b"*FILE").unwrap();
    assert!(q.snddtaq(b"bad").is_err());
    xattr::set(&path, "user.l400.objtype", b"*DTAQ").unwrap();
    q.snddtaq(b"ok").unwrap();
}

#[test]
fn canonical_alias_uses_same_queue_and_no_duplicate_health_identity() {
    let f = Fixture::new();
    let q = f.queue();
    let path = f.library().join("FIFO");
    let alias = f.library().join("ALIAS");
    std::os::unix::fs::symlink(&path, &alias).unwrap();
    let peer = f.scope(|| DataQueue::open(&alias)).unwrap();
    q.snddtaq(b"same").unwrap();
    assert_eq!(peer.rcvdtaq(0).unwrap(), b"same");
    assert!(DataQueue::open(&alias).is_err());
}

#[cfg(not(feature = "berkeleydb"))]
#[test]
fn real_wait_observes_original_closure_in_another_thread() {
    let mut f = Fixture::new();
    let q = Arc::new(f.queue());
    let waiter = q.clone();
    let (started, ready) = std::sync::mpsc::channel();
    let (resume, paused) = std::sync::mpsc::channel();
    let thread = std::thread::spawn(move || {
        crate::dtaq::with_empty_observer(
            move || {
                started.send(()).unwrap();
                paused.recv_timeout(Duration::from_secs(2)).unwrap();
            },
            || waiter.rcvdtaq(20),
        )
    });
    ready.recv_timeout(Duration::from_secs(2)).unwrap();
    let start = Instant::now();
    f.service.take();
    resume.send(()).unwrap();
    assert!(thread.join().unwrap().is_err());
    assert!(start.elapsed() < Duration::from_secs(2));
}

#[cfg(not(feature = "berkeleydb"))]
#[test]
fn keyed_wait_cancellation_preserves_entry_for_live_owner() {
    let f = Fixture::new();
    let q = Arc::new(f.keyed());
    q.send_keyed(b"BB", b"kept").unwrap();
    let flag = Arc::new(AtomicBool::new(false));
    let cancel = flag.clone();
    let waiter = q.clone();
    let (started, ready) = std::sync::mpsc::channel();
    let (resume, paused) = std::sync::mpsc::channel();
    let thread = std::thread::spawn(move || {
        crate::cancellation::scope(cancel, || {
            crate::dtaq::with_empty_observer(
                move || {
                    started.send(()).unwrap();
                    paused.recv_timeout(Duration::from_secs(2)).unwrap();
                },
                || waiter.receive_keyed_eq(b"AA", 20, false),
            )
        })
    });
    ready.recv_timeout(Duration::from_secs(2)).unwrap();
    flag.store(true, Ordering::Release);
    resume.send(()).unwrap();
    assert!(thread.join().unwrap().is_err());
    assert_eq!(q.receive_keyed_eq(b"BB", 0, false).unwrap(), b"kept");
}

#[test]
fn historical_missing_backend_attribute_is_preserved_not_adopted() {
    let f = Fixture::new();
    let q = f.queue();
    let path = f.library().join("FIFO");
    drop(q);
    f.evict();
    xattr::remove(&path, crate::storage::L400_STORAGE_BACKEND_ATTR).unwrap();
    let q = f.scope(|| DataQueue::open(&path)).unwrap();
    q.snddtaq(b"legacy").unwrap();
    assert_eq!(q.rcvdtaq(0).unwrap(), b"legacy");
    assert!(
        crate::storage::read_storage_backend(&path)
            .unwrap()
            .is_none()
    );
}

#[test]
fn replaced_root_lock_revokes_surviving_queue() {
    let f = Fixture::new();
    let q = f.queue();
    let lock = f.root.join(".runtime.lock");
    let held = f.root.join("held-lock");
    std::fs::rename(&lock, &held).unwrap();
    std::fs::write(&lock, b"replacement").unwrap();
    assert!(q.snddtaq(b"bad").is_err());
    std::fs::remove_file(&lock).unwrap();
    std::fs::rename(&held, &lock).unwrap();
    assert!(q.read_all().is_err());
}

#[test]
fn original_health_preserves_actual_partial_receive_across_last_handle_drop() {
    let f = Fixture::new();
    let q = f.queue();
    let path = f.library().join("FIFO");
    q.snddtaq(b"first").unwrap();
    q.snddtaq(b"second").unwrap();
    assert!(q.receive_with_lost_ack().is_err());
    drop(q);
    let reopened = f.scope(|| DataQueue::open(&path)).unwrap();
    assert!(reopened.read_all().is_err());
    assert!(reopened.snddtaq(b"replay").is_err());
    assert!(crate::storage::close_sled_under(&f.root).is_err());
    drop(reopened);
    f.evict();
    let recovered = f.scope(|| DataQueue::open(&path)).unwrap();
    assert_eq!(recovered.rcvdtaq(0).unwrap(), b"second");
    assert!(matches!(
        recovered.rcvdtaq(0),
        Err(crate::dtaq::DtaqError::Empty)
    ));
}

#[cfg(not(feature = "berkeleydb"))]
#[test]
fn constructing_handle_excludes_cache_close_before_backend_open() {
    let f = Fixture::new();
    let lease = f.session.as_ref().unwrap().lifetime.clone();
    let library = f.library();
    let (registered, ready) = std::sync::mpsc::channel();
    let (resume, paused) = std::sync::mpsc::channel();
    let thread = std::thread::spawn(move || {
        with_runtime_lifetime(&lease, || {
            crate::dtaq::with_registration_observer(
                move || {
                    registered.send(()).unwrap();
                    paused.recv_timeout(Duration::from_secs(2)).unwrap();
                },
                || crtdtaq(&library, "PENDING"),
            )
        })
        .unwrap()
    });
    ready.recv_timeout(Duration::from_secs(2)).unwrap();
    assert!(crate::storage::close_sled_under(&f.root).is_err());
    resume.send(()).unwrap();
    let q = thread.join().unwrap().unwrap();
    q.snddtaq(b"works").unwrap();
    drop(q);
    f.evict();
}
