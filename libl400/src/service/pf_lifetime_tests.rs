//! Actual PF constructors and surviving product handles, with original Service.
use super::*;
use crate::{db::PhysicalFile, storage::with_runtime_lifetime};
#[cfg(feature = "berkeleydb")]
use std::rc::Rc as Shared;
#[cfg(not(feature = "berkeleydb"))]
use std::sync::Arc as Shared;

struct Fixture {
    outer: tempfile::TempDir,
    service: Option<Service>,
    session: Option<Session>,
    root: PathBuf,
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
            outer,
            root,
            service: Some(service),
            session: Some(session),
        }
    }
    fn lease(&self) -> lifetime::Lease {
        self.session.as_ref().unwrap().lifetime.clone()
    }
    fn scope<T>(&self, operation: impl FnOnce() -> T) -> T {
        with_runtime_lifetime(&self.lease(), || {
            crate::context::with_context(&self.session.as_ref().unwrap().context, operation)
        })
        .unwrap()
    }
    fn file(&self) -> PhysicalFile {
        self.scope(|| {
            crate::db::create_pf(&self.session.as_ref().unwrap().context.qtemp, "ROWS", 32)
        })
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
        // Local fixture cache only; no runtime namespace disposal.
        self.evict();
    }
}

#[test]
fn escaped_pf_and_shared_clones_hold_original_lock_after_cache_eviction() {
    let mut f = Fixture::new();
    let pf = Shared::new(f.file());
    let survivor = pf.clone();
    f.evict();
    f.session.take();
    f.service.take();
    assert!(pf.read_all().is_err());
    drop(pf);
    assert_eq!(
        lock_catalog_root(&f.root).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    assert!(survivor.write_rcd(b"new", b"refused").is_err());
    drop(survivor);
    assert!(lock_catalog_root(&f.root).is_ok());
}

#[test]
fn open_and_open_member_each_retain_original_after_creator_drops() {
    let mut f = Fixture::new();
    let creator = f.file();
    let path = creator.path.clone();
    let opened = f.scope(|| PhysicalFile::open(&path)).unwrap();
    let member = f
        .scope(|| PhysicalFile::open_member(&path, crate::db::DEFAULT_PF_MEMBER))
        .unwrap();
    drop(creator);
    f.evict();
    f.session.take();
    f.service.take();
    drop(opened);
    assert_eq!(
        lock_catalog_root(&f.root).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    assert!(member.read_all().is_err());
    drop(member);
    assert!(lock_catalog_root(&f.root).is_ok());
}

#[test]
fn handle_remains_usable_after_session_drop_while_original_service_is_live() {
    let mut f = Fixture::new();
    let pf = f.file();
    pf.write_rcd(b"before", b"kept").unwrap();
    f.evict();
    f.session.take();
    assert_eq!(pf.chain_rcd(b"before").unwrap(), b"kept");
    pf.write_rcd(b"after", b"same original").unwrap();
    assert_eq!(pf.chain_rcd(b"after").unwrap(), b"same original");
}

#[test]
fn revoked_original_refuses_all_public_record_operations_without_mutation() {
    let mut f = Fixture::new();
    let pf = f.file();
    let path = pf.path.clone();
    pf.write_rcd(b"keep", b"original").unwrap();
    f.evict();
    f.service.take();
    assert!(pf.write_rcd(b"new", b"bad").is_err());
    assert!(pf.append_rcd(b"bad").is_err());
    assert!(pf.chain_rcd(b"keep").is_err());
    assert!(pf.read_all().is_err());
    assert!(pf.delete_rcd(b"keep").is_err());
    assert!(pf.clear().is_err());
    drop(pf);
    f.session.take();
    let inspect = PhysicalFile::open(&path).unwrap();
    assert_eq!(
        inspect.read_all().unwrap(),
        vec![(b"keep".to_vec(), b"original".to_vec())]
    );
}

#[test]
fn owner_closing_inside_issued_scope_prevents_constructor_effects() {
    let mut f = Fixture::new();
    let lease = f.lease();
    let context = f.session.as_ref().unwrap().context.clone();
    with_runtime_lifetime(&lease, || {
        f.service.take();
        assert!(
            crate::context::with_context(&context, || crate::db::create_pf(
                &context.qtemp,
                "NOFILE",
                32
            ))
            .is_err()
        );
    })
    .unwrap();
    assert!(!context.qtemp.join("NOFILE").exists());
}

#[test]
fn cancellation_denies_existing_handle_without_poisoning_live_original() {
    let f = Fixture::new();
    let pf = f.file();
    pf.write_rcd(b"keep", b"original").unwrap();
    crate::cancellation::scope(Arc::new(AtomicBool::new(true)), || {
        assert!(pf.append_rcd(b"bad").is_err());
        assert!(pf.delete_rcd(b"keep").is_err());
        assert!(pf.read_all().is_err());
    });
    assert_eq!(
        pf.read_all().unwrap(),
        vec![(b"keep".to_vec(), b"original".to_vec())]
    );
}

#[test]
fn mutable_public_path_cannot_redirect_a_bound_backend_to_foreign_metadata() {
    let f = Fixture::new();
    let foreign = Fixture::new();
    let mut pf = f.file();
    let other = foreign.file();
    let original = pf.path.clone();
    pf.path = other.path.clone();
    assert!(pf.write_rcd(b"bad", b"foreign").is_err());
    pf.path = original;
    pf.write_rcd(b"good", b"own").unwrap();
    assert!(other.read_all().unwrap().is_empty());
}

#[test]
fn observed_backend_directory_replacement_stays_denied_after_restoration() {
    let f = Fixture::new();
    let pf = f.file();
    let retained = pf.path.with_extension("retained");
    fs::rename(&pf.path, &retained).unwrap();
    fs::create_dir(&pf.path).unwrap();
    assert!(pf.read_all().is_err());
    fs::remove_dir(&pf.path).unwrap();
    fs::rename(retained, &pf.path).unwrap();
    assert!(pf.read_all().is_err());
}

#[test]
fn foreign_active_original_cannot_adopt_an_escaped_handle() {
    let f = Fixture::new();
    let foreign = Fixture::new();
    let pf = f.file();
    with_runtime_lifetime(&foreign.lease(), || assert!(pf.read_all().is_err())).unwrap();
    assert!(pf.read_all().unwrap().is_empty());
}

#[test]
fn failed_open_drops_reservation_without_leaking_root_authority() {
    let mut f = Fixture::new();
    let path = f.session.as_ref().unwrap().context.qtemp.join("BAD");
    fs::write(&path, b"not a cataloged PF").unwrap();
    assert!(f.scope(|| PhysicalFile::open(&path)).is_err());
    f.session.take();
    f.service.take();
    assert!(lock_catalog_root(&f.root).is_ok());
}

#[test]
#[cfg(not(feature = "berkeleydb"))]
fn thread_borrows_real_handle_and_owner_loss_refuses_later_work() {
    let mut f = Fixture::new();
    let pf = Arc::new(f.file());
    let (ready, wait) = std::sync::mpsc::channel();
    let (resume, gate) = std::sync::mpsc::channel();
    let borrowed = pf.clone();
    let worker = std::thread::spawn(move || {
        borrowed.write_rcd(b"before", b"live").unwrap();
        ready.send(()).unwrap();
        gate.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(borrowed.write_rcd(b"after", b"refused").is_err());
    });
    wait.recv_timeout(Duration::from_secs(5)).unwrap();
    f.service.take();
    resume.send(()).unwrap();
    worker.join().unwrap();
    f.evict();
    assert_eq!(
        lock_catalog_root(&f.root).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    drop(pf);
    f.session.take();
    assert!(lock_catalog_root(&f.root).is_ok());
}

#[test]
fn unwind_releases_surviving_pf_only_after_actual_last_reference() {
    let mut f = Fixture::new();
    let pf = Shared::new(f.file());
    let borrowed = pf.clone();
    assert!(
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            let _borrowed = borrowed;
            panic!("synthetic handle unwind");
        }))
        .is_err()
    );
    f.evict();
    f.session.take();
    f.service.take();
    assert_eq!(
        lock_catalog_root(&f.root).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    drop(pf);
    assert!(lock_catalog_root(&f.root).is_ok());
}

#[test]
fn root_substitution_revokes_surviving_handle_even_after_restore() {
    let f = Fixture::new();
    let pf = f.file();
    let retained = f.outer.path().join("root-old");
    fs::rename(&f.root, &retained).unwrap();
    private_directory(&f.root).unwrap();
    assert!(pf.read_all().is_err());
    fs::remove_dir(&f.root).unwrap();
    fs::rename(retained, &f.root).unwrap();
    assert!(pf.read_all().is_err());
}

#[test]
fn surviving_pf_uses_original_scope_for_real_dependent_index_updates() {
    let mut f = Fixture::new();
    let pf = f.file();
    let context = f.session.as_ref().unwrap().context.clone();
    let lf = f
        .scope(|| crate::db::create_lf(&context.qtemp, "IDX", &pf))
        .unwrap();
    let lf_path = context.qtemp.join(&lf.name);
    drop(lf);
    f.session.take();
    pf.write_rcd(b"key", b"indexed").unwrap();
    let lease = f.service.as_ref().unwrap().lifetime_owner.lease().unwrap();
    let entries = with_runtime_lifetime(&lease, || {
        crate::context::with_context(&context, || {
            crate::db::LogicalFile::open(&lf_path)
                .unwrap()
                .read_all_idx()
                .unwrap()
        })
    })
    .unwrap();
    assert_eq!(entries, vec![(b"indexed".to_vec(), b"key".to_vec())]);
}

#[test]
fn symlink_substitution_latches_refusal_before_path_canonicalization() {
    let f = Fixture::new();
    let pf = f.file();
    let retained = pf.path.with_extension("original");
    fs::rename(&pf.path, &retained).unwrap();
    std::os::unix::fs::symlink(&retained, &pf.path).unwrap();
    assert!(pf.read_all().is_err());
    fs::remove_file(&pf.path).unwrap();
    fs::rename(retained, &pf.path).unwrap();
    assert!(pf.read_all().is_err());
}

#[test]
fn real_regular_file_descriptor_kind_works_without_claiming_native_bdb() {
    let mut f = Fixture::new();
    let path = f.session.as_ref().unwrap().context.qtemp.join("regular");
    fs::write(&path, b"synthetic regular resource, not a BDB fixture").unwrap();
    let reserved = f
        .scope(|| crate::storage::reserve_resource(&path))
        .unwrap()
        .unwrap();
    let bound = reserved
        .bind(crate::storage::StorageBackend::BerkeleyDb)
        .unwrap();
    bound.check(&path).unwrap();
    let wrong = f
        .scope(|| crate::storage::reserve_resource(&path))
        .unwrap()
        .unwrap();
    assert!(wrong.bind(crate::storage::StorageBackend::Sled).is_err());
    f.session.take();
    f.service.take();
    assert!(bound.check(&path).is_err());
    assert_eq!(
        lock_catalog_root(&f.root).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    drop(bound);
    assert!(lock_catalog_root(&f.root).is_ok());
}

#[test]
fn standalone_pf_stays_standalone_and_is_not_admitted_into_runtime_scope() {
    let f = Fixture::new();
    let context = &f.session.as_ref().unwrap().context;
    let pf =
        crate::context::with_context(context, || crate::db::create_pf(&context.qtemp, "OLD", 32))
            .unwrap();
    pf.write_rcd(b"keep", b"standalone").unwrap();
    assert!(f.scope(|| pf.write_rcd(b"bad", b"not adopted")).is_err());
    assert_eq!(
        pf.read_all().unwrap(),
        vec![(b"keep".to_vec(), b"standalone".to_vec())]
    );
}

#[test]
fn already_revoked_pf_cannot_create_lf_paths_or_backend_index_tree() {
    let mut f = Fixture::new();
    let pf = f.file();
    let directory = f.session.as_ref().unwrap().context.qtemp.clone();
    let raw = f.scope(|| crate::storage::open_sled_db(&pf.path)).unwrap();
    let before = raw.tree_names().unwrap();
    f.service.take();
    assert!(crate::db::create_lf(&directory, "NOIDX", &pf).is_err());
    assert!(!directory.join("NOIDX").exists());
    assert!(raw.tree_names().is_err());
    let path = pf.path.clone();
    drop(raw);
    drop(pf);
    f.session.take();
    f.evict();
    assert!(lock_catalog_root(&f.root).is_ok());
    // sled does not promise inventory ordering across a real reopen.
    assert_eq!(
        sled::open(path)
            .unwrap()
            .tree_names()
            .into_iter()
            .collect::<std::collections::BTreeSet<_>>(),
        before
            .into_iter()
            .collect::<std::collections::BTreeSet<_>>()
    );
}

#[test]
fn dependent_index_reopen_failure_after_eviction_preserves_partial_record() {
    let f = Fixture::new();
    let pf = f.file();
    let context = &f.session.as_ref().unwrap().context;
    let lf = f
        .scope(|| crate::db::create_lf(&context.qtemp, "IDX", &pf))
        .unwrap();
    drop(lf);
    f.evict();
    // Existing non-transactional behavior: the PF owns the backend while a
    // cache-miss LF reopen cannot acquire sled's lock. No replay or rollback.
    assert!(pf.write_rcd(b"partial", b"preserved").is_err());
    assert_eq!(pf.chain_rcd(b"partial").unwrap(), b"preserved");
}

#[test]
fn borrowing_bound_pf_does_not_authorize_lf_creation_in_foreign_root() {
    let f = Fixture::new();
    let foreign = Fixture::new();
    let pf = f.file();
    let foreign_library = &foreign.session.as_ref().unwrap().context.qtemp;
    let raw = f.scope(|| crate::storage::open_sled_db(&pf.path)).unwrap();
    let before = raw.tree_names().unwrap();
    assert!(crate::db::create_lf(foreign_library, "NOIDX", &pf).is_err());
    assert!(!foreign_library.join("NOIDX").exists());
    assert_eq!(raw.tree_names().unwrap(), before);
}
