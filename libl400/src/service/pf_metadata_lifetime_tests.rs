//! Real PF schema/member writers under original Service authority.
use super::*;
use crate::{
    db::{PfSchema, PhysicalFile, add_pf_member, write_pf_schema},
    storage::with_runtime_lifetime,
};

struct Fixture {
    _outer: tempfile::TempDir,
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
            _outer: outer,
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
fn scoped_schema_and_member_writers_preserve_existing_format() {
    let f = Fixture::new();
    let pf = f.file();
    f.scope(|| write_pf_schema(&pf.path, &PfSchema::minimal(64)))
        .unwrap();
    f.scope(|| add_pf_member(&pf.path, "one")).unwrap();
    f.scope(|| add_pf_member(&pf.path, "ONE")).unwrap();
    assert_eq!(
        crate::db::read_pf_schema(&pf.path).unwrap(),
        PfSchema::minimal(64)
    );
    assert_eq!(
        crate::db::list_pf_members(&pf.path).unwrap(),
        vec!["PF_MEMBER", "ONE"]
    );
    let opened = f
        .scope(|| PhysicalFile::open_member(&pf.path, "ONE"))
        .unwrap();
    opened.write_rcd(b"key", b"same backend").unwrap();
    assert_eq!(opened.chain_rcd(b"key").unwrap(), b"same backend");
}

#[test]
fn revoked_scope_refuses_both_writers_without_changing_metadata_or_trees() {
    let mut f = Fixture::new();
    let pf = f.file();
    let lease = f.lease();
    let raw = f.scope(|| crate::storage::open_sled_db(&pf.path)).unwrap();
    let trees = raw.tree_names().unwrap();
    with_runtime_lifetime(&lease, || {
        f.service.take();
        assert!(write_pf_schema(&pf.path, &PfSchema::minimal(64)).is_err());
        assert!(add_pf_member(&pf.path, "NOPE").is_err());
    })
    .unwrap();
    assert_eq!(crate::db::read_pf_schema(&pf.path).unwrap().record_len, 32);
    assert!(raw.tree_names().is_err());
    let path = pf.path.clone();
    drop(raw);
    drop(pf);
    drop(lease);
    f.session.take();
    crate::storage::close_sled_under(&f.root).unwrap();
    assert!(lock_catalog_root(&f.root).is_ok());
    // sled does not promise inventory ordering across a real reopen.
    assert_eq!(
        sled::open(path)
            .unwrap()
            .tree_names()
            .into_iter()
            .collect::<std::collections::BTreeSet<_>>(),
        trees.into_iter().collect::<std::collections::BTreeSet<_>>()
    );
}

#[test]
fn bound_cache_cannot_be_modified_by_absent_or_foreign_scope() {
    let f = Fixture::new();
    let other = Fixture::new();
    let pf = f.file();
    assert!(write_pf_schema(&pf.path, &PfSchema::minimal(64)).is_err());
    assert!(add_pf_member(&pf.path, "NOPE").is_err());
    assert!(
        other
            .scope(|| write_pf_schema(&pf.path, &PfSchema::minimal(64)))
            .is_err()
    );
    assert!(other.scope(|| add_pf_member(&pf.path, "NOPE")).is_err());
    assert_eq!(crate::db::read_pf_schema(&pf.path).unwrap().record_len, 32);
}

#[test]
fn standalone_embedding_keeps_metadata_writer_support() {
    let root = tempfile::tempdir().unwrap();
    let library = crate::object::create_library(root.path(), "LIB").unwrap();
    let pf = crate::db::create_pf(&library, "ROWS", 32).unwrap();
    write_pf_schema(&pf.path, &PfSchema::minimal(64)).unwrap();
    add_pf_member(&pf.path, "ONE").unwrap();
    assert_eq!(crate::db::read_pf_schema(&pf.path).unwrap().record_len, 64);
    drop(pf);
    crate::storage::close_sled_under(root.path()).unwrap();
}

#[test]
fn cancelled_call_is_no_effect_and_does_not_revoke_original() {
    let f = Fixture::new();
    let pf = f.file();
    crate::cancellation::scope(Arc::new(AtomicBool::new(true)), || {
        assert!(
            with_runtime_lifetime(&f.lease(), || write_pf_schema(
                &pf.path,
                &PfSchema::minimal(64)
            ))
            .is_err()
        );
    });
    assert_eq!(crate::db::read_pf_schema(&pf.path).unwrap().record_len, 32);
    f.scope(|| add_pf_member(&pf.path, "LATER")).unwrap();
}

#[test]
fn owner_closed_after_reservation_refuses_first_effect() {
    let mut f = Fixture::new();
    let pf = f.file();
    let owner = f.service.take().unwrap();
    assert!(
        f.scope(|| crate::db::with_metadata_observer(
            "reserved",
            move || drop(owner),
            || write_pf_schema(&pf.path, &PfSchema::minimal(64))
        ))
        .is_err()
    );
    assert_eq!(crate::db::read_pf_schema(&pf.path).unwrap().record_len, 32);
}

#[test]
fn owner_closed_after_mutex_admission_refuses_first_effect() {
    let mut f = Fixture::new();
    let pf = f.file();
    let raw = f.scope(|| crate::storage::open_sled_db(&pf.path)).unwrap();
    let owner = f.service.take().unwrap();
    assert!(
        f.scope(|| crate::db::with_metadata_observer(
            "locked",
            move || drop(owner),
            || add_pf_member(&pf.path, "NOPE")
        ))
        .is_err()
    );
    assert_eq!(
        crate::db::list_pf_members(&pf.path).unwrap(),
        vec!["PF_MEMBER"]
    );
    assert!(raw.tree_names().is_err());
    let path = pf.path.clone();
    drop(raw);
    drop(pf);
    f.session.take();
    crate::storage::close_sled_under(&f.root).unwrap();
    assert!(lock_catalog_root(&f.root).is_ok());
    let offline = sled::open(path).unwrap();
    assert!(
        !offline
            .tree_names()
            .iter()
            .any(|n| n.as_ref() == b"PF_MEMBER_NOPE")
    );
}

#[test]
fn revocation_after_first_real_schema_write_returns_error_and_preserves_partial_state() {
    let mut f = Fixture::new();
    let pf = f.file();
    let owner = f.service.take().unwrap();
    assert!(
        f.scope(|| crate::db::with_metadata_observer(
            "written",
            move || drop(owner),
            || write_pf_schema(
                &pf.path,
                &PfSchema {
                    record_len: 64,
                    fields: vec![],
                    key_fields: vec!["NEW".into()]
                }
            )
        ))
        .is_err()
    );
    let observed = crate::db::read_pf_schema(&pf.path).unwrap();
    assert_eq!(observed.record_len, 64);
    assert_eq!(observed.key_fields, vec!["KEY"]);
}

#[test]
fn revocation_after_member_publication_preserves_effect_and_error() {
    let mut f = Fixture::new();
    let pf = f.file();
    let owner = f.service.take().unwrap();
    assert!(
        f.scope(|| crate::db::with_metadata_observer(
            "written",
            move || drop(owner),
            || add_pf_member(&pf.path, "PARTIAL")
        ))
        .is_err()
    );
    assert_eq!(
        crate::db::list_pf_members(&pf.path).unwrap(),
        vec!["PF_MEMBER", "PARTIAL"]
    );
}

#[test]
fn substituted_path_after_reservation_does_not_redirect_metadata_to_replacement() {
    let f = Fixture::new();
    let pf = f.file();
    let path = pf.path.clone();
    let held = path.with_file_name("HELD");
    let old = held.clone();
    let changed = path.clone();
    assert!(
        f.scope(|| crate::db::with_metadata_observer(
            "reserved",
            move || {
                fs::rename(&changed, &old).unwrap();
                fs::create_dir(&changed).unwrap();
            },
            || write_pf_schema(&path, &PfSchema::minimal(64))
        ))
        .is_err()
    );
    assert!(
        xattr::get(&path, crate::storage::L400_RECORD_LEN_ATTR)
            .unwrap()
            .is_none()
    );
    assert_eq!(crate::db::read_pf_schema(&held).unwrap().record_len, 32);
    fs::remove_dir(&path).unwrap();
    fs::rename(&held, &path).unwrap();
}

#[test]
fn canonical_alias_updates_the_original_without_minting_authority() {
    let f = Fixture::new();
    let pf = f.file();
    let alias = pf.path.with_file_name("ALIAS");
    std::os::unix::fs::symlink(&pf.path, &alias).unwrap();
    f.scope(|| add_pf_member(&alias, "ONE")).unwrap();
    assert_eq!(
        crate::db::list_pf_members(&pf.path).unwrap(),
        vec!["PF_MEMBER", "ONE"]
    );
}

#[test]
fn wrong_object_and_invalid_member_preserve_metadata() {
    let f = Fixture::new();
    let pf = f.file();
    assert!(
        f.scope(|| write_pf_schema(&f.root, &PfSchema::minimal(64)))
            .is_err()
    );
    assert!(f.scope(|| add_pf_member(&pf.path, "../BAD")).is_err());
    assert_eq!(crate::db::read_pf_schema(&pf.path).unwrap().record_len, 32);
}

#[test]
fn unwind_after_real_write_preserves_partial_metadata_and_restores_observer_scope() {
    let f = Fixture::new();
    let pf = f.file();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        f.scope(|| {
            crate::db::with_metadata_observer(
                "written",
                || panic!("after real metadata write"),
                || write_pf_schema(&pf.path, &PfSchema::minimal(64)),
            )
        })
    }));
    assert!(result.is_err());
    assert_eq!(crate::db::read_pf_schema(&pf.path).unwrap().record_len, 64);
    assert!(
        crate::storage::open_sled_db(&pf.path).is_err(),
        "runtime TLS restored to absence"
    );
}

