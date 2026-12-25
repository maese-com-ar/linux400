//! Escaping actual sled values, never synthetic backend/lifetime substitutes.
use super::*;

fn stop_and_evict(f: &mut Fixture) {
    f.session.take();
    f.service.take();
    crate::storage::close_sled_under(&f.root).unwrap();
}
fn locked(f: &Fixture) {
    assert_eq!(
        lock_catalog_root(&f.root).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
}
fn backend_reopens(path: &std::path::Path) {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(2);
    loop {
        match sled::open(path) {
            Ok(db) => {
                drop(db);
                return;
            }
            Err(e) => {
                assert!(
                    std::time::Instant::now() < end,
                    "actual sled backend did not close: {e}"
                );
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
    }
}

#[test]
fn surviving_database_clone_retains_original_and_backend_after_cache_eviction() {
    let mut f = Fixture::new();
    let path = f.path();
    let db = f.open();
    let retained = db.clone();
    drop(db);
    stop_and_evict(&mut f);
    locked(&f);
    assert!(sled::open(&path).is_err());
    assert!(retained.insert(b"late", b"denied").is_err());
    drop(retained);
    assert!(lock_catalog_root(&f.root).is_ok());
    backend_reopens(&path);
}

#[test]
fn surviving_tree_clone_retains_original_after_database_and_cache_drop() {
    let mut f = Fixture::new();
    let path = f.path();
    let db = f.open();
    let tree = db.open_tree(b"records").unwrap();
    tree.insert(b"kept", b"value").unwrap();
    let retained = tree.clone();
    drop(tree);
    drop(db);
    stop_and_evict(&mut f);
    locked(&f);
    assert!(sled::open(&path).is_err());
    assert!(retained.get(b"kept").is_err());
    assert!(retained.remove(b"kept").is_err());
    drop(retained);
    assert!(lock_catalog_root(&f.root).is_ok());
    backend_reopens(&path);
}

#[test]
fn empty_iterator_still_owns_original_and_backend_until_destroyed() {
    let mut f = Fixture::new();
    let path = f.path();
    let db = f.open();
    let tree = db.open_tree(b"empty").unwrap();
    let mut iter = tree.iter();
    assert!(iter.next().is_none());
    drop(tree);
    drop(db);
    stop_and_evict(&mut f);
    locked(&f);
    assert!(sled::open(&path).is_err());
    drop(iter);
    assert!(lock_catalog_root(&f.root).is_ok());
    backend_reopens(&path);
}

#[test]
fn closed_original_denies_database_read_write_flush_and_tree_creation() {
    let mut f = Fixture::new();
    let db = f.open();
    db.insert(b"kept", b"value").unwrap();
    let tree = db.open_tree(b"records").unwrap();
    f.service.take();
    assert!(db.get(b"kept").is_err());
    assert!(db.insert(b"late", b"bad").is_err());
    assert!(db.remove(b"kept").is_err());
    assert!(db.generate_id().is_err());
    assert!(db.flush().is_err());
    assert!(db.open_tree(b"late").is_err());
    assert!(db.tree_names().is_err());
    assert!(db.len().is_err());
    assert!(db.is_empty().is_err());
    assert!(tree.len().is_err());
    assert!(tree.is_empty().is_err());
}

#[test]
fn cancelled_and_foreign_scopes_cannot_use_retained_handles() {
    let f = Fixture::new();
    let foreign = Fixture::new();
    let db = f.open();
    let tree = db.open_tree(b"records").unwrap();
    tree.insert(b"kept", b"value").unwrap();
    crate::cancellation::scope(Arc::new(AtomicBool::new(true)), || {
        assert!(db.get(b"kept").is_err());
        assert!(tree.insert(b"late", b"bad").is_err());
    });
    with_runtime_lifetime(&foreign.lease(), || {
        assert!(db.get(b"kept").is_err());
        assert!(tree.get(b"kept").is_err());
    })
    .unwrap();
    assert_eq!(tree.get(b"kept").unwrap().as_deref(), Some(&b"value"[..]));
}

#[test]
fn iterator_checks_each_direction_and_fuses_after_cancellation() {
    let f = Fixture::new();
    let db = f.open();
    let tree = db.open_tree(b"records").unwrap();
    tree.insert(b"a", b"one").unwrap();
    tree.insert(b"b", b"two").unwrap();
    let mut forward = tree.iter();
    let mut backward = tree.scan_prefix(b"");
    crate::cancellation::scope(Arc::new(AtomicBool::new(true)), || {
        assert!(forward.next().unwrap().is_err());
        assert!(backward.next_back().unwrap().is_err());
    });
    assert!(forward.next().is_none());
    assert!(forward.next_back().is_none());
    assert!(backward.next().is_none());
    assert!(backward.next_back().is_none());
    assert_eq!(tree.iter().count(), 2);
}

#[test]
fn iterator_created_after_revocation_reports_error_not_empty_success() {
    let mut f = Fixture::new();
    let db = f.open();
    let tree = db.open_tree(b"records").unwrap();
    f.service.take();
    let mut rows = tree.iter();
    assert!(rows.next().unwrap().is_err());
    assert!(rows.next().is_none());
}

#[test]
fn iterator_alone_blocks_root_and_rejects_after_owner_closure() {
    let mut f = Fixture::new();
    let db = f.open();
    let tree = db.open_tree(b"records").unwrap();
    tree.insert(b"kept", b"value").unwrap();
    tree.insert(b"other", b"still unconsumed").unwrap();
    let mut rows = tree.iter();
    assert!(rows.next().unwrap().is_ok());
    drop(tree);
    drop(db);
    stop_and_evict(&mut f);
    locked(&f);
    assert!(rows.next_back().unwrap().is_err());
    drop(rows);
    assert!(lock_catalog_root(&f.root).is_ok());
}

#[test]
fn storage_identity_substitution_permanently_revokes_all_clones() {
    let f = Fixture::new();
    let db = f.open();
    let other = db.clone();
    let tree = db.open_tree(b"records").unwrap();
    tree.insert(b"kept", b"value").unwrap();
    let saved = f.path().with_extension("saved");
    fs::rename(f.path(), &saved).unwrap();
    fs::create_dir(f.path()).unwrap();
    assert!(db.get(b"a").is_err());
    fs::remove_dir(f.path()).unwrap();
    fs::rename(saved, f.path()).unwrap();
    assert!(other.get(b"a").is_err());
    assert!(tree.get(b"kept").is_err());
}

#[test]
fn lock_identity_substitution_denies_existing_tree() {
    let f = Fixture::new();
    let db = f.open();
    let tree = db.open_tree(b"records").unwrap();
    let lock = f.root.join(".runtime.lock");
    fs::rename(&lock, f.root.join("saved.lock")).unwrap();
    use std::os::unix::fs::OpenOptionsExt;
    fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(lock)
        .unwrap();
    assert!(tree.insert(b"late", b"bad").is_err());
}

#[test]
fn genuine_handle_crosses_thread_and_works_without_session_or_cache() {
    let mut f = Fixture::new();
    let db = f.open();
    let retained = db.clone();
    drop(db);
    f.session.take();
    crate::storage::close_sled_under(&f.root).unwrap();
    std::thread::spawn(move || {
        retained.insert(b"thread", b"real").unwrap();
        assert_eq!(
            retained.get(b"thread").unwrap().as_deref(),
            Some(&b"real"[..])
        );
    })
    .join()
    .unwrap();
}

#[test]
fn standalone_handle_cannot_enter_a_runtime_original_scope() {
    let f = Fixture::new();
    let scratch = tempfile::tempdir().unwrap();
    let raw = open_sled_db(&scratch.path().join("standalone")).unwrap();
    with_runtime_lifetime(&f.lease(), || {
        assert!(raw.insert(b"bad", b"not adopted").is_err())
    })
    .unwrap();
    raw.insert(b"standalone", b"still valid").unwrap();
    drop(raw);
    crate::storage::close_sled_under(scratch.path()).unwrap();
}

#[test]
fn failed_constructor_does_not_keep_original_lock_after_cache_close() {
    let mut f = Fixture::new();
    fs::write(f.path(), b"not directory").unwrap();
    assert!(
        with_runtime_lifetime(&f.lease(), || open_sled_db(&f.path()))
            .unwrap()
            .is_err()
    );
    stop_and_evict(&mut f);
    assert!(lock_catalog_root(&f.root).is_ok());
}

#[test]
fn retained_thread_rejects_after_closure_then_releases_actual_lock() {
    let mut f = Fixture::new();
    let db = f.open();
    let (send, ready) = std::sync::mpsc::channel();
    let (release, wait) = std::sync::mpsc::channel();
    let thread = std::thread::spawn(move || {
        send.send(()).unwrap();
        wait.recv().unwrap();
        assert!(db.insert(b"late", b"bad").is_err());
    });
    ready.recv().unwrap();
    stop_and_evict(&mut f);
    let root_was_locked = lock_catalog_root(&f.root).is_err();
    release.send(()).unwrap();
    let result = thread.join();
    assert!(root_was_locked);
    result.unwrap();
    assert!(lock_catalog_root(&f.root).is_ok());
}

#[test]
fn ordinary_unwind_destroys_retained_handles_without_new_authority() {
    let mut f = Fixture::new();
    let db = f.open();
    let tree = db.open_tree(b"records").unwrap();
    drop(db);
    stop_and_evict(&mut f);
    locked(&f);
    assert!(
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            let _owned = tree;
            panic!("own ordinary unwind");
        }))
        .is_err()
    );
    assert!(lock_catalog_root(&f.root).is_ok());
}

