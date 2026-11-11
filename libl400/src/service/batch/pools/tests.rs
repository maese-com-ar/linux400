//! In-process service hooks, compiled admission image never executed. Executor
//! receipts below are synthetic records, never a claim about a real PID/process.
use super::*;
use crate::scheduler::pools::PoolManager;

fn fixture() -> (tempfile::TempDir, Arc<Manager>, Session) {
    let root = tempfile::tempdir().unwrap();
    crate::bootstrap_l400_root(root.path()).unwrap();
    super::super::super::private_directory(&root.path().join(".jobs")).unwrap();
    // Fresh idle namespace fixture: satisfy the existing read-only pending
    // query without invoking filesystem recovery or deleting any records.
    super::super::super::private_directory(&root.path().join(".catalog-pending")).unwrap();
    let source = root.path().join("probe.c");
    std::fs::write(&source, "int main(void) { return 0; }\n").unwrap();
    let image = root.path().join("QGPL/PROBE");
    let build = std::process::Command::new("cc")
        .arg(&source)
        .arg("-o")
        .arg(&image)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    crate::catalog_object(
        &image,
        "*PGM",
        Some("C"),
        Some("synthetic admission image, never run"),
    )
    .unwrap();
    crate::storage::write_toolchain_manifest(&image, "c400c", env!("CARGO_PKG_VERSION"), None)
        .unwrap();
    let manager = Manager::open(root.path()).unwrap();
    let session = Session::create(
        root.path(),
        PeerCredentials {
            pid: std::process::id() as i32,
            uid: unsafe { libc::geteuid() },
            gid: unsafe { libc::getegid() },
        },
        None,
    )
    .unwrap();
    (root, manager, session)
}
fn configure(manager: &Manager, route: bool) {
    let mut store = locked(&manager.store).unwrap();
    let binding = store.snapshot().unwrap().catalog_queues["QBATCH"].clone();
    let mut backend = FileBackend::open(&manager.root.join(".scheduler/pools")).unwrap();
    {
        let mut pools = PoolManager::new(&mut *store, &mut backend).unwrap();
        let policy =
            crate::cgroup::pools::PoolPolicy::try_from(&crate::cgroup::CgroupParams::default())
                .unwrap();
        let root = pools.create_pool("SYSTEM", None, policy.clone()).unwrap();
        let leaf = pools.create_pool("BATCH", Some(&root), policy).unwrap();
        if route {
            pools.route_queue(&binding, &leaf).unwrap();
        }
    }
    *locked(&manager.pools).unwrap() = Some(backend);
}
fn submit(manager: &Manager, session: &Session) -> io::Result<u64> {
    let request = Request {
        version: PROTOCOL_VERSION,
        command: "SBMJOB".into(),
        arguments: crate::cl::tokenize("CMD(CALL PGM(QGPL/PROBE)) JOB(POOLTEST)").unwrap(),
        structured: true,
    };
    let r = manager.command(session, &request)?;
    Ok(r.message
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap())
}
fn bytes(manager: &Manager) -> Vec<u8> {
    std::fs::read(manager.root.join(".scheduler/pools/state.json")).unwrap()
}
fn member_count(manager: &Manager) -> usize {
    locked(&manager.pools)
        .unwrap()
        .as_ref()
        .unwrap()
        .load()
        .unwrap()
        .memberships()
        .len()
}
fn claim(manager: &Manager, number: u64) {
    assert_eq!(
        locked(&manager.store)
            .unwrap()
            .claim_next_at(0)
            .unwrap()
            .unwrap()
            .number,
        number
    );
}
fn attach_fixture(manager: &Manager, session: &Session, number: u64) {
    let mut store = locked(&manager.store).unwrap();
    attach(manager, &mut store, session, number).unwrap();
}
fn reopen_pool_metadata(manager: &Manager) {
    locked(&manager.pools).unwrap().take();
    *locked(&manager.pools).unwrap() = open(&manager.root).unwrap();
}