#[cfg(not(feature = "berkeleydb"))]
#[test]
fn concurrent_member_writers_keep_both_updates_under_one_resource_gate() {
    use std::time::Duration;
    let f = Fixture::new();
    let pf = f.file();
    let (registered, ready) = std::sync::mpsc::channel();
    let mut threads = vec![];
    let mut releases = vec![];
    for member in ["FIRST", "SECOND"] {
        let lease = f.lease();
        let path = pf.path.clone();
        let registered = registered.clone();
        let (resume, paused) = std::sync::mpsc::channel();
        releases.push(resume);
        threads.push(std::thread::spawn(move || {
            with_runtime_lifetime(&lease, || {
                crate::db::with_metadata_observer(
                    "reserved",
                    move || {
                        registered.send(()).unwrap();
                        paused.recv_timeout(Duration::from_secs(2)).unwrap();
                    },
                    || add_pf_member(&path, member),
                )
            })
            .unwrap()
        }));
    }
    for _ in 0..2 {
        ready.recv_timeout(Duration::from_secs(2)).unwrap();
    }
    for resume in releases {
        resume.send(()).unwrap();
    }
    for thread in threads {
        thread.join().unwrap().unwrap();
    }
    let mut members = crate::db::list_pf_members(&pf.path).unwrap();
    members.sort();
    assert_eq!(members, vec!["FIRST", "PF_MEMBER", "SECOND"]);
}

