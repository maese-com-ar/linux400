//! Actual bounded worker processes, termination and durable history.
use super::{tests::*, *};
use std::time::{Duration, Instant};

fn submit_sleep(manager: &Manager, session: &Session, seconds: &str, class: bool) -> u64 {
    let response = request(
        manager,
        session,
        "SBMJOB",
        &format!(
            "CMD(CALL PGM(QGPL/SLEEP) PARM('{seconds}')) JOB(LIFECYCLE) {}",
            if class { "JOBD(QGPL/SHORTJOB)" } else { "" }
        ),
    )
    .unwrap();
    response
        .message
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap()
}
fn short_class(session: &Session) {
    for (command, input) in [
        (
            "L400CRTCLS",
            "CLS(QGPL/SHORTCLS) CPUSEC(1) MEMMB(64) TIMEOUT(1)",
        ),
        (
            "L400CRTJOBD",
            "JOBD(QGPL/SHORTJOB) CLS(QGPL/SHORTCLS) CURLIB(QGPL) INLLIBL(QGPL QSYS)",
        ),
    ] {
        definitions::command(
            session,
            &Request {
                version: PROTOCOL_VERSION,
                command: command.into(),
                arguments: crate::cl::tokenize(input).unwrap(),
                structured: false,
            },
        )
        .unwrap();
    }
}
fn no_current_process(manager: &Manager, number: u64) {
    let identity = manager.store.lock().unwrap().snapshot().unwrap().jobs[&number]
        .process
        .clone()
        .unwrap();
    assert!(!identity.is_current().unwrap());
}
fn recover_terminal(root: &std::path::Path, number: u64, expected: crate::scheduler::ScheduledJob) {
    let manager = Manager::open(root).unwrap();
    assert_eq!(
        manager.store.lock().unwrap().snapshot().unwrap().jobs[&number],
        expected
    );
    tick(&manager, Arc::new(AtomicBool::new(false)));
    manager.join().unwrap();
    assert_eq!(
        manager.store.lock().unwrap().snapshot().unwrap().jobs[&number],
        expected
    );
}
#[test]
fn elapsed_deadline_kills_reaps_and_recovers_failure_without_reexecution() {
    if crate::isolated_process_test(
        "service::batch::execution_lifecycle_tests::elapsed_deadline_kills_reaps_and_recovers_failure_without_reexecution",
    ) {
        return;
    }
    let (root, manager, session) = fixture();
    short_class(&session);
    let number = submit_sleep(&manager, &session, "5", true);
    let started = Instant::now();
    tick(&manager, Arc::new(AtomicBool::new(false)));
    wait(&manager, number, JobState::Running);
    wait(&manager, number, JobState::Failed);
    manager.join().unwrap();
    assert!(started.elapsed() < Duration::from_secs(4));
    no_current_process(&manager, number);
    let log =
        fs::read_to_string(root.path().join(format!(".scheduler/logs/{number}.log"))).unwrap();
    assert!(log.contains("elapsed execution deadline exceeded"), "{log}");
    let job = manager.store.lock().unwrap().snapshot().unwrap().jobs[&number].clone();
    assert_eq!(job.result, Some(JobResult::Signal(libc::SIGKILL)));
    drop(session);
    drop(manager);
    recover_terminal(root.path(), number, job);
}
#[test]
fn retained_worker_still_obeys_captured_elapsed_deadline() {
    if crate::isolated_process_test(
        "service::batch::execution_lifecycle_tests::retained_worker_still_obeys_captured_elapsed_deadline",
    ) {
        return;
    }
    let (_root, manager, session) = fixture();
    short_class(&session);
    let number = submit_sleep(&manager, &session, "5", true);
    tick(&manager, Arc::new(AtomicBool::new(false)));
    wait(&manager, number, JobState::Running);
    request(&manager, &session, "HLDJOB", &format!("JOB({number})")).unwrap();
    assert_eq!(state(&manager, number), JobState::RunningHeld);
    wait(&manager, number, JobState::Failed);
    manager.join().unwrap();
    no_current_process(&manager, number);
}
#[test]
fn endjob_reaps_held_worker_and_recovers_ended_history() {
    if crate::isolated_process_test(
        "service::batch::execution_lifecycle_tests::endjob_reaps_held_worker_and_recovers_ended_history",
    ) {
        return;
    }
    let (root, manager, session) = fixture();
    let number = submit_sleep(&manager, &session, "5", false);
    tick(&manager, Arc::new(AtomicBool::new(false)));
    wait(&manager, number, JobState::Running);
    request(&manager, &session, "HLDJOB", &format!("JOB({number})")).unwrap();
    request(
        &manager,
        &session,
        "ENDJOB",
        &format!("JOB({number}) OPTION(*IMMED)"),
    )
    .unwrap();
    wait(&manager, number, JobState::Ended);
    manager.join().unwrap();
    no_current_process(&manager, number);
    let job = manager.store.lock().unwrap().snapshot().unwrap().jobs[&number].clone();
    assert_eq!(job.result, Some(JobResult::Signal(libc::SIGKILL)));
    drop(session);
    drop(manager);
    recover_terminal(root.path(), number, job);
}
#[test]
fn disconnecting_submitter_does_not_bind_batch_to_client_peer() {
    if crate::isolated_process_test(
        "service::batch::execution_lifecycle_tests::disconnecting_submitter_does_not_bind_batch_to_client_peer",
    ) {
        return;
    }
    let (_root, manager, session) = fixture();
    let (monitor, client) = std::os::unix::net::UnixStream::pair().unwrap();
    let number = crate::cancellation::peer(monitor, || {
        let number = submit_sleep(&manager, &session, "0.1", false);
        drop(client);
        assert_eq!(
            crate::cancellation::reason(),
            Some(crate::cancellation::Reason::PeerDisconnected)
        );
        number
    });
    drop(session);
    tick(&manager, Arc::new(AtomicBool::new(false)));
    wait(&manager, number, JobState::Completed);
    manager.join().unwrap();
    assert_eq!(
        manager.store.lock().unwrap().snapshot().unwrap().jobs[&number].result,
        Some(JobResult::Exit(0))
    );
    no_current_process(&manager, number);
}