#[test]
fn authenticated_submission_association_and_no_process_failure_persist_and_reopen_cleanly() {
    let (_root, manager, session) = fixture();
    configure(&manager, true);
    let number = submit(&manager, &session).unwrap();
    claim(&manager, number);
    attach_fixture(&manager, &session, number);
    assert_eq!(member_count(&manager), 1);
    let before = bytes(&manager);
    reopen_pool_metadata(&manager);
    assert_eq!(member_count(&manager), 1);
    assert_eq!(bytes(&manager), before);
    {
        let mut store = locked(&manager.store).unwrap();
        store
            .finish(
                number,
                JobResult::LaunchError("fixture: executor never invoked".into()),
            )
            .unwrap();
        let snapshot = store.snapshot().unwrap().clone();
        reap(&manager, &mut store, number, true, None).unwrap();
        assert_eq!(store.snapshot().unwrap(), &snapshot);
    }
    assert_eq!(member_count(&manager), 0);
    reopen_pool_metadata(&manager);
    assert_eq!(member_count(&manager), 0);
    assert!(locked(&manager.workers).unwrap().is_empty());
    assert!(locked(&manager.controls).unwrap().is_empty());
}
#[test]
fn synthetic_completed_executor_receipt_requires_empty_groups_and_matching_primary() {
    let (_root, manager, session) = fixture();
    configure(&manager, true);
    let number = submit(&manager, &session).unwrap();
    claim(&manager, number);
    attach_fixture(&manager, &session, number);
    let synthetic = ProcessIdentity {
        pid: 4_000_000_001,
        boot_id: "synthetic-fixture".into(),
        start_ticks: 1,
    };
    let mut store = locked(&manager.store).unwrap();
    store.mark_started(number, synthetic.clone()).unwrap();
    store.finish(number, JobResult::Exit(0)).unwrap();
    let before = bytes(&manager);
    assert!(reap(&manager, &mut store, number, false, Some(synthetic.pid)).is_err());
    assert_eq!(bytes(&manager), before);
    assert!(reap(&manager, &mut store, number, true, Some(4_000_000_002)).is_err());
    assert_eq!(bytes(&manager), before);
    reap(&manager, &mut store, number, true, Some(synthetic.pid)).unwrap();
    assert_eq!(member_count(&manager), 0);
    assert_eq!(
        store.snapshot().unwrap().jobs[&number].state,
        JobState::Completed
    );
    // No PID read/signal/wait or *PGM/worker execution. cc above is build tooling.
}
#[test]
fn forged_context_or_replaced_catalog_cannot_persist_an_authenticated_membership() {
    let (root, manager, mut session) = fixture();
    configure(&manager, true);
    let number = submit(&manager, &session).unwrap();
    claim(&manager, number);
    let before = bytes(&manager);
    let saved = std::fs::read(root.path().join(".scheduler/state.json")).unwrap();
    let identity = session.context.identity.clone();
    session.context.identity.profile = "FORGED".into();
    {
        let mut store = locked(&manager.store).unwrap();
        assert!(attach(&manager, &mut store, &session, number).is_err());
    }
    session.context.identity = identity;
    let path = root.path().join("QSYS/QBATCH");
    let id = xattr::get(&path, crate::object::L400_ID_ATTR)
        .unwrap()
        .unwrap();
    xattr::set(&path, crate::object::L400_ID_ATTR, b"replaced-fixture-id").unwrap();
    {
        let mut store = locked(&manager.store).unwrap();
        assert!(attach(&manager, &mut store, &session, number).is_err());
    }
    assert_eq!(bytes(&manager), before);
    assert_eq!(
        std::fs::read(root.path().join(".scheduler/state.json")).unwrap(),
        saved
    );
    xattr::set(&path, crate::object::L400_ID_ATTR, &id).unwrap();
}
#[test]
fn unrouted_admission_consumes_no_number_and_physical_gate_consumes_no_claim() {
    let (_root, manager, session) = fixture();
    configure(&manager, false);
    let before = locked(&manager.store).unwrap().snapshot().unwrap().clone();
    let config = bytes(&manager);
    assert!(submit(&manager, &session).is_err());
    assert_eq!(locked(&manager.store).unwrap().snapshot().unwrap(), &before);
    assert_eq!(bytes(&manager), config);
    {
        let mut store = locked(&manager.store).unwrap();
        let binding = store.snapshot().unwrap().catalog_queues["QBATCH"].clone();
        let mut backend = locked(&manager.pools).unwrap();
        let mut pools = PoolManager::new(&mut *store, backend.as_mut().unwrap()).unwrap();
        let leaf = pools.snapshot().unwrap().pools()["BATCH"].identity.clone();
        pools.route_queue(&binding, &leaf).unwrap();
    }
    let number = submit(&manager, &session).unwrap();
    assert_eq!(number, before.next_number);
    let saved = locked(&manager.store).unwrap().snapshot().unwrap().clone();
    let config = bytes(&manager);
    assert!(
        require_physical_backend(&manager)
            .unwrap_err()
            .to_string()
            .contains("no claim or launch")
    );
    assert_eq!(locked(&manager.store).unwrap().snapshot().unwrap(), &saved);
    assert_eq!(bytes(&manager), config);
    assert!(locked(&manager.workers).unwrap().is_empty());
}
#[test]
fn unconfigured_service_preserves_admission_and_creates_no_pool_store() {
    let (_root, manager, session) = fixture();
    let number = submit(&manager, &session).unwrap();
    assert_eq!(
        locked(&manager.store).unwrap().snapshot().unwrap().jobs[&number].state,
        JobState::Queued
    );
    assert!(!manager.root.join(".scheduler/pools").exists());
    require_physical_backend(&manager).unwrap();
}