#[cfg(not(feature = "berkeleydb"))]
#[test]
fn cancellation_while_waiting_for_schema_writer_refuses_member_effect() {
    use std::time::Duration;
    let f = Fixture::new();
    let pf = f.file();
    let flag = Arc::new(AtomicBool::new(false));
    let (locked, ready) = std::sync::mpsc::channel();
    let (resume, paused) = std::sync::mpsc::channel();
    let lease = f.lease();
    let path = pf.path.clone();
    let writer = std::thread::spawn(move || {
        with_runtime_lifetime(&lease, || {
            crate::db::with_metadata_observer(
                "locked",
                move || {
                    locked.send(()).unwrap();
                    paused.recv_timeout(Duration::from_secs(2)).unwrap();
                },
                || write_pf_schema(&path, &PfSchema::minimal(64)),
            )
        })
        .unwrap()
    });
    ready.recv_timeout(Duration::from_secs(2)).unwrap();
    let (reserved, admitted) = std::sync::mpsc::channel();
    let lease = f.lease();
    let path = pf.path.clone();
    let cancelled = flag.clone();
    let waiter = std::thread::spawn(move || {
        crate::cancellation::scope(cancelled, || {
            with_runtime_lifetime(&lease, || {
                crate::db::with_metadata_observer(
                    "reserved",
                    move || reserved.send(()).unwrap(),
                    || add_pf_member(&path, "NOPE"),
                )
            })
            .unwrap()
        })
    });
    admitted.recv_timeout(Duration::from_secs(2)).unwrap();
    flag.store(true, std::sync::atomic::Ordering::Release);
    resume.send(()).unwrap();
    writer.join().unwrap().unwrap();
    assert!(waiter.join().unwrap().is_err());
    assert_eq!(
        crate::db::list_pf_members(&pf.path).unwrap(),
        vec!["PF_MEMBER"]
    );
}

