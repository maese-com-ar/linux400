//! Genuine LF/PF backends and Service-issued authority, never historical roots.
use super::*;
use crate::{
    db::{LogicalFile, PhysicalFile},
    storage::with_runtime_lifetime,
};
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
    fn library(&self) -> PathBuf {
        self.session.as_ref().unwrap().context.qtemp.clone()
    }
    fn pf(&self) -> PhysicalFile {
        self.scope(|| crate::db::create_pf(&self.library(), "ROWS", 32))
            .unwrap()
    }
    fn lf(&self, pf: &PhysicalFile) -> LogicalFile {
        self.scope(|| crate::db::create_lf(&self.library(), "IDX", pf))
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
fn lf_and_shared_clones_retain_actual_lock_after_pf_session_and_cache_drop() {
    let mut f = Fixture::new();
    let pf = f.pf();
    let lf = Shared::new(f.lf(&pf));
    let survivor = lf.clone();
    drop(pf);
    f.evict();
    f.session.take();
    f.service.take();
    assert!(lf.read_all_idx().is_err());
    drop(lf);
    assert_eq!(
        lock_catalog_root(&f.root).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    drop(survivor);
    assert!(lock_catalog_root(&f.root).is_ok());
}

#[test]
fn opened_lf_holds_both_resources_after_original_handles_are_gone() {
    let mut f = Fixture::new();
    let pf = f.pf();
    let lf = f.lf(&pf);
    let opened = f
        .scope(|| LogicalFile::open(&f.library().join("IDX")))
        .unwrap();
    drop(lf);
    drop(pf);
    f.evict();
    f.session.take();
    f.service.take();
    assert!(opened.setll(b"any").is_err());
    assert_eq!(
        lock_catalog_root(&f.root).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    drop(opened);
    assert!(lock_catalog_root(&f.root).is_ok());
}

#[test]
fn live_original_allows_surviving_lf_io_after_session_and_cache_are_gone() {
    let mut f = Fixture::new();
    let pf = f.pf();
    let lf = f.lf(&pf);
    drop(pf);
    f.evict();
    f.session.take();
    lf.insert_idx(b"index", b"key").unwrap();
    assert_eq!(lf.setll(b"index").unwrap(), b"key");
    lf.delete_idx(b"index").unwrap();
    assert!(lf.read_all_idx().unwrap().is_empty());
}

#[test]
fn original_closure_refuses_all_lf_operations_and_preserves_real_index() {
    let mut f = Fixture::new();
    let pf = f.pf();
    let lf = f.lf(&pf);
    lf.insert_idx(b"keep", b"original").unwrap();
    let raw = f.scope(|| crate::storage::open_sled_db(&pf.path)).unwrap();
    let tree = raw.open_tree("LF_IDX_IDX").unwrap();
    f.service.take();
    assert!(lf.insert_idx(b"new", b"bad").is_err());
    assert!(lf.setll(b"keep").is_err());
    assert!(lf.read_all_idx().is_err());
    assert!(lf.delete_idx(b"keep").is_err());
    assert!(tree.get(b"keep").is_err());
    // The former raw oracle is now guarded too. Inspect only this fresh fixture
    // offline, after every original resource/lease and cache owner is gone.
    let path = pf.path.clone();
    drop(tree);
    drop(raw);
    drop(lf);
    drop(pf);
    f.session.take();
    f.evict();
    assert!(lock_catalog_root(&f.root).is_ok());
    let offline = sled::open(path).unwrap();
    let tree = offline.open_tree("LF_IDX_IDX").unwrap();
    assert_eq!(
        tree.get(b"keep").unwrap().as_deref(),
        Some(&b"original"[..])
    );
    assert!(tree.get(b"new").unwrap().is_none());
}

#[test]
fn lf_open_in_already_revoked_scope_does_not_create_another_index() {
    let mut f = Fixture::new();
    let pf = f.pf();
    let lf = f.lf(&pf);
    let path = f.library().join("IDX");
    let lease = f.lease();
    let raw = f.scope(|| crate::storage::open_sled_db(&pf.path)).unwrap();
    let before = raw.tree_names().unwrap();
    with_runtime_lifetime(&lease, || {
        f.service.take();
        assert!(LogicalFile::open(&path).is_err());
    })
    .unwrap();
    assert!(raw.tree_names().is_err());
    let pf_path = pf.path.clone();
    drop(raw);
    drop(lf);
    drop(pf);
    drop(lease);
    f.session.take();
    f.evict();
    assert!(lock_catalog_root(&f.root).is_ok());
    // sled does not promise inventory ordering across a real reopen.
    assert_eq!(
        sled::open(pf_path)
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
fn cancelled_lf_operation_leaves_index_and_original_authority_usable() {
    let f = Fixture::new();
    let pf = f.pf();
    let lf = f.lf(&pf);
    lf.insert_idx(b"keep", b"value").unwrap();
    crate::cancellation::scope(Arc::new(AtomicBool::new(true)), || {
        assert!(lf.delete_idx(b"keep").is_err());
        assert!(lf.insert_idx(b"new", b"bad").is_err());
        assert!(lf.read_all_idx().is_err());
    });
    assert_eq!(
        lf.read_all_idx().unwrap(),
        vec![(b"keep".to_vec(), b"value".to_vec())]
    );
}

#[test]
fn public_lf_metadata_cannot_redirect_real_origin_or_filter_lookup() {
    let f = Fixture::new();
    let pf = f.pf();
    let mut lf = f.lf(&pf);
    let base = lf.base_pf.clone();
    lf.base_pf = f.outer.path().join("foreign").display().to_string();
    assert!(lf.insert_idx(b"bad", b"bad").is_err());
    lf.base_pf = base;
    let name = lf.name.clone();
    lf.name = "OTHER".into();
    assert!(lf.read_all_idx().is_err());
    lf.name = name;
    lf.backend = crate::storage::StorageBackend::BerkeleyDb;
    assert!(lf.read_all_idx().is_err());
    lf.backend = crate::storage::StorageBackend::Sled;
    assert!(lf.read_all_idx().unwrap().is_empty());
}

#[test]
fn logical_directory_symlink_substitution_latches_refusal_after_restore() {
    let f = Fixture::new();
    let pf = f.pf();
    let lf = f.lf(&pf);
    let path = f.library().join("IDX");
    let held = path.with_extension("retained");
    fs::rename(&path, &held).unwrap();
    std::os::unix::fs::symlink(&held, &path).unwrap();
    assert!(lf.read_all_idx().is_err());
    fs::remove_file(&path).unwrap();
    fs::rename(held, path).unwrap();
    assert!(lf.read_all_idx().is_err());
}

#[test]
fn source_pf_substitution_latches_lf_even_while_its_catalog_is_unchanged() {
    let f = Fixture::new();
    let pf = f.pf();
    let lf = f.lf(&pf);
    let held = pf.path.with_extension("retained");
    fs::rename(&pf.path, &held).unwrap();
    fs::create_dir(&pf.path).unwrap();
    assert!(lf.read_all_idx().is_err());
    fs::remove_dir(&pf.path).unwrap();
    fs::rename(held, &pf.path).unwrap();
    assert!(lf.read_all_idx().is_err());
}

#[test]
fn changed_persisted_base_is_not_adopted_and_stays_refused_after_restore() {
    let f = Fixture::new();
    let pf = f.pf();
    let lf = f.lf(&pf);
    let path = f.library().join("IDX");
    let other = f
        .scope(|| crate::db::create_pf(&f.library(), "OTHER", 32))
        .unwrap();
    crate::storage::write_string_attr(
        &path,
        crate::storage::L400_BASE_PF_ATTR,
        &other.path.to_string_lossy(),
    )
    .unwrap();
    assert!(lf.insert_idx(b"bad", b"bad").is_err());
    crate::storage::write_string_attr(
        &path,
        crate::storage::L400_BASE_PF_ATTR,
        &pf.path.to_string_lossy(),
    )
    .unwrap();
    assert!(lf.read_all_idx().is_err());
}

#[test]
fn changed_source_backend_metadata_is_not_reinterpreted_or_repaired() {
    let f = Fixture::new();
    let pf = f.pf();
    let lf = f.lf(&pf);
    crate::storage::write_storage_backend(&pf.path, crate::storage::StorageBackend::BerkeleyDb)
        .unwrap();
    assert!(lf.read_all_idx().is_err());
    crate::storage::write_storage_backend(&pf.path, crate::storage::StorageBackend::Sled).unwrap();
    assert!(lf.read_all_idx().is_err());
}

#[test]
fn foreign_active_owner_does_not_adopt_surviving_lf_capabilities() {
    let f = Fixture::new();
    let foreign = Fixture::new();
    let pf = f.pf();
    let lf = f.lf(&pf);
    with_runtime_lifetime(&foreign.lease(), || assert!(lf.read_all_idx().is_err())).unwrap();
    assert!(lf.read_all_idx().unwrap().is_empty());
}

#[test]
fn foreign_persisted_source_is_rejected_before_opening_its_backend() {
    let mut f = Fixture::new();
    let foreign = Fixture::new();
    let pf = f.pf();
    let lf = f.lf(&pf);
    let other = foreign.pf();
    let raw = foreign
        .scope(|| crate::storage::open_sled_db(&other.path))
        .unwrap();
    let before = raw.tree_names().unwrap();
    let path = f.library().join("IDX");
    crate::storage::write_string_attr(
        &path,
        crate::storage::L400_BASE_PF_ATTR,
        &other.path.to_string_lossy(),
    )
    .unwrap();
    assert!(f.scope(|| LogicalFile::open(&path)).is_err());
    assert_eq!(raw.tree_names().unwrap(), before);
    drop(lf);
    drop(pf);
    f.evict();
    f.session.take();
    f.service.take();
    assert!(lock_catalog_root(&f.root).is_ok());
}

#[test]
fn standalone_lf_cannot_enter_runtime_scope_but_remains_standalone() {
    let f = Fixture::new();
    let context = &f.session.as_ref().unwrap().context;
    let (pf, lf) = crate::context::with_context(context, || {
        let pf = crate::db::create_pf(&context.qtemp, "OLD", 32).unwrap();
        let lf = crate::db::create_lf(&context.qtemp, "OLDIDX", &pf).unwrap();
        (pf, lf)
    });
    assert!(f.scope(|| lf.insert_idx(b"bad", b"bad")).is_err());
    lf.insert_idx(b"good", b"own").unwrap();
    assert_eq!(lf.setll(b"good").unwrap(), b"own");
    drop(pf);
}

#[test]
fn actual_lf_directory_supplies_filter_when_source_pf_is_in_another_library() {
    let f = Fixture::new();
    let pf = f.pf();
    pf.write_rcd(b"a", b"ALICE").unwrap();
    pf.write_rcd(b"b", b"BOB").unwrap();
    let library = f
        .scope(|| crate::object::create_library(&f.root, "SECOND"))
        .unwrap();
    let lf = f
        .scope(|| crate::db::create_lf_filtered(&library, "BYNAME", &pf, Some("ALICE"), None))
        .unwrap();
    assert_eq!(
        lf.read_all_idx().unwrap(),
        vec![(b"ALICE".to_vec(), b"a".to_vec())]
    );
    lf.insert_idx(b"BOB", b"b").unwrap();
    assert!(lf.setll(b"BOB").is_err());
}

#[test]
fn authorized_alias_opens_original_index_instead_of_creating_alias_named_tree() {
    let f = Fixture::new();
    let pf = f.pf();
    let lf = f.lf(&pf);
    lf.insert_idx(b"keep", b"key").unwrap();
    let alias = f.library().join("ALIAS");
    std::os::unix::fs::symlink(f.library().join("IDX"), &alias).unwrap();
    let raw = f.scope(|| crate::storage::open_sled_db(&pf.path)).unwrap();
    let before = raw.tree_names().unwrap();
    let opened = f.scope(|| LogicalFile::open(&alias)).unwrap();
    assert_eq!(opened.name, "IDX");
    assert_eq!(opened.setll(b"keep").unwrap(), b"key");
    assert_eq!(raw.tree_names().unwrap(), before);
}

#[test]
fn live_object_authority_is_checked_without_minting_change_from_a_lease() {
    let f = Fixture::new();
    let pf = f.pf();
    let lf = f.lf(&pf);
    let path = f.library().join("IDX");
    lf.insert_idx(b"keep", b"value").unwrap();
    // Synthetic object metadata in this new fixture, no OS permission change.
    xattr::set(&path, crate::object::L400_OWNER_ATTR, b"OTHER").unwrap();
    let profile = f.session.as_ref().unwrap().context.identity.profile.clone();
    crate::auth::set_object_authorities(
        &path,
        &std::collections::HashMap::from([(profile.clone(), crate::auth::L400Authority::Use)]),
    )
    .unwrap();
    assert_eq!(lf.setll(b"keep").unwrap(), b"value");
    assert!(lf.delete_idx(b"keep").is_err());
    crate::auth::set_object_authorities(
        &path,
        &std::collections::HashMap::from([(profile, crate::auth::L400Authority::Change)]),
    )
    .unwrap();
    lf.delete_idx(b"keep").unwrap();
}

#[test]
fn unwind_keeps_original_lock_until_last_actual_lf_reference_drops() {
    let mut f = Fixture::new();
    let pf = f.pf();
    let lf = Shared::new(f.lf(&pf));
    let borrowed = lf.clone();
    assert!(
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            let _borrowed = borrowed;
            panic!("synthetic LF unwind");
        }))
        .is_err()
    );
    drop(pf);
    f.evict();
    f.session.take();
    f.service.take();
    assert_eq!(
        lock_catalog_root(&f.root).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    drop(lf);
    assert!(lock_catalog_root(&f.root).is_ok());
}

#[test]
#[cfg(not(feature = "berkeleydb"))]
fn transferred_lf_observes_original_owner_closure_before_later_io() {
    let mut f = Fixture::new();
    let pf = f.pf();
    let lf = Arc::new(f.lf(&pf));
    let borrowed = lf.clone();
    let (ready, wait) = std::sync::mpsc::channel();
    let (resume, gate) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || {
        borrowed.insert_idx(b"live", b"key").unwrap();
        ready.send(()).unwrap();
        gate.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(borrowed.delete_idx(b"live").is_err());
    });
    wait.recv_timeout(Duration::from_secs(5)).unwrap();
    f.service.take();
    resume.send(()).unwrap();
    worker.join().unwrap();
    drop(pf);
    f.evict();
    f.session.take();
    assert_eq!(
        lock_catalog_root(&f.root).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    drop(lf);
    assert!(lock_catalog_root(&f.root).is_ok());
}

#[test]
fn root_replacement_cannot_refresh_lf_authority() {
    let f = Fixture::new();
    let pf = f.pf();
    let lf = f.lf(&pf);
    let old = f.outer.path().join("held");
    fs::rename(&f.root, &old).unwrap();
    private_directory(&f.root).unwrap();
    assert!(lf.read_all_idx().is_err());
    fs::remove_dir(&f.root).unwrap();
    fs::rename(old, &f.root).unwrap();
    assert!(lf.read_all_idx().is_err());
}

#[test]
fn original_lock_replacement_revokes_both_lf_resources_after_restore() {
    use std::os::unix::fs::OpenOptionsExt;
    let f = Fixture::new();
    let pf = f.pf();
    let lf = f.lf(&pf);
    let lock = f.root.join(".runtime.lock");
    let held = f.root.join("held.lock");
    fs::rename(&lock, &held).unwrap();
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&lock)
        .unwrap();
    assert!(lf.read_all_idx().is_err());
    fs::remove_file(&lock).unwrap();
    fs::rename(held, lock).unwrap();
    assert!(lf.read_all_idx().is_err());
}

#[test]
fn pf_change_keeps_derived_indexes_consistent_without_granting_public_lf_change() {
    let f = Fixture::new();
    let pf = f.pf();
    let lf = f.lf(&pf);
    let path = f.library().join("IDX");
    let profile = f.session.as_ref().unwrap().context.identity.profile.clone();
    xattr::set(&path, crate::object::L400_OWNER_ATTR, b"OTHER").unwrap();
    crate::auth::set_object_authorities(
        &path,
        &std::collections::HashMap::from([(profile, crate::auth::L400Authority::Use)]),
    )
    .unwrap();
    assert!(lf.insert_idx(b"direct", b"denied").is_err());
    pf.write_rcd(b"key", b"before").unwrap();
    assert_eq!(lf.setll(b"before").unwrap(), b"key");
    pf.write_rcd(b"key", b"after").unwrap();
    assert!(lf.setll(b"before").is_err());
    assert_eq!(lf.setll(b"after").unwrap(), b"key");
    pf.delete_rcd(b"key").unwrap();
    assert!(lf.setll(b"after").is_err());
}

#[test]
fn rejected_index_delete_after_real_admission_does_not_become_pf_success() {
    let f = Fixture::new();
    let pf = f.pf();
    let lf = f.lf(&pf);
    let path = f.library().join("IDX");
    pf.write_rcd(b"key", b"before").unwrap();
    let other = f
        .scope(|| crate::db::create_pf(&f.library(), "OTHER", 32))
        .unwrap();
    let raw = f.scope(|| crate::storage::open_sled_db(&pf.path)).unwrap();
    let tree = raw.open_tree("LF_IDX_IDX").unwrap();
    let other_path = other.path.to_string_lossy().to_string();
    let result = crate::db::with_index_delete_observer(
        move || {
            crate::storage::write_string_attr(
                &path,
                crate::storage::L400_BASE_PF_ATTR,
                &other_path,
            )
            .unwrap();
        },
        || pf.delete_rcd(b"key"),
    );
    assert!(result.is_err());
    assert!(matches!(
        pf.chain_rcd(b"key"),
        Err(crate::db::DbError::CpfNoRecords(_))
    ));
    assert_eq!(tree.get(b"before").unwrap().as_deref(), Some(&b"key"[..]));
    assert!(lf.read_all_idx().is_err());
}

#[test]
fn contradictory_pf_backend_is_refused_before_lf_directory_or_tree_creation() {
    let f = Fixture::new();
    let pf = f.pf();
    let path = f.library().join("NOIDX");
    let raw = f.scope(|| crate::storage::open_sled_db(&pf.path)).unwrap();
    let before = raw.tree_names().unwrap();
    crate::storage::write_storage_backend(&pf.path, crate::storage::StorageBackend::BerkeleyDb)
        .unwrap();
    assert!(
        f.scope(|| crate::db::create_lf(&f.library(), "NOIDX", &pf))
            .is_err()
    );
    assert!(!path.exists());
    assert_eq!(raw.tree_names().unwrap(), before);
}
