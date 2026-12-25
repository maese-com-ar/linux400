//! Real private file stores and authenticated commands, no worker execution.
use super::*;
fn run(manager: &Manager, session: &Session, arguments: &str) -> io::Result<Response> {
    manager.command(
        session,
        &Request {
            version: PROTOCOL_VERSION,
            command: "WRKPOOL".into(),
            arguments: crate::cl::tokenize(arguments).unwrap(),
            structured: true,
        },
    )
}
fn view(manager: &Manager, session: &Session) -> Response {
    run(manager, session, "").unwrap()
}
fn token(manager: &Manager, session: &Session) -> String {
    view(manager, session).tables[0].rows[0][0].clone().unwrap()
}
fn change(manager: &Manager, session: &Session, args: &str) -> io::Result<Response> {
    run(
        manager,
        session,
        &format!("{args} REVIEW({}) CONFIRM(*YES)", token(manager, session)),
    )
}
const POLICY: &str = "CPUUS(200000) MEMMB(256) HIGHMB(192) PIDS(128) CPUWGT(100) IOWGT(100)";
fn generation(manager: &Manager, session: &Session, name: &str) -> String {
    view(manager, session).tables[1]
        .rows
        .iter()
        .find(|r| r[0].as_deref() == Some(name))
        .unwrap()[1]
        .clone()
        .unwrap()
}
#[test]
fn console_creates_routes_resizes_removes_and_reopens_without_physical_activation() {
    let (root, manager, session) = fixture();
    let first = view(&manager, &session);
    assert!(first.tables[1].rows.is_empty());
    assert!(!root.path().join(".scheduler/pools").exists());
    let scheduler_bytes = fs::read(root.path().join(".scheduler/state.json")).unwrap();
    change(
        &manager,
        &session,
        &format!("ACTION(*CRT) POOL(SYSTEM) {POLICY}"),
    )
    .unwrap();
    let root_gen = generation(&manager, &session, "SYSTEM");
    change(
        &manager,
        &session,
        &format!("ACTION(*CRT) POOL(BATCH) PARENT(SYSTEM) PARGEN({root_gen}) {POLICY}"),
    )
    .unwrap();
    let leaf = generation(&manager, &session, "BATCH");
    let routed = change(
        &manager,
        &session,
        &format!("ACTION(*ROUTE) JOBQ(QBATCH) POOL(BATCH) GEN({leaf})"),
    )
    .unwrap();
    assert_eq!(routed.tables[2].rows[0][5].as_deref(), Some("ROUTED"));
    assert_eq!(
        routed.tables[1]
            .rows
            .iter()
            .find(|r| r[0].as_deref() == Some("SYSTEM"))
            .unwrap()[9]
            .as_deref(),
        Some("0")
    );
    assert!(require_physical_backend(&manager).is_err());
    let persisted = bytes(&manager);
    reopen_pool_metadata(&manager);
    assert_eq!(bytes(&manager), persisted);
    assert_eq!(
        serde_json::to_value(view(&manager, &session).tables).unwrap(),
        serde_json::to_value(routed.tables).unwrap()
    );
    change(&manager, &session, "ACTION(*UNROUTE) JOBQ(QBATCH)").unwrap();
    change(
        &manager,
        &session,
        &format!(
            "ACTION(*CHG) POOL(BATCH) GEN({leaf}) {}",
            POLICY.replace("MEMMB(256)", "MEMMB(200)")
        ),
    )
    .unwrap();
    change(
        &manager,
        &session,
        &format!("ACTION(*RMV) POOL(BATCH) GEN({leaf})"),
    )
    .unwrap();
    change(
        &manager,
        &session,
        &format!("ACTION(*RMV) POOL(SYSTEM) GEN({root_gen})"),
    )
    .unwrap();
    assert!(view(&manager, &session).tables[1].rows.is_empty());
    assert!(require_physical_backend(&manager).is_err()); // Empty config does not disable gate.
    assert_eq!(
        fs::read(root.path().join(".scheduler/state.json")).unwrap(),
        scheduler_bytes
    );
    assert!(locked(&manager.workers).unwrap().is_empty());
}
#[test]
fn console_rejects_bad_inputs_before_creating_metadata_and_rejects_implicit_defaults() {
    let (root, manager, session) = fixture();
    for args in [
        "ACTION(*UNKNOWN)",
        "ACTION(*DSP) JOB(1)",
        "ACTION(*CRT) POOL(../BAD)",
        "ACTION(*CRT) POOL(SYSTEM) PARGEN(1)",
        "ACTION(*RECONCILE) JOB(01)",
    ] {
        assert!(change(&manager, &session, args).is_err(), "{args}");
        assert!(!root.path().join(".scheduler/pools").exists());
    }
    for bad in [
        POLICY.replace("CPUUS(200000)", "CPUUS(0200000)"),
        POLICY.replace("MEMMB(256)", "MEMMB(18446744073709551615)"),
        POLICY.replace("CPUWGT(100)", "CPUWGT(0)"),
        POLICY.replace("HIGHMB(192)", "HIGHMB(300)"),
        POLICY.replace(" PIDS(128)", ""),
    ] {
        assert!(
            change(
                &manager,
                &session,
                &format!("ACTION(*CRT) POOL(SYSTEM) {bad}")
            )
            .is_err()
        );
        assert!(!root.path().join(".scheduler/pools").exists());
    }
    assert!(
        change(
            &manager,
            &session,
            &format!("ACTION(*CRT) POOL(LEAF) PARENT(MISSING) PARGEN(1) {POLICY}")
        )
        .is_err()
    );
    assert!(!root.path().join(".scheduler/pools").exists());
}
#[test]
fn either_store_change_confirmation_or_incarnation_invalidates_review_without_writes() {
    let (_root, manager, session) = fixture();
    configure(&manager, true);
    let initial = token(&manager, &session);
    let leaf = generation(&manager, &session, "BATCH");
    let before = bytes(&manager);
    for suffix in [
        format!("REVIEW({initial})"),
        format!("REVIEW({initial}) CONFIRM(*NO)"),
        "REVIEW(stale) CONFIRM(*YES)".into(),
    ] {
        assert!(
            run(
                &manager,
                &session,
                &format!("ACTION(*UNROUTE) JOBQ(QBATCH) {suffix}")
            )
            .is_err()
        );
        assert_eq!(bytes(&manager), before);
    }
    change(&manager, &session, "ACTION(*UNROUTE) JOBQ(QBATCH)").unwrap();
    let after = bytes(&manager);
    assert!(run(&manager,&session,&format!("ACTION(*ROUTE) JOBQ(QBATCH) POOL(BATCH) GEN({leaf}) REVIEW({initial}) CONFIRM(*YES)")).is_err());
    assert_eq!(bytes(&manager), after);
    let review = token(&manager, &session);
    {
        let mut store = locked(&manager.store).unwrap();
        let mut settings = store.snapshot().unwrap().queues["QBATCH"].clone();
        settings.held = true;
        store.configure_queue("QBATCH", settings).unwrap();
    }
    assert!(
        run(
            &manager,
            &session,
            &format!(
                "ACTION(*ROUTE) JOBQ(QBATCH) POOL(BATCH) GEN({leaf}) REVIEW({review}) CONFIRM(*YES)"
            )
        )
        .is_err()
    );
    assert_eq!(bytes(&manager), after);
    assert!(
        change(
            &manager,
            &session,
            &format!(
                "ACTION(*ROUTE) JOBQ(QBATCH) POOL(BATCH) GEN({})",
                leaf.parse::<u64>().unwrap() + 1
            )
        )
        .is_err()
    );
    assert_eq!(bytes(&manager), after);
}
#[test]
fn console_reconciles_only_matching_known_no_process_failure_and_leaves_scheduler_unchanged() {
    let (root, manager, session) = fixture();
    configure(&manager, true);
    let number = submit(&manager, &session).unwrap();
    claim(&manager, number);
    attach_fixture(&manager, &session, number);
    let pending = view(&manager, &session);
    assert_eq!(
        pending.tables[3].rows[0][3].as_deref(),
        Some("RETAIN_EXECUTOR_OR_UNCERTAINTY")
    );
    let before = bytes(&manager);
    assert!(
        change(
            &manager,
            &session,
            &format!("ACTION(*RECONCILE) JOB({number})")
        )
        .is_err()
    );
    assert_eq!(bytes(&manager), before);
    locked(&manager.store)
        .unwrap()
        .finish(
            number,
            JobResult::LaunchError("fixture; no executor".into()),
        )
        .unwrap();
    assert_eq!(
        view(&manager, &session).tables[3].rows[0][3].as_deref(),
        Some("RELEASABLE_NO_PROCESS_FAILURE")
    );
    let durable = fs::read(root.path().join(".scheduler/state.json")).unwrap();
    change(
        &manager,
        &session,
        &format!("ACTION(*RECONCILE) JOB({number})"),
    )
    .unwrap();
    assert_eq!(member_count(&manager), 0);
    reopen_pool_metadata(&manager);
    assert_eq!(member_count(&manager), 0);
    assert_eq!(
        fs::read(root.path().join(".scheduler/state.json")).unwrap(),
        durable
    );
    assert!(
        change(
            &manager,
            &session,
            &format!("ACTION(*RECONCILE) JOB({number})")
        )
        .is_err()
    );
}
#[test]
fn interrupted_or_process_bearing_records_are_retained_without_inference() {
    let (_root, manager, session) = fixture();
    configure(&manager, true);
    let number = submit(&manager, &session).unwrap();
    claim(&manager, number);
    attach_fixture(&manager, &session, number);
    let synthetic = ProcessIdentity {
        pid: 4_000_000_001,
        boot_id: "synthetic-only".into(),
        start_ticks: 1,
    };
    locked(&manager.store)
        .unwrap()
        .mark_started(number, synthetic)
        .unwrap();
    locked(&manager.store).unwrap().interrupt(number).unwrap();
    let before = bytes(&manager);
    assert!(
        change(
            &manager,
            &session,
            &format!("ACTION(*RECONCILE) JOB({number})")
        )
        .is_err()
    );
    assert_eq!(bytes(&manager), before);
    assert_eq!(
        view(&manager, &session).tables[3].rows[0][3].as_deref(),
        Some("RETAIN_EXECUTOR_OR_UNCERTAINTY")
    );
    assert!(locked(&manager.workers).unwrap().is_empty());
}
#[test]
fn current_authorities_catalog_pins_and_context_are_checked_before_display_or_changes() {
    let (root, manager, mut session) = fixture();
    configure(&manager, true);
    let before = bytes(&manager);
    session.context.identity.profile.push_str("STALE");
    assert!(run(&manager, &session, "").is_err());
    session.context.identity =
        crate::identity::account_identity(session.peer.uid, session.peer.gid).unwrap();
    session.context.root = root.path().join("WRONG");
    assert!(run(&manager, &session, "").is_err());
    session.context.root = root.path().into();
    // Replace only catalog identity in this fresh fixture, no user data or permissions.
    let path = root.path().join("QSYS/QBATCH");
    xattr::set(&path, crate::object::L400_ID_ATTR, b"stale-fixture").unwrap();
    assert!(run(&manager, &session, "").is_err());
    assert_eq!(bytes(&manager), before);
}