#[cfg(not(feature = "berkeleydb"))]
#[test]
fn command_presence_decision_is_serialized_for_same_member() {
    use std::time::Duration;
    let f = Fixture::new();
    let pf = f.file();
    let (registered, ready) = std::sync::mpsc::channel();
    let mut threads = vec![];
    let mut releases = vec![];
    for _ in 0..2 {
        let lease = f.lease();
        let path = pf.path.clone();
        let registered = registered.clone();
        let (resume, paused) = std::sync::mpsc::channel();
        releases.push(resume);
        threads.push(std::thread::spawn(move || {
            with_runtime_lifetime(&lease, || {
                crate::db::with_metadata_observer(
                    "reserved",
                    move || {
                        registered.send(()).unwrap();
                        paused.recv_timeout(Duration::from_secs(2)).unwrap();
                    },
                    || crate::db::add_pf_member_if_absent(&path, "ONCE"),
                )
            })
            .unwrap()
        }));
    }
    for _ in 0..2 {
        ready.recv_timeout(Duration::from_secs(2)).unwrap();
    }
    for resume in releases {
        resume.send(()).unwrap();
    }
    let mut results = threads
        .into_iter()
        .map(|t| t.join().unwrap().unwrap())
        .collect::<Vec<_>>();
    results.sort();
    assert_eq!(results, vec![false, true]);
    assert_eq!(
        crate::db::list_pf_members(&pf.path).unwrap(),
        vec!["PF_MEMBER", "ONCE"]
    );
}

#[test]
fn real_session_addpfm_preserves_duplicate_rejection() {
    let mut f = Fixture::new();
    let _pf = f.file();
    let request = || Request {
        version: PROTOCOL_VERSION,
        command: "ADDPFM".into(),
        arguments: crate::cl::tokenize("FILE(QTEMP/ROWS) MBR(ONE)").unwrap(),
        structured: true,
    };
    let first = f.session.as_mut().unwrap().execute(request());
    assert_eq!(first.code, "CPF0000", "{first:?}");
    let again = f.session.as_mut().unwrap().execute(request());
    assert_ne!(again.code, "CPF0000", "{again:?}");
}