#[test]
fn cursor_materialization_rechecks_pool_route_without_advancing_an_unrouted_template() {
    let (_root, manager, session) = fixture();
    configure(&manager, true);
    let request=Request {version:PROTOCOL_VERSION,command:"SBMJOB".into(),arguments:crate::cl::tokenize("CMD(CALL PGM(QGPL/PROBE)) JOB(POOLCUR) REPEAT(*DAILY) COUNT(*UNBOUNDED) WINDOW(1) AT(2030-01-01T00:00:00) TIMEZONE(Etc/UTC) MISSED(*RUNONCE) GRACE(0)").unwrap(),structured:true};
    manager.command(&session, &request).unwrap();
    // Initial submission fills WINDOW(1). Free that metadata slot explicitly;
    // otherwise the test would observe a full window rather than pool refusal.
    let cancelled = {
        let mut store = locked(&manager.store).unwrap();
        let number = *store.snapshot().unwrap().jobs.keys().next().unwrap();
        store.cancel_pending(number).unwrap();
        number
    };
    let (binding, leaf) = {
        let mut store = locked(&manager.store).unwrap();
        let mut backend = locked(&manager.pools).unwrap();
        let mut pools = PoolManager::new(&mut *store, backend.as_mut().unwrap()).unwrap();
        let route = pools.snapshot().unwrap().routes()["QBATCH"].clone();
        pools.unroute_queue(&route).unwrap();
        (route.binding, route.pool)
    };
    let before = locked(&manager.store).unwrap().snapshot().unwrap().clone();
    let config = bytes(&manager);
    manager
        .materialize_cursors(
            &RwLock::new(()),
            None,
            &AtomicBool::new(false),
            &crate::service::lifetime::fixture_lease(&manager.root).unwrap(),
        )
        .unwrap();
    assert_eq!(locked(&manager.store).unwrap().snapshot().unwrap(), &before);
    assert_eq!(bytes(&manager), config);
    {
        let mut store = locked(&manager.store).unwrap();
        let mut backend = locked(&manager.pools).unwrap();
        PoolManager::new(&mut *store, backend.as_mut().unwrap())
            .unwrap()
            .route_queue(&binding, &leaf)
            .unwrap();
    }
    manager
        .materialize_cursors(
            &RwLock::new(()),
            None,
            &AtomicBool::new(false),
            &crate::service::lifetime::fixture_lease(&manager.root).unwrap(),
        )
        .unwrap();
    let store = locked(&manager.store).unwrap();
    let after = store.snapshot().unwrap();
    assert_eq!(after.jobs.len(), before.jobs.len() + 1);
    assert_eq!(after.next_number, before.next_number + 1);
    assert!(after.jobs.values().all(|job| job.process.is_none()));
    assert_eq!(after.jobs[&cancelled].state, JobState::Cancelled);
    assert_eq!(after.jobs[&(after.next_number - 1)].state, JobState::Queued);
}

mod console;
