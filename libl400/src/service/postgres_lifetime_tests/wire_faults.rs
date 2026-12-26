//! A byte-forwarding transport fault fixture, not a SQL/driver replacement.
//! Auth frames, query contents and backend keys are never logged or persisted.
use super::*;
use std::{
    collections::VecDeque,
    io::{self, Read, Write},
    net::Shutdown,
    sync::{Condvar, Mutex, atomic::AtomicUsize},
    thread::{self, JoinHandle},
    time::Instant,
};

const PASS: usize = 0;
const CUT_COMMIT: usize = 1;
const HOLD_REPLY: usize = 2;
const HOLD_CANCEL_PEER: usize = 3;
const CUT_ADMIN_BEGIN: usize = 4;
const TAGGED_QUERY: &str = "SELECT 42 /* L4_DRIVER_STALL */";
#[derive(Default, Clone, Debug)]
struct Facts {
    job_connections: usize,
    commit_requests: usize,
    marker_insert_requests: usize,
    tagged_requests: usize,
    held_command_completes: usize,
    server_commit_acks: usize,
    client_commit_acks: usize,
    held_ready_idle: usize,
    cancel_requests: usize,
    held_cancel_peers: usize,
    admin_begin_cuts: usize,
    admin_fatal_replies: usize,
    worker_failures: usize,
}
struct Shared {
    mode: AtomicUsize,
    facts: Mutex<Facts>,
    changed: Condvar,
    stop: AtomicBool,
    streams: Mutex<Vec<UnixStream>>,
}
impl Shared {
    fn note(&self, operation: impl FnOnce(&mut Facts)) {
        operation(&mut self.facts.lock().unwrap());
        self.changed.notify_all();
    }
    fn snapshot(&self) -> Facts {
        self.facts.lock().unwrap().clone()
    }
    fn ready(&self) -> bool {
        let guard = self.facts.lock().unwrap();
        let (result, _) = self
            .changed
            .wait_timeout_while(guard, Duration::from_secs(5), |f| f.held_ready_idle == 0)
            .unwrap();
        result.held_ready_idle > 0
    }
}
struct Relay {
    directory: tempfile::TempDir,
    shared: Arc<Shared>,
    acceptor: Option<JoinHandle<io::Result<()>>>,
    workers: Arc<Mutex<Vec<JoinHandle<io::Result<()>>>>>,
}
fn invalid_frame() -> io::Error {
    io::Error::other("unexpected fixture protocol framing")
}
fn length(bytes: [u8; 4]) -> io::Result<usize> {
    let n = u32::from_be_bytes(bytes) as usize;
    if !(4..=1024 * 1024).contains(&n) {
        return Err(invalid_frame());
    }
    Ok(n)
}
fn startup(stream: &mut UnixStream) -> io::Result<Vec<u8>> {
    let mut header = [0; 4];
    stream.read_exact(&mut header)?;
    let n = length(header)?;
    let mut packet = vec![0; n];
    packet[..4].copy_from_slice(&header);
    stream.read_exact(&mut packet[4..])?;
    Ok(packet)
}
fn frame(stream: &mut UnixStream) -> io::Result<Option<Vec<u8>>> {
    let mut tag = [0];
    if stream.read(&mut tag)? == 0 {
        return Ok(None);
    }
    let mut header = [0; 4];
    stream.read_exact(&mut header)?;
    let n = length(header)?;
    let mut packet = vec![0; n + 1];
    packet[0] = tag[0];
    packet[1..5].copy_from_slice(&header);
    stream.read_exact(&mut packet[5..])?;
    Ok(Some(packet))
}
fn is_job_startup(packet: &[u8]) -> io::Result<bool> {
    if packet.len() < 8 || packet[4..8] != 196608u32.to_be_bytes() {
        return Err(invalid_frame());
    }
    let fields = packet[8..].split(|c| *c == 0).collect::<Vec<_>>();
    Ok(fields.chunks(2).any(|kv| {
        kv.len() == 2
            && kv[0] == b"user"
            && kv[1].starts_with(b"l400_")
            && kv[1].windows(3).any(|v| v == b"_j_")
    }))
}
fn shutdown(a: &UnixStream, b: &UnixStream) {
    let _ = a.shutdown(Shutdown::Both);
    let _ = b.shutdown(Shutdown::Both);
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Cycle {
    Normal,
    Commit,
    Held,
}
fn forward(client: UnixStream, backend: UnixStream, shared: Arc<Shared>) -> io::Result<()> {
    let mut client = client;
    let mut backend = backend;
    let packet = startup(&mut client)?;
    let cancel = packet.len() == 16 && packet[4..8] == 80877102u32.to_be_bytes();
    backend.write_all(&packet)?;
    if cancel {
        shared.note(|f| f.cancel_requests += 1);
        backend.shutdown(Shutdown::Write)?;
        if shared.mode.load(Ordering::Acquire) == HOLD_CANCEL_PEER {
            shared.note(|f| f.held_cancel_peers += 1);
            let until = Instant::now() + Duration::from_secs(5);
            while !shared.stop.load(Ordering::Acquire) && Instant::now() < until {
                thread::sleep(Duration::from_millis(2));
            }
            shared.note(|f| f.held_cancel_peers -= 1);
        }
        return Ok(());
    }
    let job = is_job_startup(&packet)?;
    if job {
        shared.note(|f| f.job_connections += 1);
    }
    let holding = Arc::new(AtomicBool::new(false));
    let cycles = Arc::new(Mutex::new(VecDeque::new()));
    let front_cycles = cycles.clone();
    let mut front = client.try_clone()?;
    let mut upstream = backend.try_clone()?;
    let front_hold = holding.clone();
    let front_shared = shared.clone();
    let front_thread = thread::spawn(move || -> io::Result<()> {
        let result = (|| {
            while let Some(packet) = frame(&mut front)? {
                if job && packet[0] == b'Q' {
                    let cycle = if packet[5..] == *b"COMMIT\0" {
                        front_shared.note(|f| f.commit_requests += 1);
                        Cycle::Commit
                    } else if front_shared.mode.load(Ordering::Acquire) == HOLD_REPLY
                        && packet[5..] == *format!("{TAGGED_QUERY}\0").as_bytes()
                    {
                        front_shared.note(|f| f.tagged_requests += 1);
                        front_hold.store(true, Ordering::Release);
                        Cycle::Held
                    } else {
                        Cycle::Normal
                    };
                    if packet[5..]
                        .windows(b"INSERT INTO public.fixture_markers".len())
                        .any(|p| p == b"INSERT INTO public.fixture_markers")
                    {
                        front_shared.note(|f| f.marker_insert_requests += 1);
                    }
                    front_cycles.lock().unwrap().push_back(cycle);
                } else if job && packet[0] == b'S' {
                    // Extended protocol query/prepare cycle ends at Sync. A
                    // previous SET future may resolve before its Z is read.
                    front_cycles.lock().unwrap().push_back(Cycle::Normal);
                }
                if !job
                    && packet[0] == b'Q'
                    && front_shared.mode.load(Ordering::Acquire) == CUT_ADMIN_BEGIN
                    && (packet[5..].starts_with(b"BEGIN")
                        || packet[5..].starts_with(b"START TRANSACTION"))
                {
                    front_shared.note(|f| f.admin_begin_cuts += 1);
                    shutdown(&front, &upstream);
                    break;
                }
                upstream.write_all(&packet)?;
            }
            Ok(())
        })();
        // Holding the independent upstream peer is deliberate fault injection:
        // a local client close must not fabricate a backend-exit observation.
        if !front_hold.load(Ordering::Acquire) {
            shutdown(&front, &upstream);
        }
        result
    });
    let back_result = (|| {
        let mut startup_ready = false;
        while let Some(packet) = frame(&mut backend)? {
            if !job && packet[0] == b'E' {
                let fields = packet[5..].split(|c| *c == 0).collect::<Vec<_>>();
                if fields.iter().any(|f| *f == b"SFATAL" || *f == b"VFATAL")
                    && fields.iter().any(|f| *f == b"C57P01")
                {
                    shared.note(|f| f.admin_fatal_replies += 1);
                }
            }
            if job && !startup_ready {
                if packet[0] == b'Z' {
                    startup_ready = true;
                }
                client.write_all(&packet)?;
                continue;
            }
            let cycle = cycles
                .lock()
                .unwrap()
                .front()
                .copied()
                .unwrap_or(Cycle::Normal);
            if job && cycle == Cycle::Commit && packet[0] == b'C' && packet[5..] == *b"COMMIT\0" {
                shared.note(|f| f.server_commit_acks += 1);
                if shared.mode.load(Ordering::Acquire) == CUT_COMMIT {
                    // Actual PostgreSQL bytes received; none of this ACK is
                    // delivered. No invented server reply or client outcome.
                    shutdown(&client, &backend);
                    break;
                }
                client.write_all(&packet)?;
                shared.note(|f| f.client_commit_acks += 1);
                continue;
            }
            if job && packet[0] == b'Z' {
                cycles
                    .lock()
                    .unwrap()
                    .pop_front()
                    .ok_or_else(invalid_frame)?;
            }
            if job && cycle == Cycle::Held {
                if packet[0] == b'C' && packet[5..] == *b"SELECT 1\0" {
                    shared.note(|f| f.held_command_completes += 1);
                }
                if packet[0] == b'Z' && packet[5..] == *b"I" {
                    shared.note(|f| f.held_ready_idle += 1);
                }
                continue;
            }
            client.write_all(&packet)?;
        }
        Ok(())
    })();
    shutdown(&client, &backend);
    let front_result = front_thread
        .join()
        .map_err(|_| io::Error::other("fixture forwarder unwind"))?;
    // EOF/broken pipe are expected after our deliberate owned-socket cut/stop.
    for result in [back_result, front_result] {
        if let Err(error) = result
            && !matches!(
                error.kind(),
                io::ErrorKind::UnexpectedEof
                    | io::ErrorKind::BrokenPipe
                    | io::ErrorKind::ConnectionReset
                    | io::ErrorKind::NotConnected
            )
        {
            return Err(error);
        }
    }
    Ok(())
}
impl Relay {
    fn new() -> Self {
        assert_eq!(
            std::env::var("L400_PRIVATE_PG_FIXTURE").as_deref(),
            Ok("original-20261112")
        );
        let directory = tempfile::tempdir().unwrap();
        let listener = UnixListener::bind(directory.path().join(".s.PGSQL.5432")).unwrap();
        listener.set_nonblocking(true).unwrap();
        let shared = Arc::new(Shared {
            mode: AtomicUsize::new(PASS),
            facts: Mutex::new(Facts::default()),
            changed: Condvar::new(),
            stop: AtomicBool::new(false),
            streams: Mutex::new(vec![]),
        });
        let workers = Arc::new(Mutex::new(vec![]));
        let workers_for = workers.clone();
        let state = shared.clone();
        let acceptor = thread::spawn(move || {
            while !state.stop.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((client, _)) => {
                        let backend = UnixStream::connect("/fixture/socket/.s.PGSQL.5432")?;
                        // Register every peer before spawning, so stop/join cannot
                        // miss a late worker or a blocked SCRAM/startup read.
                        state
                            .streams
                            .lock()
                            .unwrap()
                            .extend([client.try_clone()?, backend.try_clone()?]);
                        let worker_state = state.clone();
                        workers_for.lock().unwrap().push(thread::spawn(move || {
                            let result = forward(client, backend, worker_state.clone());
                            if result.is_err() {
                                worker_state.note(|f| f.worker_failures += 1);
                            }
                            result
                        }));
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(2))
                    }
                    Err(e) => return Err(e),
                }
            }
            Ok(())
        });
        Self {
            directory,
            shared,
            acceptor: Some(acceptor),
            workers,
        }
    }
    fn path(&self) -> &Path {
        self.directory.path()
    }
    fn arm(&self, mode: usize) {
        self.shared.mode.store(mode, Ordering::Release);
    }
    fn close(&mut self) -> io::Result<()> {
        self.shared.stop.store(true, Ordering::Release);
        let mut error = None;
        if let Some(h) = self.acceptor.take()
            && h.join()
                .map_err(|_| io::Error::other("acceptor unwind"))?
                .is_err()
        {
            error = Some(io::Error::other("acceptor failed"));
        }
        for stream in self.shared.streams.lock().unwrap().drain(..) {
            let _ = stream.shutdown(Shutdown::Both);
        }
        for h in self.workers.lock().unwrap().drain(..) {
            if h.join()
                .map_err(|_| io::Error::other("relay worker unwind"))?
                .is_err()
            {
                error = Some(io::Error::other("relay worker failed"));
            }
        }
        error.map_or(Ok(()), Err)
    }
}
impl Drop for Relay {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn real_relay_passes_scram_job_queries_and_normal_commit() {
    let mut relay = Relay::new();
    let mut f = Fixture::new_with_transport(Some(relay.path()));
    f.sql("BEGIN; INSERT INTO public.fixture_markers VALUES ('passed')")
        .unwrap();
    f.sql("COMMIT").unwrap();
    assert_eq!(f.marker_count(), 1);
    let facts = relay.shared.snapshot();
    assert_eq!(facts.job_connections, 1);
    assert_eq!(facts.commit_requests, 1);
    assert_eq!(facts.server_commit_acks, 1);
    assert_eq!(facts.client_commit_acks, 1);
    f.job.as_mut().unwrap().close().unwrap();
    relay.close().unwrap();
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn real_commit_ack_cut_keeps_applied_effect_and_client_uncertainty_without_replay() {
    let mut relay = Relay::new();
    let mut f = Fixture::new_with_transport(Some(relay.path()));
    let pid = f.pid();
    f.sql("BEGIN; INSERT INTO public.fixture_markers VALUES ('applied')")
        .unwrap();
    assert_eq!(f.marker_count(), 0); // uncommitted before intercepting real COMMIT ACK
    relay.arm(CUT_COMMIT);
    let outcome = f.sql("COMMIT");
    assert!(outcome.is_err());
    let facts = relay.shared.snapshot();
    assert_eq!(facts.server_commit_acks, 1);
    assert_eq!(facts.client_commit_acks, 0);
    assert_eq!(f.marker_count(), 1);
    assert!(f.sql("COMMIT").is_err());
    assert!(f.job.as_ref().unwrap().catalog_rows("QGPL", "").is_err());
    let facts = relay.shared.snapshot();
    assert_eq!(facts.commit_requests, 1);
    assert_eq!(facts.marker_insert_requests, 1);
    assert_eq!(facts.job_connections, 1);
    assert_eq!(facts.worker_failures, 0);
    println!("ack-cut facts: {facts:?}");
    // Explicit close is only a local driver result, not a TX repair receipt.
    let _local_close = f.job.as_mut().unwrap().close();
    f.assert_backend_gone(pid);
    relay.close().unwrap();
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn real_pending_response_forces_driver_collection_and_retains_failed_job_authority() {
    use std::error::Error as _;
    let mut relay = Relay::new();
    let mut f = Fixture::new_with_transport(Some(relay.path()));
    let pid = f.pid();
    relay.arm(HOLD_REPLY);
    let mut job = f.job.take().unwrap();
    let cancellation = Arc::new(AtomicBool::new(false));
    let flag = cancellation.clone();
    let worker = thread::spawn(move || {
        crate::cancellation::scope(flag, || {
            let result = job.execute_command("STRSQL", TAGGED_QUERY, "QGPL");
            (result, job)
        })
    });
    let ready = relay.shared.ready();
    cancellation.store(true, Ordering::Release);
    let start = Instant::now();
    let (outcome, job) = worker.join().unwrap();
    f.job = Some(job);
    assert!(ready, "real server ReadyForQuery was not captured");
    assert!(outcome.is_err());
    assert!(start.elapsed() < Duration::from_secs(8));
    let close = f.job.as_mut().unwrap().close().unwrap_err();
    let crate::data::Error::Database(ref failure) = close else {
        panic!("actual driver task cause required");
    };
    assert_eq!(failure.backend(), "postgresql-driver-task");
    let join = failure
        .source()
        .unwrap()
        .downcast_ref::<Arc<tokio::task::JoinError>>()
        .expect("actual JoinError cause");
    assert!(join.is_cancelled());
    let before = relay.shared.snapshot();
    let again = f.job.as_mut().unwrap().close().unwrap_err();
    assert_eq!(again.detail(), close.detail());
    assert_eq!(
        relay.shared.snapshot().cancel_requests,
        before.cancel_requests
    );
    assert!(before.cancel_requests > 0);
    assert_eq!(before.tagged_requests, 1);
    assert_eq!(before.held_command_completes, 1);
    assert_eq!(before.held_ready_idle, 1);
    println!(
        "stalled-driver facts: {before:?}; measured close {:?}",
        start.elapsed()
    );
    assert!(f.job.as_ref().unwrap().catalog_rows("QGPL", "").is_err());
    f.stop_owner();
    assert!(lock_catalog_root(&f.root).is_err());
    let status = f
        .observer
        .as_mut()
        .unwrap()
        .query_one(
            "SELECT state FROM pg_stat_activity WHERE pid=$1 AND datname=$2",
            &[&pid, &f.name],
        )
        .unwrap();
    assert_eq!(status.get::<_, String>(0), "idle");
    f.job.take();
    relay.close().unwrap();
    f.assert_backend_gone(pid);
    assert!(lock_catalog_root(&f.root).is_ok());
}

fn lifecycle_view(f: &mut Fixture) -> (Session, Arc<crate::service::batch::Manager>, u64) {
    let service = f.service.as_ref().unwrap();
    let (channel, _peer) = UnixStream::pair().unwrap();
    let viewer = Session::create_with_lifetime(
        &f.root,
        peer_credentials(&channel).unwrap(),
        None,
        service.lifetime_owner.lease().unwrap(),
    )
    .unwrap();
    let manager = service.batch.clone();
    let lease = viewer.lifetime.clone();
    let number = crate::storage::with_runtime_lifetime(&lease, || {
        crate::context::with_context(&viewer.context, || {
            manager.fixture_bind_sql_diagnostic(f.session.as_mut().unwrap(), &viewer)
        })
    })
    .unwrap()
    .unwrap();
    (viewer, manager, number)
}
fn lifecycle_query(
    viewer: &Session,
    manager: &crate::service::batch::Manager,
    number: u64,
) -> Response {
    crate::storage::with_runtime_lifetime(&viewer.lifetime, || {
        crate::context::with_context(&viewer.context, || {
            manager.command(
                viewer,
                &Request {
                    version: PROTOCOL_VERSION,
                    command: "WRKJOB".into(),
                    arguments: vec![format!("JOB({number})")],
                    structured: true,
                },
            )
        })
    })
    .unwrap()
    .unwrap()
}
fn sql_fact(response: &Response, name: &str) -> String {
    response
        .tables
        .iter()
        .flat_map(|t| &t.rows)
        .find(|r| r[0].as_deref() == Some(name))
        .unwrap()[1]
        .clone()
        .unwrap()
}
fn keep_unknown(response: &Response) {
    for (name, value) in [
        ("LIFECYCLE_DECISION", "RetainOnly"),
        ("SQL_BACKEND_EXIT", "NOT_OBSERVED"),
        ("SQL_TRANSACTION_OUTCOME", "UNKNOWN"),
        ("CALLER_DELIVERY", "NotRecorded"),
        ("EXTERNAL_EFFECTS", "NotAttested"),
        ("SESSION_AND_QTEMP_CLOSE", "NOT_CERTIFIED"),
    ] {
        assert_eq!(sql_fact(response, name), value);
    }
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn actual_sql_close_reaches_existing_wrkjob_without_settlement_promotion() {
    let mut f = Fixture::new_lifecycle(None);
    let (viewer, manager, number) = lifecycle_view(&mut f);
    let before = manager.fixture_sql_job_state(number).unwrap();
    assert_eq!(before, crate::scheduler::JobState::Starting);
    let session = f.session.as_mut().unwrap();
    session.database = f.job.take();
    let response = crate::service::batch::Manager::execute_bound_request(
        session,
        Request {
            version: PROTOCOL_VERSION,
            command: "STRSQL".into(),
            arguments: vec!["SELECT 1".into()],
            structured: true,
        },
        &std::sync::RwLock::new(()),
        None,
    )
    .unwrap();
    assert!(response.succeeded());
    assert!(session.database.is_none());
    let observed = lifecycle_query(&viewer, &manager, number);
    keep_unknown(&observed);
    assert_eq!(
        sql_fact(&observed, "SQL_LOCAL_CLOSE_AT_BOUNDARY"),
        "RETURNED_SUCCESS"
    );
    assert_eq!(
        sql_fact(&observed, "SQL_DRIVER_AT_BOUNDARY"),
        "COLLECTED_CLEAN"
    );
    assert_eq!(manager.fixture_sql_job_state(number).unwrap(), before);
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn controlled_cancel_scheduling_timeout_is_unknown_in_real_lifecycle() {
    let mut f = Fixture::new_lifecycle(None);
    let (viewer, manager, number) = lifecycle_view(&mut f);
    let session = f.session.as_mut().unwrap();
    session.database = f.job.take();
    let start = Instant::now();
    let error = crate::postgres::test_observers::with_close_delays(true, false, || {
        crate::service::batch::Manager::execute_bound_request(
            session,
            Request {
                version: PROTOCOL_VERSION,
                command: "STRSQL".into(),
                arguments: vec!["SELECT 1".into()],
                structured: true,
            },
            &std::sync::RwLock::new(()),
            None,
        )
    })
    .unwrap_err();
    assert!(start.elapsed() >= Duration::from_secs(2) && start.elapsed() < Duration::from_secs(7));
    assert!(session.database.is_some());
    let again = session.close_database().unwrap_err();
    assert!(error.to_string().contains(&again.to_string()));
    let observed = lifecycle_query(&viewer, &manager, number);
    keep_unknown(&observed);
    assert_eq!(
        sql_fact(&observed, "SQL_CANCEL_AT_BOUNDARY"),
        "TIMED_OUT_UNKNOWN"
    );
    assert_eq!(
        sql_fact(&observed, "SQL_DRIVER_AT_BOUNDARY"),
        "COLLECTED_CLEAN"
    );
    assert_eq!(
        sql_fact(&observed, "SQL_LOCAL_CLOSE_AT_BOUNDARY"),
        "RETURNED_ERROR"
    );
    println!(
        "CONTROLLED SCHEDULING INJECTION: cancel future not polled before2s; actual driver cleanly collected; close {:?}",
        start.elapsed()
    );
    f.job = f.session.as_mut().unwrap().database.take();
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn controlled_second_collection_timeout_retains_real_handle_and_cached_unknown() {
    let mut relay = Relay::new();
    let mut f = Fixture::new_lifecycle(Some(relay.path()));
    let pid = f.pid();
    let (viewer, manager, number) = lifecycle_view(&mut f);
    relay.arm(HOLD_REPLY);
    let mut job = f.job.take().unwrap();
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    let worker = thread::spawn(move || {
        crate::cancellation::scope(flag, || {
            crate::postgres::test_observers::with_close_delays(false, true, || {
                let result = job.execute_command("STRSQL", TAGGED_QUERY, "QGPL");
                (result, job)
            })
        })
    });
    let ready = relay.shared.ready();
    cancel.store(true, Ordering::Release);
    let start = Instant::now();
    let (result, job) = worker.join().unwrap();
    assert!(ready && result.is_err());
    let session = f.session.as_mut().unwrap();
    session.database = Some(job);
    assert!(session.close_database().is_err());
    let state = session
        .database
        .as_ref()
        .unwrap()
        .postgres_fixture_driver_state()
        .unwrap();
    assert!(state.0, "actual uncollected JoinHandle must remain owned");
    let observed = lifecycle_query(&viewer, &manager, number);
    keep_unknown(&observed);
    assert_eq!(
        sql_fact(&observed, "SQL_DRIVER_AT_BOUNDARY"),
        "RETAINED_UNCOLLECTED"
    );
    assert_eq!(
        sql_fact(&observed, "SQL_JOIN_HANDLE_AT_BOUNDARY"),
        "RETAINED"
    );
    // The task may already be finished: uncollected NEVER means still running.
    let later = session
        .database
        .as_mut()
        .unwrap()
        .postgres_fixture_collect_retained()
        .unwrap();
    assert!(later, "later real join must observe cancellation");
    assert!(session.close_database().is_err());
    assert_eq!(
        sql_fact(
            &lifecycle_query(&viewer, &manager, number),
            "SQL_DRIVER_AT_BOUNDARY"
        ),
        "RETAINED_UNCOLLECTED"
    );
    assert!(start.elapsed() < Duration::from_secs(9));
    let backend = f
        .observer
        .as_mut()
        .unwrap()
        .query_one(
            "SELECT state FROM pg_stat_activity WHERE pid=$1 AND datname=$2",
            &[&pid, &f.name],
        )
        .unwrap();
    assert_eq!(backend.get::<_, String>(0), "idle");
    println!(
        "CONTROLLED SCHEDULING INJECTION: postabort join not observed within1s; retained={state:?}, later_join_cancelled={later}, elapsed={:?}",
        start.elapsed()
    );
    f.job = f.session.as_mut().unwrap().database.take();
    f.job.take();
    relay.close().unwrap();
    f.assert_backend_gone(pid);
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn actual_sql_close_from_another_session_cannot_fill_selected_lifecycle() {
    let mut f = Fixture::new_lifecycle(None);
    let (viewer, manager, number) = lifecycle_view(&mut f);
    let control = f.session.as_ref().unwrap().control.clone().unwrap();
    let service = f.service.as_ref().unwrap();
    let (channel, _peer) = UnixStream::pair().unwrap();
    let mut other = Session::create_with_lifetime(
        &f.root,
        peer_credentials(&channel).unwrap(),
        service.database.clone(),
        service.lifetime_owner.lease().unwrap(),
    )
    .unwrap();
    other.control = Some(control);
    other.close_database().unwrap();
    let observed = lifecycle_query(&viewer, &manager, number);
    keep_unknown(&observed);
    assert_eq!(
        sql_fact(&observed, "SQL_LOCAL_CLOSE_AT_BOUNDARY"),
        "NOT_RECORDED"
    );
    let worker = f.session.as_mut().unwrap();
    worker.database = f.job.take();
    worker.close_database().unwrap();
    assert_eq!(
        sql_fact(
            &lifecycle_query(&viewer, &manager, number),
            "SQL_LOCAL_CLOSE_AT_BOUNDARY"
        ),
        "RETURNED_SUCCESS"
    );
}

#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn actual_close_observation_rejects_foreign_ambient_original_scope() {
    let mut f = Fixture::new_lifecycle(None);
    f.job.as_mut().unwrap().close().unwrap();
    let observation = f.job.as_ref().unwrap().close_observation().unwrap();
    let viewer = f.session.as_ref().unwrap();
    assert!(
        observation
            .diagnostic(viewer, &viewer.job_id, viewer.peer.uid)
            .unwrap()
            .is_some()
    );
    let outer = tempfile::tempdir().unwrap();
    let root = outer.path().join("foreign");
    private_directory(&root).unwrap();
    let foreign = Service::bind(&root, &outer.path().join("runtime.sock")).unwrap();
    let foreign_lease = foreign.lifetime_owner.lease().unwrap();
    let result = crate::storage::with_runtime_lifetime(&foreign_lease, || {
        observation.diagnostic(viewer, &viewer.job_id, viewer.peer.uid)
    });
    assert!(result.unwrap().is_err());
    assert!(
        observation
            .diagnostic(viewer, &viewer.job_id, viewer.peer.uid)
            .unwrap()
            .is_some()
    );
}

mod batch_dispatch;

#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn real_cancel_peer_without_reply_does_not_stall_nontls_cancel_send() {
    let mut relay = Relay::new();
    let mut f = Fixture::new_with_transport(Some(relay.path()));
    relay.arm(HOLD_CANCEL_PEER);
    let start = Instant::now();
    f.job.as_mut().unwrap().close().unwrap();
    let elapsed = start.elapsed();
    let until = Instant::now() + Duration::from_secs(1);
    while relay.shared.snapshot().held_cancel_peers == 0 && Instant::now() < until {
        thread::sleep(Duration::from_millis(2));
    }
    let facts = relay.shared.snapshot();
    assert_eq!(facts.cancel_requests, 1);
    assert_eq!(
        facts.held_cancel_peers, 1,
        "remote cancel peer remains open with no response"
    );
    assert!(elapsed < Duration::from_secs(2));
    println!(
        "REAL CANCEL PEER held open/no reply: actual local close={elapsed:?}; {facts:?}; send timeout NOT observed, no server acceptance claim"
    );
    relay.close().unwrap();
}

mod admin_begin;