#[test]
fn standalone_relative_path_keeps_original_backend_cache_key() {
    let directory = tempfile::tempdir_in(".").unwrap();
    let relative = PathBuf::from(".").join(directory.path().file_name().unwrap());
    let library = crate::object::create_library(&relative, "LIB").unwrap();
    let pf = crate::db::create_pf(&library, "ROWS", 32).unwrap();
    assert!(!pf.path.is_absolute());
    write_pf_schema(&pf.path, &PfSchema::minimal(64)).unwrap();
    add_pf_member(&pf.path, "ONE").unwrap();
    assert_eq!(crate::db::read_pf_schema(&pf.path).unwrap().record_len, 64);
    assert_eq!(
        crate::db::list_pf_members(&pf.path).unwrap(),
        vec!["PF_MEMBER", "ONE"]
    );
    drop(pf);
    crate::storage::close_sled_under(&relative).unwrap();
}

#[test]
fn schema_does_not_reopen_backend_after_eviction_with_live_pf() {
    let f = Fixture::new();
    let pf = f.file();
    f.evict();
    f.scope(|| write_pf_schema(&pf.path, &PfSchema::minimal(64)))
        .unwrap();
    assert_eq!(crate::db::read_pf_schema(&pf.path).unwrap().record_len, 64);
}

#[test]
fn standalone_schema_alias_does_not_open_a_second_backend() {
    let directory = tempfile::tempdir().unwrap();
    let library = crate::object::create_library(directory.path(), "LIB").unwrap();
    let pf = crate::db::create_pf(&library, "ROWS", 32).unwrap();
    let alias = library.join("ALIAS");
    std::os::unix::fs::symlink(&pf.path, &alias).unwrap();
    write_pf_schema(&alias, &PfSchema::minimal(64)).unwrap();
    assert_eq!(crate::db::read_pf_schema(&pf.path).unwrap().record_len, 64);
    drop(pf);
    crate::storage::close_sled_under(directory.path()).unwrap();
}

#[test]
fn original_lease_does_not_grant_missing_pf_change_authority() {
    let f = Fixture::new();
    let pf = f.file();
    let profile = f.scope(|| crate::auth::L400Identity::from_env().profile);
    xattr::set(&pf.path, crate::object::L400_OWNER_ATTR, b"OTHER").unwrap();
    crate::auth::set_object_authorities(
        &pf.path,
        &std::collections::HashMap::from([(profile, crate::auth::L400Authority::Use)]),
    )
    .unwrap();
    assert!(
        f.scope(|| write_pf_schema(&pf.path, &PfSchema::minimal(64)))
            .is_err()
    );
    assert!(f.scope(|| add_pf_member(&pf.path, "DENIED")).is_err());
    assert_eq!(crate::db::read_pf_schema(&pf.path).unwrap().record_len, 32);
    assert_eq!(
        crate::db::list_pf_members(&pf.path).unwrap(),
        vec!["PF_MEMBER"]
    );
}

#[test]
fn object_authority_revoked_after_first_descriptor_write_preserves_partial_error() {
    let f = Fixture::new();
    let pf = f.file();
    let path = pf.path.clone();
    let profile = f.scope(|| crate::auth::L400Identity::from_env().profile);
    xattr::set(&pf.path, crate::object::L400_OWNER_ATTR, b"OTHER").unwrap();
    crate::auth::set_object_authorities(
        &pf.path,
        &std::collections::HashMap::from([(profile.clone(), crate::auth::L400Authority::Change)]),
    )
    .unwrap();
    assert!(
        f.scope(|| crate::db::with_metadata_observer(
            "written",
            move || {
                crate::auth::set_object_authorities(
                    &path,
                    &std::collections::HashMap::from([(profile, crate::auth::L400Authority::Use)]),
                )
                .unwrap();
            },
            || write_pf_schema(
                &pf.path,
                &PfSchema {
                    record_len: 64,
                    fields: vec![],
                    key_fields: vec!["NOPE".into()]
                }
            )
        ))
        .is_err()
    );
    let schema = crate::db::read_pf_schema(&pf.path).unwrap();
    assert_eq!(schema.record_len, 64);
    assert_eq!(schema.key_fields, vec!["KEY"]);
}