#[test]
fn revocation_inside_real_insert_reports_partial_effect_without_rollback() {
    // sled converts Into<IVec> after the facade's entry check. This real callback
    // deterministically closes the owner at that boundary, without fake IO/types.
    struct ClosingValue(Service);
    impl From<ClosingValue> for sled::IVec {
        fn from(value: ClosingValue) -> Self {
            drop(value.0);
            Self::from(&b"actual partial value"[..])
        }
    }
    let mut f = Fixture::new();
    let path = f.path();
    let db = f.open();
    let owner = f.service.take().unwrap();
    let error = db.insert(b"partial", ClosingValue(owner)).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("operation completed; final validation failed")
    );
    assert!(db.get(b"partial").is_err());
    drop(db);
    f.session.take();
    crate::storage::close_sled_under(&f.root).unwrap();
    assert!(lock_catalog_root(&f.root).is_ok());
    // Offline inspection of this fresh fixture, not a new runtime/adoption.
    let offline = sled::open(path).unwrap();
    assert_eq!(
        offline.get(b"partial").unwrap().as_deref(),
        Some(&b"actual partial value"[..])
    );
}

#[test]
fn ancestor_alias_outside_root_revokes_handles_even_with_same_final_inode() {
    let f = Fixture::new();
    let db = f.open();
    let clone = db.clone();
    let tree = db.open_tree(b"records").unwrap();
    tree.insert(b"kept", b"value").unwrap();
    let library = f.path().parent().unwrap().to_path_buf();
    let moved = f.outer.path().join("moved-outside-root");
    fs::rename(&library, &moved).unwrap();
    std::os::unix::fs::symlink(&moved, &library).unwrap();
    let denied = db.get(b"a").is_err();
    // Always restore this own fixture before assertions; no retained real roots.
    fs::remove_file(&library).unwrap();
    fs::rename(moved, &library).unwrap();
    assert!(
        denied,
        "matching final inode does not authorize an escaped ancestor"
    );
    assert!(clone.get(b"a").is_err());
    assert!(tree.get(b"kept").is_err());
}

