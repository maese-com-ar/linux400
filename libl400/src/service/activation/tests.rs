//! Actual catalog/NSS/authority + emitted native RPG consumer in private roots.
//! No installed dispatcher/Worker/CALL/history/recover, credentials or host policy.
use super::*;
use crate::service::{PeerCredentials, Session};
use std::{cell::Cell, collections::BTreeMap, sync::atomic::AtomicUsize};
mod native_provider {
    include!("counter_native.inc");
}
const SOURCE: &str = include_str!("counter.rpgle");
pub(super) struct Fixture {
    pub(in crate::service) _toolchain_lifetime_owner: Option<crate::service::lifetime::Owner>,
    pub(super) root: tempfile::TempDir,
    sessions: Vec<Session>,
}
impl Fixture {
    pub(super) fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        crate::bootstrap_l400_root(root.path()).unwrap();
        for name in [
            ".jobs",
            ".catalog-pending",
            ".catalog-stage",
            ".catalog-audit",
        ] {
            crate::service::private_directory(&root.path().join(name)).unwrap();
        }
        let peer = PeerCredentials {
            pid: std::process::id() as i32,
            uid: unsafe { libc::geteuid() },
            gid: unsafe { libc::getegid() },
        };
        let sessions = (0..2)
            .map(|_| Session::create(root.path(), peer, None).unwrap())
            .collect::<Vec<_>>();
        let lib = root.path().join("APP");
        fs::create_dir(&lib).unwrap();
        let svc = lib.join("COUNTER");
        fs::write(&svc, SOURCE).unwrap();
        crate::context::with_context(&sessions[0].context, || {
            crate::catalog_object(&lib, "*LIB", Some("LIB"), None).unwrap();
            crate::catalog_object(&svc, "*SRVPGM", Some("SRVPGM"), None).unwrap();
        });
        let (daemon, _) = crate::identity::named_account("DAEMON").unwrap().unwrap();
        assert_ne!(daemon, peer.uid);
        for p in [&lib, &svc] {
            xattr::set(p, object::L400_OWNER_ATTR, b"DAEMON").unwrap();
            xattr::set(
                p,
                object::L400_OWNER_UID_ATTR,
                daemon.to_string().as_bytes(),
            )
            .unwrap();
            auth::set_object_authorities(
                p,
                &[
                    (
                        sessions[0].context.identity.profile.clone(),
                        L400Authority::Use,
                    ),
                    ("*PUBLIC".into(), L400Authority::Exclude),
                ]
                .into(),
            )
            .unwrap();
        }
        Self {
            _toolchain_lifetime_owner: None,
            root,
            sessions,
        }
    }
    pub(super) fn session_mut(&mut self, n: usize) -> &mut Session {
        &mut self.sessions[n]
    }
    pub(crate) fn session(&self, n: usize) -> &Session {
        &self.sessions[n]
    }
    pub(super) fn owner(&self, n: usize) -> Owner {
        let s = &self.sessions[n];
        Owner::from_authenticated_parts(
            self.root.path().into(),
            SessionId::try_from(s.job_id.clone()).unwrap(),
            s.peer,
            s.context.identity.clone(),
        )
        .unwrap()
    }
    pub(super) fn rights(&self, path: &str, level: L400Authority) {
        auth::set_object_authorities(
            &self.root.path().join(path),
            &[
                (self.sessions[0].context.identity.profile.clone(), level),
                ("*PUBLIC".into(), L400Authority::Exclude),
            ]
            .into(),
        )
        .unwrap();
    }
}
enum Backend {
    Native(l400_rpg_frontend::native::NativeProgram),
    Interpreted(l400_rpg_frontend::Program),
}
struct Counter {
    backend: Backend,
    values: BTreeMap<String, String>,
}
impl Counter {
    fn from_image(i: &Image) -> Result<Self, String> {
        let source = std::str::from_utf8(i.bytes()).map_err(|e| e.to_string())?;
        let backend = if source == SOURCE {
            Backend::Native(native_provider::program().map_err(|e| e.to_string())?)
        } else {
            Backend::Interpreted(
                l400_rpg_frontend::Program::compile(source).map_err(|e| e.to_string())?,
            )
        };
        Ok(Self {
            backend,
            values: BTreeMap::new(),
        })
    }
    fn call(&mut self) -> Result<Vec<u8>, String> {
        let (names, result) = match &self.backend {
            Backend::Native(p) => (p.variables(), p.execute(&self.values)),
            Backend::Interpreted(p) => (p.variables(), p.execute(&self.values)),
        };
        let result = result.map_err(|e| e.to_string())?;
        let mut next = BTreeMap::new();
        for n in names {
            next.insert(n.clone(), result.text(&n).map_err(|e| e.to_string())?);
        }
        let bytes = format!("{}|{}", next["COUNT"], next["TOTAL"]).into_bytes();
        self.values = next;
        Ok(bytes)
    }
}
fn call(m: &Manager<Counter>, o: &Owner, j: &JobHandle<Counter>, b: &Binding<Counter>) -> String {
    let mut out = [0xa5; 128];
    let n = m.invoke(o, j, b, &mut out, Counter::call).unwrap();
    assert!(out[n..].iter().all(|b| *b == 0xa5));
    String::from_utf8(out[..n].to_vec()).unwrap()
}
#[test]
fn native_provider_is_exact_emission_from_reviewed_rpg_source() {
    assert_eq!(
        l400_rpg_frontend::Program::compile(SOURCE)
            .unwrap()
            .emit_rust_module()
            .unwrap(),
        include_str!("counter_native.inc")
    );
}
#[test]
fn real_native_rpg_state_resides_across_calls_and_is_private_per_job() {
    let f = Fixture::new();
    let a = f.owner(0);
    let b = f.owner(1);
    let m = Manager::new(2, 2).unwrap();
    let ja = m.open(&a).unwrap();
    let again = m.open(&a).unwrap();
    let jb = m.open(&b).unwrap();
    let starts = Cell::new(0);
    let ba = m
        .bind(&a, &ja, "APP/COUNTER", |i| {
            starts.set(starts.get() + 1);
            Counter::from_image(i)
        })
        .unwrap();
    let aa = m
        .bind(&a, &again, "APP/COUNTER", |_| {
            panic!("existing state must not be reconstructed")
        })
        .unwrap();
    let bb = m.bind(&b, &jb, "APP/COUNTER", Counter::from_image).unwrap();
    assert_eq!(call(&m, &a, &ja, &ba), "1|9007199254740992.04");
    assert_eq!(call(&m, &a, &again, &aa), "2|9007199254740992.05");
    assert_eq!(call(&m, &b, &jb, &bb), "1|9007199254740992.04");
    assert_eq!(starts.get(), 1);
}
#[test]
fn revocation_at_entry_refuses_provider_and_at_copy_out_preserves_prior_state_effects() {
    let f = Fixture::new();
    let o = f.owner(0);
    let m = Manager::new(2, 2).unwrap();
    let j = m.open(&o).unwrap();
    let b = m.bind(&o, &j, "APP/COUNTER", Counter::from_image).unwrap();
    for path in ["APP", "APP/COUNTER"] {
        f.rights(path, L400Authority::Exclude);
        let mut out = [165; 128];
        assert!(matches!(
            m.invoke(&o, &j, &b, &mut out, |_| panic!(
                "no provider after entry denial"
            )),
            Err(Error::Denied)
        ));
        assert_eq!(out, [165; 128]);
        f.rights(path, L400Authority::Use);
    }
    assert_eq!(call(&m, &o, &j, &b), "1|9007199254740992.04");
    let mut out = [165; 128];
    let result = m.invoke(&o, &j, &b, &mut out, |s| {
        let result = s.call();
        f.rights("APP/COUNTER", L400Authority::Exclude);
        result
    });
    assert!(matches!(result, Err(Error::Denied)));
    assert_eq!(out, [165; 128]);
    f.rights("APP/COUNTER", L400Authority::Use);
    assert_eq!(call(&m, &o, &j, &b), "3|9007199254740992.06");
}
#[test]
fn replacement_never_adopts_state_and_explicit_new_version_is_fresh() {
    let f = Fixture::new();
    let o = f.owner(0);
    let m = Manager::new(2, 3).unwrap();
    let j = m.open(&o).unwrap();
    let b = m.bind(&o, &j, "APP/COUNTER", Counter::from_image).unwrap();
    assert_eq!(call(&m, &o, &j, &b), "1|9007199254740992.04");
    fs::write(
        f.root.path().join("APP/COUNTER"),
        SOURCE.replace("Count+=1", "Count+=10"),
    )
    .unwrap();
    let mut out = [165; 128];
    assert!(matches!(
        m.invoke(&o, &j, &b, &mut out, |_| panic!("old code never called")),
        Err(Error::VersionChanged)
    ));
    assert_eq!(out, [165; 128]);
    let b2 = m.bind(&o, &j, "APP/COUNTER", Counter::from_image).unwrap();
    assert_ne!(b.version(), b2.version());
    assert_eq!(call(&m, &o, &j, &b2), "10|9007199254740992.04");
    assert_eq!(m.versions(&o, &j).unwrap().len(), 2);
    let old = m.reclaim(&o, &j, b.version()).unwrap().unwrap();
    assert_eq!(old.values["COUNT"], "1");
    assert!(matches!(
        m.invoke(&o, &j, &b, &mut out, Counter::call),
        Err(Error::Closed)
    ));
}
#[test]
fn changed_catalog_id_and_final_image_change_are_detected_without_copy_out() {
    for id in [true, false] {
        let f = Fixture::new();
        let o = f.owner(0);
        let m = Manager::new(1, 2).unwrap();
        let j = m.open(&o).unwrap();
        let b = m.bind(&o, &j, "APP/COUNTER", Counter::from_image).unwrap();
        let mut out = [165; 128];
        let result = m.invoke(&o, &j, &b, &mut out, |s| {
            let result = s.call();
            let p = f.root.path().join("APP/COUNTER");
            if id {
                xattr::set(&p, object::L400_ID_ATTR, b"replacement-id").unwrap()
            } else {
                fs::write(&p, SOURCE.replace("Count+=1", "Count+=2")).unwrap()
            }
            result
        });
        assert!(matches!(result, Err(Error::VersionChanged)));
        assert_eq!(out, [165; 128]);
        let resident = m.reclaim(&o, &j, b.version()).unwrap().unwrap();
        assert_eq!(resident.values["COUNT"], "1");
    }
}
#[test]
fn output_capacity_and_provider_error_do_not_undo_state_effects_or_mutate_buffers() {
    let f = Fixture::new();
    let o = f.owner(0);
    let m = Manager::new(1, 1).unwrap();
    let j = m.open(&o).unwrap();
    let b = m.bind(&o, &j, "APP/COUNTER", Counter::from_image).unwrap();
    let mut out = [165; 1];
    assert!(matches!(
        m.invoke(&o, &j, &b, &mut out, Counter::call),
        Err(Error::Capacity)
    ));
    assert_eq!(out, [165]);
    let mut out = [165; 128];
    assert!(matches!(
        m.invoke(&o, &j, &b, &mut out, |s| {
            s.call()?;
            Err("provider error after effect".into())
        }),
        Err(Error::Provider(_))
    ));
    assert_eq!(out, [165; 128]);
    assert_eq!(call(&m, &o, &j, &b), "3|9007199254740992.06");
}
#[test]
fn same_activation_reentry_is_busy_but_another_job_runs_without_a_global_call_lock() {
    let f = Fixture::new();
    let a = f.owner(0);
    let b = f.owner(1);
    let m = Manager::new(2, 1).unwrap();
    let ja = m.open(&a).unwrap();
    let jb = m.open(&b).unwrap();
    let aa = m.bind(&a, &ja, "APP/COUNTER", Counter::from_image).unwrap();
    let bb = m.bind(&b, &jb, "APP/COUNTER", Counter::from_image).unwrap();
    let mut out = [0; 128];
    m.invoke(&a, &ja, &aa, &mut out, |s| {
        let mut nested = [165; 128];
        assert!(matches!(
            m.invoke(&a, &ja, &aa, &mut nested, |_| panic!()),
            Err(Error::Busy)
        ));
        assert_eq!(nested, [165; 128]);
        assert_eq!(call(&m, &b, &jb, &bb), "1|9007199254740992.04");
        s.call()
    })
    .unwrap();
    assert_eq!(call(&m, &a, &ja, &aa), "2|9007199254740992.05");
}
#[test]
fn draining_busy_job_blocks_new_work_and_suppresses_active_copy_out_then_closes_once() {
    let f = Fixture::new();
    let o = f.owner(0);
    let m = Manager::new(1, 1).unwrap();
    let j = m.open(&o).unwrap();
    let b = m.bind(&o, &j, "APP/COUNTER", Counter::from_image).unwrap();
    let mut out = [165; 128];
    let result = m.invoke(&o, &j, &b, &mut out, |s| {
        let answer = s.call();
        assert!(matches!(m.close(&o, &j), Err(Error::Busy)));
        assert!(matches!(m.open(&o), Err(Error::Closing)));
        answer
    });
    assert!(matches!(result, Err(Error::Closing)));
    assert_eq!(out, [165; 128]);
    let states = m.close(&o, &j).unwrap();
    assert_eq!(states.len(), 1);
    assert_eq!(states[0].values["COUNT"], "1");
    assert!(matches!(m.close(&o, &j), Err(Error::Closed)));
    assert!(matches!(
        m.invoke(&o, &j, &b, &mut out, Counter::call),
        Err(Error::Closed)
    ));
    let fresh = m.open(&o).unwrap();
    let bound = m
        .bind(&o, &fresh, "APP/COUNTER", Counter::from_image)
        .unwrap();
    assert_eq!(call(&m, &o, &fresh, &bound), "1|9007199254740992.04");
    assert!(matches!(
        m.invoke(&o, &fresh, &b, &mut out, Counter::call),
        Err(Error::Closed) | Err(Error::OwnerChanged)
    ));
}
#[test]
fn reclaim_while_busy_drains_only_that_instance_and_allows_explicit_fresh_binding() {
    let f = Fixture::new();
    let o = f.owner(0);
    let m = Manager::new(1, 1).unwrap();
    let j = m.open(&o).unwrap();
    let b = m.bind(&o, &j, "APP/COUNTER", Counter::from_image).unwrap();
    let mut out = [165; 128];
    assert!(matches!(
        m.invoke(&o, &j, &b, &mut out, |s| {
            let answer = s.call();
            assert!(matches!(m.reclaim(&o, &j, b.version()), Err(Error::Busy)));
            answer
        }),
        Err(Error::Closing)
    ));
    assert_eq!(out, [165; 128]);
    assert_eq!(
        m.reclaim(&o, &j, b.version()).unwrap().unwrap().values["COUNT"],
        "1"
    );
    let next = m.bind(&o, &j, "APP/COUNTER", Counter::from_image).unwrap();
    assert_eq!(call(&m, &o, &j, &next), "1|9007199254740992.04");
    assert!(matches!(
        m.invoke(&o, &j, &b, &mut out, Counter::call),
        Err(Error::Closed)
    ));
}
#[test]
fn foreign_job_owner_or_registry_cannot_use_handles_and_stale_nss_is_not_adopted() {
    let f = Fixture::new();
    let a = f.owner(0);
    let b = f.owner(1);
    let m = Manager::new(2, 1).unwrap();
    let ja = m.open(&a).unwrap();
    let jb = m.open(&b).unwrap();
    let aa = m.bind(&a, &ja, "APP/COUNTER", Counter::from_image).unwrap();
    let mut out = [165; 128];
    assert!(matches!(
        m.invoke(&b, &ja, &aa, &mut out, Counter::call),
        Err(Error::OwnerChanged)
    ));
    assert!(matches!(
        m.invoke(&b, &jb, &aa, &mut out, Counter::call),
        Err(Error::OwnerChanged)
    ));
    let other = Manager::<Counter>::new(1, 1).unwrap();
    assert!(matches!(
        other.bind(&a, &ja, "APP/COUNTER", Counter::from_image),
        Err(Error::Closed)
    ));
    let mut changed = a.clone();
    changed.identity.group_ids.push(u32::MAX);
    assert!(matches!(m.open(&changed), Err(Error::OwnerChanged)));
    assert!(matches!(
        m.invoke(&changed, &ja, &aa, &mut out, Counter::call),
        Err(Error::OwnerChanged)
    ));
    assert_eq!(out, [165; 128]);
}
#[test]
fn bounded_capacity_and_failed_constructor_never_reset_or_retry_implicitly() {
    let f = Fixture::new();
    let a = f.owner(0);
    let b = f.owner(1);
    assert!(Manager::<Counter>::new(0, 1).is_err());
    let m = Manager::<Counter>::new(1, 1).unwrap();
    let j = m.open(&a).unwrap();
    assert!(matches!(m.open(&b), Err(Error::Capacity)));
    let starts = Cell::new(0);
    assert!(matches!(
        m.bind(&a, &j, "APP/COUNTER", |_| {
            starts.set(starts.get() + 1);
            Err("construction failed".into())
        }),
        Err(Error::Provider(_))
    ));
    assert!(matches!(
        m.bind(&a, &j, "APP/COUNTER", |_| {
            starts.set(starts.get() + 1);
            Err("must not retry".into())
        }),
        Err(Error::Unavailable)
    ));
    assert_eq!(starts.get(), 1);
    let version = m.versions(&a, &j).unwrap().pop().unwrap();
    assert!(m.reclaim(&a, &j, &version).unwrap().is_none());
    let aa = m.bind(&a, &j, "APP/COUNTER", Counter::from_image).unwrap();
    assert_eq!(call(&m, &a, &j, &aa), "1|9007199254740992.04");
    fs::write(
        f.root.path().join("APP/COUNTER"),
        SOURCE.replace("Count+=1", "Count+=2"),
    )
    .unwrap();
    assert!(matches!(
        m.bind(&a, &j, "APP/COUNTER", Counter::from_image),
        Err(Error::Capacity)
    ));
}
#[test]
fn closure_is_explicit_and_possible_after_object_revocation_without_running_provider_cleanup() {
    struct StateWithDrop(Arc<AtomicUsize>);
    impl Drop for StateWithDrop {
        fn drop(&mut self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }
    let f = Fixture::new();
    let o = f.owner(0);
    let m = Manager::new(1, 1).unwrap();
    let j = m.open(&o).unwrap();
    let drops = Arc::new(AtomicUsize::new(0));
    let b = m
        .bind(&o, &j, "APP/COUNTER", |_| Ok(StateWithDrop(drops.clone())))
        .unwrap();
    drop(b);
    assert_eq!(drops.load(Ordering::SeqCst), 0);
    f.rights("APP/COUNTER", L400Authority::Exclude);
    let state = m.close(&o, &j).unwrap();
    assert_eq!(state.len(), 1);
    assert_eq!(drops.load(Ordering::SeqCst), 0);
    drop(state);
    assert_eq!(drops.load(Ordering::SeqCst), 1);
}
#[test]
fn actual_thread_contention_has_no_parallel_provider_entry_or_partial_close() {
    use std::sync::mpsc;
    use std::time::Duration;
    let f = Fixture::new();
    let o = f.owner(0);
    let m = Manager::new(1, 1).unwrap();
    let j = m.open(&o).unwrap();
    let b = m.bind(&o, &j, "APP/COUNTER", Counter::from_image).unwrap();
    let (start_tx, start_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    std::thread::scope(|scope| {
        let (manager, owner, job, binding) = (&m, &o, &j, &b);
        let worker = scope.spawn(move || {
            let mut out = [165; 128];
            let result = manager.invoke(owner, job, binding, &mut out, |s| {
                let answer = s.call();
                start_tx.send(()).unwrap();
                release_rx.recv_timeout(Duration::from_secs(5)).unwrap();
                answer
            });
            assert!(matches!(result, Err(Error::Closing)));
            assert_eq!(out, [165; 128]);
        });
        start_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let mut out = [165; 128];
        assert!(matches!(
            m.invoke(&o, &j, &b, &mut out, |_| panic!(
                "concurrent provider entry"
            )),
            Err(Error::Busy)
        ));
        assert!(matches!(m.close(&o, &j), Err(Error::Busy)));
        release_tx.send(()).unwrap();
        worker.join().unwrap();
    });
    let states = m.close(&o, &j).unwrap();
    assert_eq!(states.len(), 1);
    assert_eq!(states[0].values["COUNT"], "1");
}

#[test]
fn construction_is_owned_once_and_job_close_during_it_drains_without_reconstruction() {
    let f = Fixture::new();
    let o = f.owner(0);
    let m = Manager::<Counter>::new(1, 1).unwrap();
    let j = m.open(&o).unwrap();
    let starts = Cell::new(0);
    let result = m.bind(&o, &j, "APP/COUNTER", |i| {
        starts.set(starts.get() + 1);
        assert!(matches!(
            m.bind(&o, &j, "APP/COUNTER", |_| panic!("parallel constructor")),
            Err(Error::Busy)
        ));
        assert!(matches!(m.close(&o, &j), Err(Error::Busy)));
        Counter::from_image(i)
    });
    assert!(matches!(result, Err(Error::Closing)));
    assert_eq!(starts.get(), 1);
    let residents = m.close(&o, &j).unwrap();
    assert_eq!(residents.len(), 1);
    assert!(residents[0].values.is_empty());
}

#[test]
fn multi_instance_close_keeps_every_state_if_a_later_slot_is_busy() {
    let f = Fixture::new();
    let o = f.owner(0);
    let second = f.root.path().join("APP/SECOND");
    fs::write(&second, SOURCE).unwrap();
    crate::context::with_context(&f.sessions[0].context, || {
        crate::catalog_object(&second, "*SRVPGM", Some("SRVPGM"), None).unwrap()
    });
    let m = Manager::new(1, 2).unwrap();
    let j = m.open(&o).unwrap();
    let first = m.bind(&o, &j, "APP/COUNTER", Counter::from_image).unwrap();
    let last = m.bind(&o, &j, "APP/SECOND", Counter::from_image).unwrap();
    assert_eq!(call(&m, &o, &j, &first), "1|9007199254740992.04");
    let mut out = [165; 128];
    assert!(matches!(
        m.invoke(&o, &j, &last, &mut out, |s| {
            let result = s.call();
            assert!(matches!(m.close(&o, &j), Err(Error::Busy)));
            result
        }),
        Err(Error::Closing)
    ));
    assert_eq!(out, [165; 128]);
    let states = m.close(&o, &j).unwrap();
    assert_eq!(states.len(), 2);
    assert!(states.iter().all(|s| s.values["COUNT"] == "1"));
}

#[test]
fn unauthorized_or_aliased_carrier_never_enters_the_factory() {
    for mode in 0..4 {
        let f = Fixture::new();
        let o = f.owner(0);
        let m = Manager::<Counter>::new(1, 1).unwrap();
        let j = m.open(&o).unwrap();
        let path = f.root.path().join("APP/COUNTER");
        match mode {
            0 => f.rights("APP/COUNTER", L400Authority::Exclude),
            1 => f.rights("APP", L400Authority::Exclude),
            2 => fs::hard_link(&path, f.root.path().join("APP/ALIAS")).unwrap(),
            _ => {
                fs::rename(&path, f.root.path().join("APP/ORIGINAL")).unwrap();
                std::os::unix::fs::symlink("ORIGINAL", &path).unwrap();
            }
        }
        assert!(
            m.bind(&o, &j, "APP/COUNTER", |_| panic!(
                "invalid/denied image reached provider"
            ))
            .is_err()
        );
        assert!(m.versions(&o, &j).unwrap().is_empty());
        assert!(m.close(&o, &j).unwrap().is_empty());
    }
}

#[test]
fn unsupported_names_and_oversized_output_are_rejected_before_provider_work() {
    let f = Fixture::new();
    let o = f.owner(0);
    let m = Manager::<Counter>::new(1, 1).unwrap();
    let j = m.open(&o).unwrap();
    for name in [
        "COUNTER",
        "*LIBL/COUNTER",
        "QTEMP/COUNTER",
        "APP/../COUNTER",
    ] {
        assert!(matches!(
            m.bind(&o, &j, name, |_| panic!()),
            Err(Error::Invalid(_))
        ));
    }
    let b = m.bind(&o, &j, "APP/COUNTER", Counter::from_image).unwrap();
    let mut oversized = vec![165; MAX_COPY_OUT + 1];
    assert!(matches!(
        m.invoke(&o, &j, &b, &mut oversized, |_| panic!()),
        Err(Error::Capacity)
    ));
    assert!(oversized.iter().all(|b| *b == 165));
    assert_eq!(call(&m, &o, &j, &b), "1|9007199254740992.04");
}

#[test]
fn observed_replacement_cannot_revive_old_handle_after_exact_byte_rollback() {
    let f = Fixture::new();
    let o = f.owner(0);
    let m = Manager::new(1, 2).unwrap();
    let j = m.open(&o).unwrap();
    let b = m.bind(&o, &j, "APP/COUNTER", Counter::from_image).unwrap();
    assert_eq!(call(&m, &o, &j, &b), "1|9007199254740992.04");
    let path = f.root.path().join("APP/COUNTER");
    fs::write(&path, SOURCE.replace("Count+=1", "Count+=2")).unwrap();
    let mut out = [165; 128];
    assert!(matches!(
        m.invoke(&o, &j, &b, &mut out, Counter::call),
        Err(Error::VersionChanged)
    ));
    fs::write(&path, SOURCE).unwrap();
    assert!(matches!(
        m.invoke(&o, &j, &b, &mut out, Counter::call),
        Err(Error::Closing)
    ));
    assert!(matches!(
        m.bind(&o, &j, "APP/COUNTER", Counter::from_image),
        Err(Error::Closing)
    ));
    assert_eq!(out, [165; 128]);
    assert_eq!(
        m.reclaim(&o, &j, b.version()).unwrap().unwrap().values["COUNT"],
        "1"
    );
    let fresh = m.bind(&o, &j, "APP/COUNTER", Counter::from_image).unwrap();
    assert_eq!(call(&m, &o, &j, &fresh), "1|9007199254740992.04");
}

#[test]
fn final_revocation_also_withholds_provider_error_detail_without_reverting_state() {
    let f = Fixture::new();
    let o = f.owner(0);
    let m = Manager::new(1, 1).unwrap();
    let j = m.open(&o).unwrap();
    let b = m.bind(&o, &j, "APP/COUNTER", Counter::from_image).unwrap();
    let mut out = [165; 128];
    let result = m.invoke(&o, &j, &b, &mut out, |s| {
        s.call()?;
        f.rights("APP/COUNTER", L400Authority::Exclude);
        Err("private provider detail".into())
    });
    assert!(matches!(result, Err(Error::Denied)));
    assert_eq!(out, [165; 128]);
    f.rights("APP/COUNTER", L400Authority::Use);
    assert_eq!(call(&m, &o, &j, &b), "2|9007199254740992.05");
}

#[test]
fn constructor_revocation_withholds_handle_or_diagnostic_and_retains_completed_state() {
    for succeeds in [false, true] {
        let f = Fixture::new();
        let o = f.owner(0);
        let m = Manager::<Counter>::new(1, 1).unwrap();
        let j = m.open(&o).unwrap();
        let result = m.bind(&o, &j, "APP/COUNTER", |i| {
            let mut s = Counter::from_image(i)?;
            s.call()?;
            f.rights("APP/COUNTER", L400Authority::Exclude);
            if succeeds {
                Ok(s)
            } else {
                Err("private constructor detail".into())
            }
        });
        assert!(matches!(result, Err(Error::Denied)));
        let versions = m.versions(&o, &j).unwrap();
        assert_eq!(versions.len(), 1);
        f.rights("APP/COUNTER", L400Authority::Use);
        if succeeds {
            let b = m
                .bind(&o, &j, "APP/COUNTER", |_| panic!("constructor replay"))
                .unwrap();
            assert_eq!(call(&m, &o, &j, &b), "2|9007199254740992.05");
        } else {
            assert!(matches!(
                m.bind(&o, &j, "APP/COUNTER", |_| panic!(
                    "failed constructor replay"
                )),
                Err(Error::Unavailable)
            ));
            assert!(m.reclaim(&o, &j, &versions[0]).unwrap().is_none());
            let b = m.bind(&o, &j, "APP/COUNTER", Counter::from_image).unwrap();
            assert_eq!(call(&m, &o, &j, &b), "1|9007199254740992.04");
        }
    }
}