#[test]
fn joint_inspection_preserves_orphans_mismatches_and_unassociated_claims() {
    let (_root, manager, session) = fixture();
    configure(&manager, true);
    let number = submit(&manager, &session).unwrap();
    assert_eq!(
        view(&manager, &session).tables[3].rows[0][3].as_deref(),
        Some("PENDING")
    );
    claim(&manager, number);
    assert_eq!(
        view(&manager, &session).tables[3].rows[0][3].as_deref(),
        Some("RETAIN_UNASSOCIATED")
    );
    assert_eq!(member_count(&manager), 0); // Inspection never attaches a claim.
    attach_fixture(&manager, &session, number);
    let pools = locked(&manager.pools)
        .unwrap()
        .as_ref()
        .unwrap()
        .load()
        .unwrap();
    let member = &pools.memberships()[&number];
    let mut snapshot = locked(&manager.store).unwrap().snapshot().unwrap().clone();
    snapshot
        .jobs
        .get_mut(&number)
        .unwrap()
        .context
        .current_library = "OTHER".into();
    assert_eq!(
        crate::service::batch::pools::console::status(&snapshot, number, Some(member)),
        "RETAIN_IDENTITY_MISMATCH"
    );
    snapshot.jobs.remove(&number);
    assert_eq!(
        crate::service::batch::pools::console::status(&snapshot, number, Some(member)),
        "RETAIN_MISSING_JOB"
    );
    assert_eq!(member_count(&manager), 1);
}
#[test]
fn prompt_metadata_exposes_the_same_contract_without_claiming_physical_support() {
    let metadata = crate::cmd::command_metadata("WRKPOOL").unwrap();
    assert_eq!(metadata.linux400_level(), "L2");
    let names: Vec<_> = metadata.parameters.iter().map(|p| p.name).collect();
    assert_eq!(names, crate::service::batch::pools::console::PARAMETERS);
    assert_eq!(metadata.parameters[0].default, "*DSP");
    assert!(metadata.authority.contains("ALL"));
    assert!(metadata.text.contains("no physical backend"));
}