// Always restore the finite own fixture before evaluating assertions.
fn with_changed_path(f: &Fixture, variant: usize, operation: impl FnOnce() -> bool) -> bool {
    let path = if variant == 1 {
        f.path().parent().unwrap().to_path_buf()
    } else {
        f.path()
    };
    let saved = f.outer.path().join("changed-path");
    fs::rename(&path, &saved).unwrap();
    match variant {
        0 => fs::create_dir(&path).unwrap(),
        1 => std::os::unix::fs::symlink(&saved, &path).unwrap(),
        2 => {}
        _ => unreachable!(),
    }
    let result = operation();
    match variant {
        0 => fs::remove_dir(&path).unwrap(),
        1 => fs::remove_file(&path).unwrap(),
        _ => {}
    }
    fs::rename(saved, path).unwrap();
    result
}

#[test]
fn cache_and_metadata_observation_revoke_all_derived_handles() {
    for metadata in [false, true] {
        for variant in 0..3 {
            let f = Fixture::new();
            let db = f.open();
            let clone = db.clone();
            let tree = db.open_tree(b"records").unwrap();
            let rejected = with_changed_path(&f, variant, || {
                with_runtime_lifetime(&f.lease(), || {
                    if metadata {
                        crate::storage::check_existing_cache_lifetime(&f.path()).is_err()
                    } else {
                        open_sled_db(&f.path()).is_err()
                    }
                })
                .unwrap()
            });
            assert!(rejected);
            assert!(
                clone.get(b"a").is_err(),
                "metadata={metadata}, variant={variant} must latch observation"
            );
            assert!(tree.get(b"a").is_err());
        }
    }
}

#[test]
fn foreign_cache_observer_cannot_poison_legitimate_original() {
    for metadata in [false, true] {
        for variant in 0..3 {
            for foreign_scope in [false, true] {
                let f = Fixture::new();
                let foreign = Fixture::new();
                let db = f.open();
                db.insert(b"kept", b"original").unwrap();
                let rejected = with_changed_path(&f, variant, || {
                    let observe = || {
                        if metadata {
                            crate::storage::check_existing_cache_lifetime(&f.path()).is_err()
                        } else {
                            open_sled_db(&f.path()).is_err()
                        }
                    };
                    if foreign_scope {
                        with_runtime_lifetime(&foreign.lease(), observe).unwrap()
                    } else {
                        observe()
                    }
                });
                assert!(rejected);
                assert_eq!(db.get(b"kept").unwrap().as_deref(), Some(&b"original"[..]));
            }
        }
    }
}
