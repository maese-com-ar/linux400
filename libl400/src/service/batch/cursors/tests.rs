use super::*;
use crate::scheduler::{
    JobContext, JobResult,
    calendar::{Admission, Cadence, CapturedZone, Fold, MissedPolicy},
    cursors::Template,
};
use crate::service::{PROTOCOL_VERSION, Request};

#[test]
fn revoked_original_lifetime_refuses_cursor_scan_even_when_empty() {
    let outer = tempfile::tempdir().unwrap();
    let root = outer.path().join("root");
    crate::service::private_directory(&root).unwrap();
    let service = crate::service::Service::bind(&root, &outer.path().join("s")).unwrap();
    let lease = service.lifetime_owner.lease().unwrap();
    let manager = service.batch.clone();
    drop(service);
    let before = std::fs::read(root.join(".scheduler/state.json")).unwrap();
    let result =
        manager.materialize_cursors(&RwLock::new(()), None, &AtomicBool::new(false), &lease);
    assert!(result.unwrap_err().to_string().contains("owner closed"));
    assert_eq!(
        std::fs::read(root.join(".scheduler/state.json")).unwrap(),
        before
    );
}
// A parallel fork-based executor test can momentarily inherit another test's
// flock before exec closes CLOEXEC descriptors. Reopen assertions must observe
// their own process lifetime, not unrelated worker forks in the test harness.
fn isolated_reopen_test(name: &str) -> bool {
    const CHILD: &str = "L400_CURSOR_REOPEN_TEST_CHILD";
    if std::env::var(CHILD).as_deref() == Ok(name) {
        return false;
    }
    let full = format!("service::batch::cursors::tests::{name}");
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &full, "--test-threads=1"])
        .env(CHILD, name)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.contains("1 passed; 0 failed"),
        "{stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    true
}
fn request(cmd: &str, args: &str) -> Request {
    Request {
        version: PROTOCOL_VERSION,
        command: cmd.into(),
        arguments: crate::cl::tokenize(args).unwrap(),
        structured: true,
    }
}
fn admit(m: &Manager, s: &Session) -> u64 {
    let c = &s.context;
    m.store
        .lock()
        .unwrap()
        .submit_cursor(Template {
            admission: Admission {
                name: "CURSOR".into(),
                queue: "QBATCH".into(),
                command: "CALL PGM(QGPL/TRUE)".into(),
                context: JobContext {
                    uid: s.peer.uid,
                    gid: s.peer.gid,
                    supplementary_gids: c.identity.group_ids.clone(),
                    profile: c.identity.profile.clone(),
                    current_library: "QGPL".into(),
                    library_list: vec!["QGPL".into()],
                },
                priority: 50,
                policy: None,
                host_execution_seconds: crate::scheduler::execution::DEFAULT_SECONDS,
            },
            start_local: "2030-01-01T00:00:00".into(),
            zone: CapturedZone::from_bytes(
                "Etc/UTC",
                include_bytes!("../../../../tests/fixtures/timezone/utc.tzif"),
            )
            .unwrap(),
            cadence: Cadence::Daily,
            fold: Fold::Reject,
            grace: 10,
            missed: MissedPolicy::RunOnce,
            window: 1,
        })
        .unwrap()
}
fn complete(m: &Manager, id: u64) {
    let mut s = m.store.lock().unwrap();
    let due = s.snapshot().unwrap().jobs[&id]
        .occurrence
        .as_ref()
        .unwrap()
        .due_utc;
    assert_eq!(s.claim_next_at(due).unwrap().unwrap().number, id);
    s.finish(id, JobResult::LaunchError("synthetic".into()))
        .unwrap();
}
fn tick(m: &Manager) {
    m.materialize_cursors(
        &RwLock::new(()),
        None,
        &AtomicBool::new(false),
        &crate::service::lifetime::fixture_lease(&m.root).unwrap(),
    )
    .unwrap();
}
#[test]
fn full_window_idle_reopen_and_concurrent_ticks_never_replay() {
    if isolated_reopen_test("full_window_idle_reopen_and_concurrent_ticks_never_replay") {
        return;
    }
    let (r, m, s) = super::super::tests::fixture();
    let id = admit(&m, &s);
    let token = m.store.lock().unwrap().review_cursor(id).unwrap().token;
    tick(&m);
    assert_eq!(
        m.store.lock().unwrap().review_cursor(id).unwrap().token,
        token
    );
    complete(&m, id);
    let handles: Vec<_> = (0..4)
        .map(|_| {
            let m = m.clone();
            std::thread::spawn(move || tick(&m))
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
    assert_eq!(m.store.lock().unwrap().snapshot().unwrap().jobs.len(), 2);
    drop(s);
    drop(m);
    let m = Manager::open(r.path()).unwrap();
    tick(&m);
    let store = m.store.lock().unwrap();
    assert_eq!(store.snapshot().unwrap().jobs.len(), 2);
    assert_eq!(store.snapshot().unwrap().cursors[&id].next_ordinal, 3);
}
#[test]
fn current_original_all_revocation_on_either_target_stops_then_restores_generation() {
    for target in ["QSYS/QBATCH", "QSYS/QBATCHSBS"] {
        let (r, m, _s) = super::super::tests::fixture();
        for path in ["QSYS", "QGPL", "QGPL/TRUE", "QSYS/QBATCH", "QSYS/QBATCHSBS"] {
            crate::auth::set_object_authorities(
                &r.path().join(path),
                &[("*PUBLIC".into(), L400Authority::All)].into(),
            )
            .unwrap();
        }
        let s = Session::create(
            r.path(),
            PeerCredentials {
                pid: std::process::id() as i32,
                uid: 65534,
                gid: 65534,
            },
            None,
        )
        .unwrap();
        let id = admit(&m, &s);
        complete(&m, id);
        crate::auth::set_object_authorities(
            &r.path().join(target),
            &[("*PUBLIC".into(), L400Authority::Use)].into(),
        )
        .unwrap();
        let before = std::fs::read(r.path().join(".scheduler/state.json")).unwrap();
        tick(&m);
        assert_eq!(
            std::fs::read(r.path().join(".scheduler/state.json")).unwrap(),
            before
        );
        assert!(
            m.command(&s, &request("L400DSPCUR", &format!("CURSOR({id})")))
                .is_err()
        );
        crate::auth::set_object_authorities(
            &r.path().join(target),
            &[("*PUBLIC".into(), L400Authority::All)].into(),
        )
        .unwrap();
        tick(&m);
        let store = m.store.lock().unwrap();
        assert_eq!(store.snapshot().unwrap().cursors[&id].next_ordinal, 3);
        assert_eq!(store.snapshot().unwrap().jobs.len(), 2);
    }
}
#[test]
fn replaced_binding_stale_nss_stop_and_catalog_contention_never_advance_position() {
    let (r, m, s) = super::super::tests::fixture();
    let id = admit(&m, &s);
    complete(&m, id);
    let path = r.path().join("QSYS/QBATCH");
    let attr = crate::object::L400_ID_ATTR;
    let old = xattr::get(&path, attr).unwrap().unwrap();
    let before = std::fs::read(r.path().join(".scheduler/state.json")).unwrap();
    xattr::set(&path, attr, b"replacement").unwrap();
    tick(&m);
    assert_eq!(
        std::fs::read(r.path().join(".scheduler/state.json")).unwrap(),
        before
    );
    xattr::set(&path, attr, &old).unwrap();
    let catalog = RwLock::new(());
    let writer = catalog.write().unwrap();
    m.materialize_cursors(
        &catalog,
        None,
        &AtomicBool::new(false),
        &crate::service::lifetime::fixture_lease(&m.root).unwrap(),
    )
    .unwrap();
    drop(writer);
    m.materialize_cursors(
        &catalog,
        None,
        &AtomicBool::new(true),
        &crate::service::lifetime::fixture_lease(&m.root).unwrap(),
    )
    .unwrap();
    assert_eq!(
        std::fs::read(r.path().join(".scheduler/state.json")).unwrap(),
        before
    );
    let mut stale = Session::create(r.path(), s.peer, None).unwrap();
    stale.context.identity.profile = "STALE".into();
    assert!(
        m.command(&stale, &request("L400DSPCUR", &format!("CURSOR({id})")))
            .is_err()
    );
    tick(&m);
    assert_eq!(m.store.lock().unwrap().snapshot().unwrap().jobs.len(), 2);
}
#[test]
fn reviewed_controls_require_confirmation_and_revalidate_after_hold_and_restart() {
    if isolated_reopen_test(
        "reviewed_controls_require_confirmation_and_revalidate_after_hold_and_restart",
    ) {
        return;
    }
    let (r, m, s) = super::super::tests::fixture();
    let id = admit(&m, &s);
    let token = m.store.lock().unwrap().review_cursor(id).unwrap().token;
    let args = format!("CURSOR({id}) ACTION(*HOLD) REVIEW({token}) CONFIRM(*YES)");
    for bad in [
        args.replace("*YES", "*NO"),
        args.replace(&token, "stale"),
        format!("{args} USER(ROOT)"),
    ] {
        assert!(m.command(&s, &request("L400CTLCUR", &bad)).is_err());
    }
    m.command(&s, &request("L400CTLCUR", &args)).unwrap();
    tick(&m);
    drop(s);
    drop(m);
    let m = Manager::open(r.path()).unwrap();
    tick(&m);
    let s = Session::create(
        r.path(),
        PeerCredentials {
            pid: std::process::id() as i32,
            uid: unsafe { libc::geteuid() },
            gid: unsafe { libc::getegid() },
        },
        None,
    )
    .unwrap();
    let token = m.store.lock().unwrap().review_cursor(id).unwrap().token;
    m.command(
        &s,
        &request(
            "L400CTLCUR",
            &format!("CURSOR({id}) ACTION(*CANCEL) REVIEW({token}) CONFIRM(*YES)"),
        ),
    )
    .unwrap();
    tick(&m);
    assert_eq!(m.store.lock().unwrap().snapshot().unwrap().jobs.len(), 1);
}
#[test]
fn cursor_admission_requires_explicit_window_and_forbids_window_for_finite_series() {
    for args in [
        "COUNT(*UNBOUNDED)",
        "REPEAT(*DAILY) COUNT(*UNBOUNDED) AT(2030-01-01T00:00:00) TIMEZONE(Etc/UTC) MISSED(*RUNONCE) GRACE(0)",
        "REPEAT(*DAILY) COUNT(*UNBOUNDED) WINDOW(33) AT(2030-01-01T00:00:00) TIMEZONE(Etc/UTC) MISSED(*RUNONCE) GRACE(0)",
        "REPEAT(*DAILY) COUNT(3) WINDOW(2) AT(2030-01-01T00:00:00) TIMEZONE(Etc/UTC) MISSED(*RUNONCE) GRACE(0)",
    ] {
        assert!(super::super::calendar::plan(&crate::cl::parse_fields(args).unwrap()).is_err());
    }
}
#[test]
fn recovered_uncertain_attempt_requires_authenticated_ack_before_next_ordinal() {
    if isolated_reopen_test(
        "recovered_uncertain_attempt_requires_authenticated_ack_before_next_ordinal",
    ) {
        return;
    }
    let (r, m, s) = super::super::tests::fixture();
    let id = admit(&m, &s);
    {
        let mut store = m.store.lock().unwrap();
        let due = store.snapshot().unwrap().jobs[&id]
            .occurrence
            .as_ref()
            .unwrap()
            .due_utc;
        store.claim_next_at(due).unwrap();
    }
    drop(s);
    drop(m);
    let m = Manager::open(r.path()).unwrap();
    tick(&m);
    assert_eq!(m.store.lock().unwrap().snapshot().unwrap().jobs.len(), 1);
    let s = Session::create(
        r.path(),
        PeerCredentials {
            pid: std::process::id() as i32,
            uid: unsafe { libc::geteuid() },
            gid: unsafe { libc::getegid() },
        },
        None,
    )
    .unwrap();
    m.command(&s, &request("RCVJOB", &format!("JOB({id}) CONFIRM(*YES)")))
        .unwrap();
    tick(&m);
    let store = m.store.lock().unwrap();
    assert_eq!(store.snapshot().unwrap().jobs.len(), 2);
    assert_eq!(
        store.snapshot().unwrap().jobs[&id].result,
        Some(JobResult::InterruptedAcknowledged)
    );
    assert_eq!(
        store.snapshot().unwrap().jobs[&2]
            .cursor
            .as_ref()
            .unwrap()
            .ordinal,
        2
    );
}
#[test]
fn rotation_bounds_each_tick_and_eventually_checks_every_cursor() {
    let (_r, m, s) = super::super::tests::fixture();
    for _ in 0..6 {
        let id = admit(&m, &s);
        complete(&m, id);
    }
    tick(&m);
    assert_eq!(m.store.lock().unwrap().snapshot().unwrap().jobs.len(), 10);
    tick(&m);
    let store = m.store.lock().unwrap();
    assert_eq!(store.snapshot().unwrap().jobs.len(), 12);
    assert!(
        store
            .snapshot()
            .unwrap()
            .cursors
            .values()
            .all(|c| c.next_ordinal == 3)
    );
}
#[test]
fn captured_identity_drift_denies_generation_without_host_account_changes() {
    let (r, m, s) = super::super::tests::fixture();
    let id = admit(&m, &s);
    let mut template = m
        .store
        .lock()
        .unwrap()
        .review_cursor(id)
        .unwrap()
        .cursor
        .template;
    let token = m.store.lock().unwrap().review_cursor(id).unwrap().token;
    m.store
        .lock()
        .unwrap()
        .control_cursor(id, &token, Action::Cancel)
        .unwrap();
    template.admission.context.profile = "STALE".into();
    let bad = m.store.lock().unwrap().submit_cursor(template).unwrap();
    complete(&m, bad);
    let before = std::fs::read(r.path().join(".scheduler/state.json")).unwrap();
    tick(&m);
    assert_eq!(
        std::fs::read(r.path().join(".scheduler/state.json")).unwrap(),
        before
    );
}

#[test]
fn idle_cursors_do_not_touch_catalog_even_when_it_is_poisoned() {
    let (_r, m, s) = super::super::tests::fixture();
    let catalog = RwLock::new(());
    let _ = std::panic::catch_unwind(|| {
        let _write = catalog.write().unwrap();
        panic!("synthetic poison");
    });
    m.materialize_cursors(
        &catalog,
        None,
        &AtomicBool::new(false),
        &crate::service::lifetime::fixture_lease(&m.root).unwrap(),
    )
    .unwrap();
    admit(&m, &s);
    m.materialize_cursors(
        &catalog,
        None,
        &AtomicBool::new(false),
        &crate::service::lifetime::fixture_lease(&m.root).unwrap(),
    )
    .unwrap();
}