#[test]
fn pending_host_limit_is_captured_and_lowered_host_rejects_before_spawn() {
    if crate::isolated_process_test(
        "service::batch::execution_lifecycle_tests::pending_host_limit_is_captured_and_lowered_host_rejects_before_spawn",
    ) {
        return;
    }
    let (root, mut manager, session) = fixture();
    Arc::get_mut(&mut manager).unwrap().host_execution_seconds = 45;
    let number = submit_sleep(&manager, &session, "0.1", false);
    assert_eq!(
        manager.store.lock().unwrap().snapshot().unwrap().jobs[&number].host_execution_seconds,
        45
    );
    drop(session);
    drop(manager);
    let manager = Manager::open(root.path()).unwrap();
    assert_eq!(manager.host_execution_seconds, 30);
    tick(&manager, Arc::new(AtomicBool::new(false)));
    wait(&manager, number, JobState::Failed);
    manager.join().unwrap();
    let job = manager.store.lock().unwrap().snapshot().unwrap().jobs[&number].clone();
    assert!(job.process.is_none());
    assert_eq!(job.host_execution_seconds, 45);
    assert!(
        matches!(job.result,Some(JobResult::LaunchError(ref s)) if s.contains("current host ceiling"))
    );
}

#[test]
fn extended_class_reserves_budget_captures_minimum_and_releases_after_real_exit() {
    if crate::isolated_process_test(
        "service::batch::execution_lifecycle_tests::extended_class_reserves_budget_captures_minimum_and_releases_after_real_exit",
    ) {
        return;
    }
    let (root, mut manager, session) = fixture();
    Arc::get_mut(&mut manager).unwrap().host_execution_seconds = 45;
    for (command, input) in [
        (
            "L400CRTCLS",
            "CLS(QGPL/LONGCLS) CPUSEC(1) MEMMB(64) TIMEOUT(60)",
        ),
        (
            "L400CRTJOBD",
            "JOBD(QGPL/LONGJOB) CLS(QGPL/LONGCLS) CURLIB(QGPL) INLLIBL(QGPL QSYS)",
        ),
    ] {
        definitions::command(
            &session,
            &Request {
                version: PROTOCOL_VERSION,
                command: command.into(),
                arguments: crate::cl::tokenize(input).unwrap(),
                structured: false,
            },
        )
        .unwrap();
    }
    manager
        .store
        .lock()
        .unwrap()
        .set_resource_budget(
            crate::scheduler::resources::Scope::Queue,
            "QBATCH",
            Some(crate::scheduler::resources::Budget { declared_as_mb: 64 }),
        )
        .unwrap();
    assert!(request(&manager, &session, "SBMJOB", "CMD(CALL PGM(QGPL/TRUE))").is_err());
    let response = request(
        &manager,
        &session,
        "SBMJOB",
        "CMD(CALL PGM(QGPL/SLEEP) PARM('0.1')) JOBD(QGPL/LONGJOB)",
    )
    .unwrap();
    let number = response
        .message
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse::<u64>()
        .unwrap();
    let job = manager.store.lock().unwrap().snapshot().unwrap().jobs[&number].clone();
    assert_eq!(job.policy.as_ref().unwrap().elapsed_seconds, 60);
    assert_eq!(
        crate::scheduler::execution::effective(job.host_execution_seconds, job.policy.as_ref())
            .unwrap(),
        45
    );
    drop(session);
    drop(manager);
    let mut manager = Manager::open(root.path()).unwrap();
    Arc::get_mut(&mut manager).unwrap().host_execution_seconds = 45;
    tick(&manager, Arc::new(AtomicBool::new(false)));
    wait(&manager, number, JobState::Completed);
    manager.join().unwrap();
    let store = manager.store.lock().unwrap();
    let usage = crate::scheduler::resources::usage(
        store.snapshot().unwrap(),
        crate::scheduler::resources::Scope::Queue,
        "QBATCH",
    )
    .unwrap();
    assert_eq!(usage.declared_as_mb, 0);
    assert_eq!(usage.unclassified, 0);
}

#[test]
fn controlled_native_fixture_obeys_logical_names_under_sealed_execution() {
    if crate::isolated_process_test(
        "service::batch::execution_lifecycle_tests::controlled_native_fixture_obeys_logical_names_under_sealed_execution",
    ) {
        return;
    }
    let (_root, manager, session) = fixture();
    for (command, expected_state, expected_exit) in [
        ("CALL PGM(QGPL/TRUE)", JobState::Completed, 0),
        ("CALL PGM(QGPL/FALSE)", JobState::Failed, 1),
        ("CALL PGM(QGPL/SLEEP) PARM('0.05')", JobState::Completed, 0),
        (
            "CALL PGM(QGPL/SLEEP) PARM('not-a-duration')",
            JobState::Failed,
            65,
        ),
    ] {
        let response = request(&manager, &session, "SBMJOB", &format!("CMD({command})")).unwrap();
        let number = response
            .message
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        tick(&manager, Arc::new(AtomicBool::new(false)));
        wait(&manager, number, expected_state);
        manager.join().unwrap();
        assert_eq!(
            manager.store.lock().unwrap().snapshot().unwrap().jobs[&number].result,
            Some(JobResult::Exit(expected_exit))
        );
        no_current_process(&manager, number);
    }
}
