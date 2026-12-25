//! Direct request body and final delivery on the actual retained authenticated Job.
use super::*;
use crate::service;
fn prepared_direct(export: &str) -> (Fixture, own_services::Job, Arc<RwLock<()>>) {
    prepared_limits(
        export,
        Limits {
            work: 2048,
            calls: 64,
            depth: 8,
        },
    )
}
fn prepared_limits(export: &str, limits: Limits) -> (Fixture, own_services::Job, Arc<RwLock<()>>) {
    prepared_source(SOURCE, export, limits)
}
fn prepared_source(
    source: &str,
    export: &str,
    limits: Limits,
) -> (Fixture, own_services::Job, Arc<RwLock<()>>) {
    let (mut f, job, lock, _) = setup(source, false);
    // Canonical unit catalog construction; the socket fixture separately uses
    // public SRVPKG publication and its actual published IDs.
    let mut program = own_services::Program::from_service(
        "APP/PURE".into(),
        "pure-cl-id".into(),
        &pure_registry(false).artifact().unwrap(),
        export,
    )
    .unwrap();
    program.work = limits.work;
    program.calls = limits.calls;
    program.depth = limits.depth;
    let path = object::create_object_with_metadata(
        &f.root.path().join("APP"),
        "CLANCHOR",
        "*PGM",
        Some(own_services::ATTRIBUTE),
        None,
    )
    .unwrap();
    fs::write(&path, program.bytes().unwrap()).unwrap();
    object::catalog_object(&path, "*PGM", Some(own_services::ATTRIBUTE), None).unwrap();
    f.rights("APP/CLANCHOR", L400Authority::All);
    f.session_mut(0).candidate_cl_ingress = Some("APP/CLANCHOR".into());
    (f, job, lock)
}
fn call(
    job: &mut own_services::Job,
    f: &mut Fixture,
    lock: &Arc<RwLock<()>>,
    raw: &str,
) -> service::Response {
    issue(job, f, lock, "CALL", raw)
}
fn exclude(f: &Fixture, spec: &str) {
    let path = f.root.path().join(spec);
    let (uid, _) = crate::identity::named_account("DAEMON").unwrap().unwrap();
    xattr::set(&path, object::L400_OWNER_ATTR, b"DAEMON").unwrap();
    xattr::set(
        &path,
        object::L400_OWNER_UID_ATTR,
        uid.to_string().as_bytes(),
    )
    .unwrap();
    f.rights(spec, L400Authority::Exclude);
}
#[test]
fn direct_ingress_runs_actual_cl_without_entering_a_producer_and_retains_job() {
    observed();
    responses();
    let (mut f, mut job, lock) = prepared_direct("CL_REQUEST");
    let caller = f.session(0).job_id.clone();
    for _ in 0..2 {
        let mut response = call(
            &mut job,
            &mut f,
            &lock,
            "PGM(APP/CLJOB) PARM((3 (*INT 4)) (4 (*INT 4)))",
        );
        assert!(response.succeeded(), "{}", response.message);
        assert!(response.message.contains("pure") && response.tables.is_empty());
        assert_eq!(response.session.as_ref().unwrap().job_id, caller);
        job.verify_cl_delivery(f.session_mut(0), &lock, None, &mut response);
        assert!(response.succeeded(), "{}", response.message);
        assert!(f.session(0).resource_job.is_some() && f.session(0).database.is_none());
    }
    assert!(
        observed().is_empty() && responses().is_empty(),
        "No producer entry is permitted"
    );
    assert!(job.finish().unwrap().teardown.succeeded());
}

/// Native C owns the inherited duplex descriptor; the production broker handles
/// both requests on the real retained Job, independent of a closed submitter.
#[test]
fn private_broker_two_native_rpcs_retain_job_and_restore_submitter_peer() {
    use std::os::fd::OwnedFd;
    use std::process::{Command, Stdio};
    struct ChildGuard(Option<std::process::Child>);
    impl Drop for ChildGuard {
        fn drop(&mut self) {
            if let Some(mut child) = self.0.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }
    observed();
    responses();
    let (mut f, mut job, lock) = prepared_direct("CL_REQUEST");
    let files = tempfile::tempdir().unwrap();
    let source = files.path().join("peer.c");
    let binary = files.path().join("peer");
    fs::write(
        &source,
        r#"
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>
static int all(int write_mode, void *buf, size_t size) {
    char *p=buf;
    while(size) { ssize_t n=write_mode?write(0,p,size):read(0,p,size);
        if(n<=0) return 0; p+=n;size-=(size_t)n; }
    return 1;
}
int main(int argc,char **argv) {
    alarm(5);
    for(int i=1;i<argc;i++) {
        size_t size=strlen(argv[i]);
        unsigned char h[4]={(size>>24)&255,(size>>16)&255,(size>>8)&255,size&255};
        if(!all(1,h,4)||!all(1,argv[i],size)||!all(0,h,4)) return 11;
        size=((size_t)h[0]<<24)|((size_t)h[1]<<16)|((size_t)h[2]<<8)|h[3];
        char result[65537];if(size>65536||!all(0,result,size)) return 12;
        result[size]=0;puts(result);
    }
    return 0;
}
"#,
    )
    .unwrap();
    assert!(
        Command::new("/usr/bin/cc")
            .args(["-std=c11", "-O0", "-g0"])
            .arg(&source)
            .arg("-o")
            .arg(&binary)
            .status()
            .unwrap()
            .success()
    );
    let request = wire_request("PGM(APP/CLJOB) PARM((3 (*INT 4)) (4 (*INT 4)))");
    let raw = serde_json::to_string(&request).unwrap();
    let (mut broker, endpoint) = std::os::unix::net::UnixStream::pair().unwrap();
    broker
        .set_read_timeout(Some(std::time::Duration::from_secs(2)))
        .unwrap();
    broker
        .set_write_timeout(Some(std::time::Duration::from_secs(2)))
        .unwrap();
    let mut child = ChildGuard(Some(
        Command::new(&binary)
            .args([&raw, &raw])
            .stdin(Stdio::from(OwnedFd::from(endpoint)))
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    ));
    let (submitter, gone) = std::os::unix::net::UnixStream::pair().unwrap();
    drop(gone);
    let caller = f.session(0).job_id.clone();
    let mut mark = None;
    crate::cancellation::peer(submitter, || {
        assert_eq!(
            crate::cancellation::reason(),
            Some(crate::cancellation::Reason::PeerDisconnected)
        );
        let mut escape = None;
        for _ in 0..2 {
            broker.set_nonblocking(false).unwrap();
            let request = service::read_frame::<service::Request>(&mut broker).unwrap();
            broker.set_nonblocking(true).unwrap();
            service::call::broker_request(
                f.session_mut(0),
                &mut broker,
                request,
                &lock,
                None,
                &mut job,
                &mut escape,
            )
            .unwrap();
            assert_eq!(f.session(0).job_id, caller);
            let current = f.session(0).resource_job.as_ref().unwrap().clone();
            if let Some(prior) = &mark {
                assert!(Arc::ptr_eq(prior, &current));
            }
            mark = Some(current);
            assert!(f.session(0).database.is_none());
            assert_eq!(
                crate::cancellation::reason(),
                Some(crate::cancellation::Reason::PeerDisconnected)
            );
        }
    });
    let output = child.0.take().unwrap().wait_with_output().unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    let replies: Vec<service::Response> = text
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(replies.len(), 2);
    assert!(
        replies
            .iter()
            .all(|r| r.succeeded() && r.message.contains("pure") && r.tables.is_empty())
    );
    assert!(!issue(&mut job, &mut f, &lock, "STRSQL", "SELECT 1").succeeded());
    assert!(!call(&mut job, &mut f, &lock, "PGM(APP/LEGACY)").succeeded());
    assert!(f.session(0).database.is_none());
    assert!(observed().is_empty() && responses().is_empty());
    assert!(job.finish().unwrap().teardown.succeeded());
    assert!(job.finish().is_none());
}

#[test]
fn private_broker_keeps_the_deadline_reason_and_never_delivers_after_expiry() {
    use std::io::{ErrorKind, Read};
    let (mut f, mut job, lock) = prepared_direct("CL_REQUEST");
    let (mut broker, mut child) = std::os::unix::net::UnixStream::pair().unwrap();
    broker.set_nonblocking(true).unwrap();
    child.set_nonblocking(true).unwrap();
    let request = wire_request("PGM(APP/CLJOB) PARM((3 (*INT 4)) (4 (*INT 4)))");
    let error = crate::cancellation::deadline(std::time::Duration::ZERO, || {
        service::call::broker_request(
            f.session_mut(0),
            &mut broker,
            request,
            &lock,
            None,
            &mut job,
            &mut None,
        )
    })
    .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Interrupted);
    assert!(
        error
            .to_string()
            .contains("elapsed execution deadline exceeded"),
        "{error}"
    );
    assert_eq!(
        child.read(&mut [0u8; 1]).unwrap_err().kind(),
        ErrorKind::WouldBlock
    );
    assert!(crate::cancellation::reason().is_none());
    if let Some(done) = job.finish() {
        assert!(done.teardown.succeeded());
    }
    assert!(job.finish().is_none());
}

#[test]
fn private_broker_closed_child_never_accepts_or_replays_a_request() {
    let (mut f, mut job, lock) = prepared_direct("CL_REQUEST");
    let (mut broker, child) = std::os::unix::net::UnixStream::pair().unwrap();
    broker.set_nonblocking(true).unwrap();
    drop(child);
    let request = wire_request("PGM(APP/CLJOB) PARM((3 (*INT 4)) (4 (*INT 4)))");
    let mut escape = None;
    assert!(
        service::call::broker_request(
            f.session_mut(0),
            &mut broker,
            request,
            &lock,
            None,
            &mut job,
            &mut escape
        )
        .is_err()
    );
    assert!(f.session(0).database.is_none());
    assert!(crate::cancellation::reason().is_none());
    if let Some(done) = job.finish() {
        assert!(done.teardown.succeeded());
    }
    assert!(job.finish().is_none());
}

#[test]
fn private_broker_busy_catalog_rejects_before_effect_on_retained_job() {
    let (mut f, mut job, lock) = prepared_direct("CL_REQUEST");
    assert!(
        call(
            &mut job,
            &mut f,
            &lock,
            "PGM(APP/CLJOB) PARM((3 (*INT 4)) (4 (*INT 4)))"
        )
        .succeeded()
    );
    let mark = f.session(0).resource_job.as_ref().unwrap().clone();
    let (mut broker, mut child) = std::os::unix::net::UnixStream::pair().unwrap();
    broker.set_nonblocking(true).unwrap();
    let writer = lock.write().unwrap();
    let request = wire_request("PGM(APP/CLJOB) PARM((3 (*INT 4)) (4 (*INT 4)))");
    service::call::broker_request(
        f.session_mut(0),
        &mut broker,
        request,
        &lock,
        None,
        &mut job,
        &mut None,
    )
    .unwrap();
    let reply = service::read_frame::<service::Response>(&mut child).unwrap();
    assert!(!reply.succeeded() && reply.tables.is_empty());
    assert!(!reply.message.contains("[L400 SNDPGMMSG] pure"));
    assert!(Arc::ptr_eq(
        &mark,
        f.session(0).resource_job.as_ref().unwrap()
    ));
    assert!(f.session(0).database.is_none());
    drop(writer);
    assert!(job.finish().unwrap().teardown.succeeded());
    assert!(job.finish().is_none());
}

#[test]
fn private_broker_child_disconnect_during_partial_delivery_is_not_replayed() {
    use std::io::Read;
    use std::os::fd::AsRawFd;
    let text = "x".repeat(2048);
    let body = format!("SNDPGMMSG MSG('{text}')\n").repeat(24);
    let source =
        format!("PGM PARM(&A &B)\nDCL VAR(&A) TYPE(*INT)\nDCL VAR(&B) TYPE(*INT)\n{body}ENDPGM");
    let (mut f, mut job, lock) = prepared_source(
        &source,
        "CL_REQUEST",
        Limits {
            work: 2048,
            calls: 64,
            depth: 8,
        },
    );
    let (mut broker, mut child) = std::os::unix::net::UnixStream::pair().unwrap();
    let size: libc::c_int = 1024;
    assert_eq!(
        unsafe {
            libc::setsockopt(
                broker.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_SNDBUF,
                (&size as *const libc::c_int).cast(),
                std::mem::size_of_val(&size) as libc::socklen_t,
            )
        },
        0
    );
    broker
        .set_write_timeout(Some(std::time::Duration::from_millis(250)))
        .unwrap();
    broker.set_nonblocking(true).unwrap();
    // The peer starts waiting before the CL program runs. The 250ms broker
    // write deadline still governs delivery, independently of setup latency.
    child
        .set_read_timeout(Some(std::time::Duration::from_secs(30)))
        .unwrap();
    let reader = std::thread::spawn(move || {
        let mut header = [0; 4];
        child.read_exact(&mut header).unwrap();
        assert!(u32::from_be_bytes(header) > 4096);
        let mut partial = [0; 1];
        child.read_exact(&mut partial).unwrap();
        // A full response was never consumed/accepted by this actual peer.
        drop(child);
    });
    let request = wire_request("PGM(APP/CLJOB) PARM((3 (*INT 4)) (4 (*INT 4)))");
    let result = service::call::broker_request(
        f.session_mut(0),
        &mut broker,
        request,
        &lock,
        None,
        &mut job,
        &mut None,
    );
    // Wake the peer promptly if the broker rejected the request before
    // sending a frame. The partial-read assertions must still succeed.
    let _ = broker.shutdown(std::net::Shutdown::Write);
    reader.join().unwrap();
    assert!(result.is_err());
    assert_ne!(
        unsafe { libc::fcntl(broker.as_raw_fd(), libc::F_GETFL) } & libc::O_NONBLOCK,
        0
    );
    assert!(crate::cancellation::reason().is_none());
    assert!(f.session(0).database.is_none());
    assert!(job.finish().unwrap().teardown.succeeded());
    assert!(job.finish().is_none());
}

#[test]
fn private_broker_preserves_quota_rejection_and_single_typed_return() {
    let (mut f, mut job, lock) = prepared_limits(
        "CL_REQUEST",
        Limits {
            work: 1,
            calls: 64,
            depth: 8,
        },
    );
    let (mut broker, mut child) = std::os::unix::net::UnixStream::pair().unwrap();
    broker.set_nonblocking(true).unwrap();
    let mut escape = None;
    let request = wire_request("PGM(APP/CLJOB) PARM((3 (*INT 4)) (4 (*INT 4)))");
    service::call::broker_request(
        f.session_mut(0),
        &mut broker,
        request,
        &lock,
        None,
        &mut job,
        &mut escape,
    )
    .unwrap();
    let response = service::read_frame::<service::Response>(&mut child).unwrap();
    assert!(!response.succeeded() && !response.message.contains("[L400 SNDPGMMSG] pure"));
    for (command, raw, code) in [
        ("L400RETURNCPF", "MSGID(CPF2204)", "CPF0000"),
        ("L400RETURNCPF", "MSGID(CPF1234)", "CPF0006"),
        (
            "CALL",
            "PGM(APP/CLJOB) PARM((3 (*INT 4)) (4 (*INT 4)))",
            "CPF0006",
        ),
    ] {
        let request = service::Request {
            version: service::PROTOCOL_VERSION,
            command: command.into(),
            arguments: crate::cl::tokenize(raw).unwrap(),
            structured: true,
        };
        service::call::broker_request(
            f.session_mut(0),
            &mut broker,
            request,
            &lock,
            None,
            &mut job,
            &mut escape,
        )
        .unwrap();
        let response = service::read_frame::<service::Response>(&mut child).unwrap();
        assert_eq!(response.code, code);
    }
    assert_eq!(escape.as_deref(), Some("CPF2204"));
    assert!(f.session(0).database.is_none());
    assert!(job.finish().unwrap().teardown.succeeded());
    assert!(job.finish().is_none());
}

fn install_native_launcher_fixture(f: &Fixture) {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../scripts/test/fixtures/native_private_rpc.c");
    let target = f.root.path().join("APP/NATIVE");
    let built = std::process::Command::new("/usr/bin/cc")
        .args(["-std=c11", "-O0", "-g0", "-Wall", "-Wextra", "-Werror"])
        .arg(&source)
        .arg("-o")
        .arg(&target)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    object::catalog_object(&target, "*PGM", Some("C"), None).unwrap();
    crate::storage::write_toolchain_manifest(
        &target,
        "c400c",
        env!("CARGO_PKG_VERSION"),
        Some(source.to_str().unwrap()),
    )
    .unwrap();
    crate::storage::verify_toolchain_manifest(&target).unwrap();
    f.rights("APP/NATIVE", L400Authority::Use);
}

#[test]
fn native_launcher_sealed_image_reaches_retained_cl_broker_twice() {
    assert_ne!(
        unsafe { libc::geteuid() },
        0,
        "Same-UID fixture never changes accounts"
    );
    let (mut f, mut job, lock) = prepared_direct("CL_REQUEST");
    install_native_launcher_fixture(&f);
    let caller = f.session(0).job_id.clone();
    let response = call(&mut job, &mut f, &lock, "PGM(APP/NATIVE) PARM('direct')");
    assert!(response.succeeded(), "{}", response.message);
    let replies: Vec<service::Response> = response
        .message
        .lines()
        .filter(|s| s.starts_with('{'))
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(replies.len(), 2);
    for reply in replies {
        assert!(reply.succeeded() && reply.message.contains("[L400 SNDPGMMSG] pure"));
        assert_eq!(reply.session.unwrap().job_id, caller);
    }
    assert!(f.session(0).resource_job.is_some() && f.session(0).database.is_none());
    assert!(job.finish().unwrap().teardown.succeeded());
    assert!(job.finish().is_none());
}

#[test]
fn native_scheduled_caller_reaches_reviewed_cl_producer_without_batch_direct_opt_in() {
    assert_ne!(
        unsafe { libc::geteuid() },
        0,
        "Same-UID fixture never changes accounts"
    );
    let (f, mut unused, lock, program) = setup(SOURCE, false);
    let target = f.root.path().join("APP/RUN");
    fs::write(&target, program.bytes().unwrap()).unwrap();
    object::catalog_object(&target, "*PGM", Some(own_services::ATTRIBUTE), None).unwrap();
    f.rights("APP/RUN", L400Authority::Use);
    install_native_launcher_fixture(&f);
    let mut manager = service::batch::Manager::open(f.root.path()).unwrap();
    Arc::get_mut(&mut manager).unwrap().own_services = f.session(0).own_services.clone();
    let request = service::Request {
        version: service::PROTOCOL_VERSION,
        command: "SBMJOB".into(),
        arguments: crate::cl::tokenize("CMD(CALL PGM(APP/NATIVE) PARM('resource')) JOB(NATIVECL)")
            .unwrap(),
        structured: true,
    };
    let submitted = manager.command(f.session(0), &request).unwrap();
    let number: u64 = submitted
        .message
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    manager
        .tick(
            (None, None, None, f.session(0).lifetime.clone()),
            lock,
            None,
            Arc::new(std::sync::atomic::AtomicBool::new(false)),
        )
        .unwrap();
    manager.join().unwrap();
    let log =
        fs::read_to_string(f.root.path().join(format!(".scheduler/logs/{number}.log"))).unwrap();
    let (counts, _) = manager.stored_status(f.session(0)).unwrap();
    assert_eq!(counts["Completed"], 1, "{log}");
    let replies: Vec<service::Response> = log
        .lines()
        .filter(|s| s.starts_with('{'))
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(replies.len(), 2, "{log}");
    let worker = replies[0].session.as_ref().unwrap().job_id.clone();
    assert_ne!(worker, f.session(0).job_id);
    for reply in replies {
        assert!(reply.succeeded(), "{}", reply.message);
        assert_eq!(reply.session.unwrap().job_id, worker);
        let result: crate::service::activation::binder::Reply =
            serde_json::from_str(&reply.message).unwrap();
        assert_eq!(result.result.as_deref(), Some("2"));
        assert_eq!(result.values, vec![(1, "2.00".into())]);
    }
    assert!(unused.finish().is_none());
}

/// Future explicit gate only. No callbacks, sleeps or waits are inserted in the
/// engine. The controller waits outside catalog/Control locks for its eventfd.
// Two real CALLs share the native launcher's eight-second alarm. Limit
// redundant iterations, then require every statement and both successful
// replies on each natural completion. The control must still race a live body.
const CONTROL_SOURCE: &str = "PGM PARM(&A &B)\nDCL VAR(&A) TYPE(*INT)\nDCL VAR(&B) TYPE(*INT)\nCHGVAR VAR(&A) VALUE(10)\nDOWHILE COND(&A GT 0)\nSNDPGMMSG MSG('bounded')\nCHGVAR VAR(&A) VALUE(&A - 1)\nENDDO\nENDPGM";

fn run_actual_control_witness(action: Option<bool>) {
    use crate::execution_witness::{Kind, Trace};
    use std::sync::atomic::{AtomicBool, Ordering};
    assert_ne!(unsafe { libc::geteuid() }, 0);
    let (f, mut unused, lock, program) = setup(CONTROL_SOURCE, false);
    let target = f.root.path().join("APP/RUN");
    fs::write(&target, program.bytes().unwrap()).unwrap();
    object::catalog_object(&target, "*PGM", Some(own_services::ATTRIBUTE), None).unwrap();
    f.rights("APP/RUN", L400Authority::Use);
    install_native_launcher_fixture(&f);
    let trace = Trace::new(f.root.path()).unwrap();
    let mut manager = service::batch::Manager::open(f.root.path()).unwrap();
    let configured = Arc::get_mut(&mut manager).unwrap();
    configured.own_services = f.session(0).own_services.clone();
    configured.execution_witness = Some(trace.clone());
    let stop = Arc::new(AtomicBool::new(false));
    struct Close {
        manager: Arc<service::batch::Manager>,
        stop: Arc<AtomicBool>,
    }
    impl Drop for Close {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Release);
            let _ = self.manager.join();
        }
    }
    let _close = Close {
        manager: manager.clone(),
        stop: stop.clone(),
    };
    let submitted = manager
        .command(
            f.session(0),
            &service::Request {
                version: service::PROTOCOL_VERSION,
                command: "SBMJOB".into(),
                arguments: crate::cl::tokenize(
                    "CMD(CALL PGM(APP/NATIVE) PARM('resource')) JOB(CLWITNESS)",
                )
                .unwrap(),
                structured: true,
            },
        )
        .unwrap();
    let number: u64 = submitted
        .message
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    manager
        .tick(
            (None, None, None, f.session(0).lifetime.clone()),
            lock,
            None,
            stop.clone(),
        )
        .unwrap();
    let mut wake = libc::pollfd {
        fd: trace.wake_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    assert_eq!(
        unsafe { libc::poll(&mut wake, 1, 2000) },
        1,
        "No actual engine statement witness"
    );
    let primary = manager
        .witness_job(number)
        .unwrap()
        .process
        .expect("Actual registered native child");
    assert_ne!(
        primary.pid,
        std::process::id(),
        "A daemon PID is never a job executor"
    );
    assert!(
        primary.is_current().unwrap(),
        "Fixture primary must still match its authentic kernel identity"
    );
    eprintln!(
        "OWNED_PRIMARY_JSON={}",
        serde_json::json!({"root": f.root.path(), "identity": &primary})
    );
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(500);
    let before = loop {
        match trace.snapshot() {
            Ok(events) => break events,
            Err(crate::execution_witness::Incomplete::PublicationPending)
                if std::time::Instant::now() < deadline =>
            {
                std::thread::yield_now();
            }
            Err(error) => {
                panic!("Incomplete/lost trace cannot authorize a control attempt: {error:?}")
            }
        }
    };
    assert!(
        before
            .iter()
            .any(|e| e.job == number && e.kind == Kind::EngineStatement)
    );
    println!("E2_BEFORE_CONTROL action={action:?} job={number} events={before:?}");
    let mut control_outcome = None;
    if let Some(immediate) = action {
        assert!(
            !before.iter().any(|e| e.job == number
                && matches!(e.kind, Kind::EngineReturnedOk | Kind::EngineReturnedErr)),
            "INCONCLUSIVE: engine finished before controller; no control issued, never replay this job"
        );
        let request = service::Request {
            version: service::PROTOCOL_VERSION,
            command: if immediate { "ENDJOB" } else { "HLDJOB" }.into(),
            arguments: crate::cl::tokenize(&if immediate {
                format!("JOB({number}) OPTION(*IMMED)")
            } else {
                format!("JOB({number})")
            })
            .unwrap(),
            structured: true,
        };
        let outcome = manager.command(f.session(0), &request);
        if !immediate && outcome.is_ok() {
            // Unexpected process-only hold must not deadlock fixture cleanup.
            // This private fixture's stop flag is not ENDJOB evidence.
            stop.store(true, Ordering::Release);
        }
        control_outcome = Some((immediate, outcome));
    }
    manager.join().unwrap();

    let events = trace
        .snapshot()
        .expect("Every producer is closed; trace must be complete");
    let job = manager.witness_job(number).unwrap();
    println!(
        "E2_AFTER_JOIN action={action:?} job={number} primary={} state={:?} events={events:?}",
        primary.pid, job.state
    );
    assert!(
        !stop.load(Ordering::Acquire),
        "Fixture shutdown cannot substitute for ENDJOB cancellation or hold rejection"
    );
    if let Some((immediate, outcome)) = control_outcome {
        if immediate {
            assert!(outcome.is_ok(), "{outcome:?}");
        } else {
            assert!(
                outcome.is_err(),
                "Service hold must reject before a process-only acknowledgement"
            );
        }
    }
    if action != Some(true) {
        let count = |kind| {
            events
                .iter()
                .filter(|event| event.job == number && event.kind == kind)
                .count()
        };
        assert_eq!(count(Kind::EngineStatement), 2 * (2 + 3 * 10));
        for kind in [
            Kind::RpcEntered,
            Kind::EngineReturnedOk,
            Kind::ReplyWrittenSuccess,
            Kind::RpcReleased,
        ] {
            assert_eq!(count(kind), 2, "{kind:?}");
        }
        assert_eq!(count(Kind::RpcUncertain), 0);
    }
    match action {
        Some(true) => {
            crate::execution_witness::verify_interruption_after_join(&events, number, primary.pid)
                .unwrap();
            assert_eq!(
                job.state,
                crate::scheduler::JobState::Interrupted,
                "This gate does not implement or certify an Ended acknowledgement"
            );
        }
        Some(false) => {
            crate::execution_witness::verify_busy_hold_after_join(&events, number).unwrap();
            assert_eq!(job.state, crate::scheduler::JobState::Completed);
        }
        None => {
            assert_eq!(job.state, crate::scheduler::JobState::Completed);
            assert!(
                events
                    .iter()
                    .any(|e| e.job == number && e.kind == Kind::EngineReturnedOk)
            );
        }
    }
    println!(
        "E2_PASSIVE_WITNESS action={action:?} job={number} primary={} events={events:?}",
        primary.pid
    );
    assert!(unused.finish().is_none());
}

fn run_actual_controlled_cleanup_witness(
    delay: crate::scheduler::ending::Delay,
    expect_clean: bool,
) {
    let action = Some(true);
    use crate::execution_witness::{Kind, Trace};
    use std::sync::atomic::{AtomicBool, Ordering};
    assert_ne!(unsafe { libc::geteuid() }, 0);
    let (f, mut unused, lock, program) = setup(CONTROL_SOURCE, false);
    let target = f.root.path().join("APP/RUN");
    fs::write(&target, program.bytes().unwrap()).unwrap();
    object::catalog_object(&target, "*PGM", Some(own_services::ATTRIBUTE), None).unwrap();
    f.rights("APP/RUN", L400Authority::Use);
    install_native_launcher_fixture(&f);
    let trace = Trace::new(f.root.path()).unwrap();
    let mut manager = service::batch::Manager::open(f.root.path()).unwrap();
    let configured = Arc::get_mut(&mut manager).unwrap();
    configured.own_services = f.session(0).own_services.clone();
    configured.controlled_cleanup_candidate = Some(delay);
    configured.execution_witness = Some(trace.clone());
    let stop = Arc::new(AtomicBool::new(false));
    struct Close {
        manager: Arc<service::batch::Manager>,
        stop: Arc<AtomicBool>,
    }
    impl Drop for Close {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Release);
            let _ = self.manager.join();
        }
    }
    let _close = Close {
        manager: manager.clone(),
        stop: stop.clone(),
    };
    let submitted = manager
        .command(
            f.session(0),
            &service::Request {
                version: service::PROTOCOL_VERSION,
                command: "SBMJOB".into(),
                arguments: crate::cl::tokenize(
                    "CMD(CALL PGM(APP/NATIVE) PARM('resource')) JOB(CLWITNESS)",
                )
                .unwrap(),
                structured: true,
            },
        )
        .unwrap();
    let number: u64 = submitted
        .message
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    manager
        .tick(
            (None, None, None, f.session(0).lifetime.clone()),
            lock,
            None,
            stop.clone(),
        )
        .unwrap();
    let mut wake = libc::pollfd {
        fd: trace.wake_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    assert_eq!(
        unsafe { libc::poll(&mut wake, 1, 2000) },
        1,
        "No actual engine statement witness"
    );
    let primary = manager
        .witness_job(number)
        .unwrap()
        .process
        .expect("Actual registered native child");
    assert_ne!(
        primary.pid,
        std::process::id(),
        "A daemon PID is never a job executor"
    );
    assert!(
        primary.is_current().unwrap(),
        "Fixture primary must still match its authentic kernel identity"
    );
    eprintln!(
        "OWNED_PRIMARY_JSON={}",
        serde_json::json!({"root": f.root.path(), "identity": &primary})
    );
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(500);
    let before = loop {
        match trace.snapshot() {
            Ok(events) => break events,
            Err(crate::execution_witness::Incomplete::PublicationPending)
                if std::time::Instant::now() < deadline =>
            {
                std::thread::yield_now();
            }
            Err(error) => {
                panic!("Incomplete/lost trace cannot authorize a control attempt: {error:?}")
            }
        }
    };
    assert!(
        before
            .iter()
            .any(|e| e.job == number && e.kind == Kind::EngineStatement)
    );
    println!("E2_BEFORE_CONTROL action={action:?} job={number} events={before:?}");
    let mut control_outcome = None;
    if let Some(immediate) = action {
        assert!(
            !before.iter().any(|e| e.job == number
                && matches!(e.kind, Kind::EngineReturnedOk | Kind::EngineReturnedErr)),
            "INCONCLUSIVE: engine finished before controller; no control issued, never replay this job"
        );
        let request = service::Request {
            version: service::PROTOCOL_VERSION,
            command: if immediate { "ENDJOB" } else { "HLDJOB" }.into(),
            arguments: crate::cl::tokenize(&if immediate {
                format!("JOB({number}) OPTION(*CNTRLD)")
            } else {
                format!("JOB({number})")
            })
            .unwrap(),
            structured: true,
        };
        // Only the typed rejection before preservation/intent may be retried.
        // Never retry an accepted, generic or uncertain persistence outcome.
        let admission_deadline = std::time::Instant::now() + std::time::Duration::from_millis(500);
        let mut busy = 0;
        let outcome = loop {
            let before_state = fs::read(f.root.path().join(".scheduler/state.json")).unwrap();
            let outcome = manager.command(f.session(0), &request);
            if outcome.as_ref().err().is_some_and(|error| {
                error
                    .get_ref()
                    .is_some_and(|error| error.is::<crate::cancellation::end_ack::BoundaryBusy>())
            }) {
                busy += 1;
                assert_eq!(
                    fs::read(f.root.path().join(".scheduler/state.json")).unwrap(),
                    before_state
                );
                assert_eq!(
                    manager.witness_control_boundary(number).unwrap(),
                    (false, false, false)
                );
                assert_eq!(
                    manager.witness_job(number).unwrap().state,
                    crate::scheduler::JobState::Running
                );
                assert!(primary.is_current().unwrap());
                if std::time::Instant::now() < admission_deadline {
                    std::thread::yield_now();
                    continue;
                }
            }
            break outcome;
        };
        println!("CONTROL_BOUNDARY_BUSY_REJECTIONS={busy}");
        if !immediate && outcome.is_ok() {
            // Unexpected process-only hold must not deadlock fixture cleanup.
            // This private fixture's stop flag is not ENDJOB evidence.
            stop.store(true, Ordering::Release);
        }
        control_outcome = Some((immediate, outcome));
    }
    manager.join().unwrap();

    let events = trace
        .snapshot()
        .expect("Every producer is closed; trace must be complete");
    let job = manager.witness_job(number).unwrap();
    println!(
        "E2_AFTER_JOIN action={action:?} job={number} primary={} state={:?} events={events:?}",
        primary.pid, job.state
    );
    assert!(
        !stop.load(Ordering::Acquire),
        "Fixture shutdown cannot substitute for ENDJOB cancellation or hold rejection"
    );
    if let Some((immediate, outcome)) = control_outcome {
        if immediate {
            assert!(outcome.is_ok(), "{outcome:?}");
        } else {
            assert!(
                outcome.is_err(),
                "Service hold must reject before a process-only acknowledgement"
            );
        }
    }
    let record = manager.witness_ending(number).unwrap();
    assert_eq!(job.state, crate::scheduler::JobState::Interrupted);
    assert_eq!(
        record.stage(),
        crate::scheduler::ending::Stage::RecoveryRequired
    );
    let directory = f.root.path().join(".jobs").join(record.session().as_str());
    if expect_clean {
        assert_eq!(
            record.recovered_from(),
            Some(crate::scheduler::ending::Stage::SessionRetained)
        );
        assert!(record.cleanup_claimed());
        assert!(
            directory.exists(),
            "Verified Resource close is not authority for path-based Session/QTEMP deletion"
        );
    } else {
        assert_eq!(
            record.recovered_from(),
            Some(crate::scheduler::ending::Stage::Requested)
        );
        assert!(!record.cleanup_claimed());
        assert!(
            directory.exists(),
            "Expired/forced attempt must preserve its Session namespace, not silently clean in Drop"
        );
    }
    let rows: Vec<_> = events.iter().filter(|event| event.job == number).collect();
    let intent = rows
        .iter()
        .find(|event| event.kind == Kind::EndIntentControlled)
        .unwrap();
    assert!(
        rows.iter()
            .any(|event| event.kind == Kind::EngineStatement && event.sequence < intent.sequence)
    );
    assert!(!rows.iter().any(|event| event.sequence > intent.sequence
        && matches!(
            event.kind,
            Kind::ReplyWrittenSuccess | Kind::EngineReturnedOk
        )));
    assert!(
        rows.iter()
            .any(|event| event.kind == Kind::RpcReleased && event.detail == 0)
    );
    assert!(
        rows.iter()
            .any(|event| event.kind == Kind::ChildReaped && event.detail == u64::from(primary.pid))
    );
    println!(
        "E2_PASSIVE_WITNESS action={action:?} job={number} primary={} events={events:?}",
        primary.pid
    );
    assert!(unused.finish().is_none());
}

#[test]
#[ignore = "Requires a new approved measured no-SQL native controlled-cleanup window"]
fn actual_controlled_no_sql_cleanup_reaps_and_retains_namespace_without_ended_promotion() {
    run_actual_controlled_cleanup_witness(
        crate::scheduler::ending::Delay::bounded(2, 2).unwrap(),
        true,
    );
}
#[test]
#[ignore = "Requires explicit owned-process timeout/forced-termination fixture authorization"]
fn actual_zero_delay_escalation_preserves_uncertain_session_and_never_replays_cleanup() {
    run_actual_controlled_cleanup_witness(
        crate::scheduler::ending::Delay::bounded(0, 2).unwrap(),
        false,
    );
}

#[test]
#[ignore = "Requires a new measured native fixture window; not covered by closed L1"]
fn actual_engine_witness_preflight_without_control() {
    run_actual_control_witness(None);
}

#[test]
#[ignore = "Requires explicit real ENDJOB fixture authorization and a new measured window"]
fn actual_endjob_engine_interruption_witness() {
    run_actual_control_witness(Some(true));
}

#[test]
#[ignore = "Requires explicit HLDJOB fixture authorization and a new measured window"]
fn actual_hold_rejects_service_work_without_claiming_cooperative_pause() {
    run_actual_control_witness(Some(false));
}
#[test]
fn direct_ingress_default_is_closed_and_unmarked_exports_cannot_be_contexts() {
    for enabled in [false, true] {
        observed();
        responses();
        let (mut f, mut job, lock) = prepared_direct("RUN");
        if !enabled {
            f.session_mut(0).candidate_cl_ingress = None;
        }
        let response = call(
            &mut job,
            &mut f,
            &lock,
            "PGM(APP/CLJOB) PARM((3 (*INT 4)) (4 (*INT 4)))",
        );
        assert!(!response.succeeded());
        assert!(response.tables.is_empty());
        assert!(observed().is_empty() && responses().is_empty());
        job.finish();
    }
}
#[test]
fn direct_ingress_rejects_aliases_and_does_not_gain_sql_or_legacy_handoff() {
    let (mut f, mut job, lock) = prepared_direct("CL_REQUEST");
    let response = call(&mut job, &mut f, &lock, "PGM(APP/CLJOB) PARM(&X &X)");
    assert!(!response.succeeded() && response.tables.is_empty());
    let response = call(
        &mut job,
        &mut f,
        &lock,
        "PGM(APP/CLJOB) PARM((3 (*INT 4)) (4 (*INT 4)))",
    );
    assert!(response.succeeded(), "{}", response.message);
    assert!(!issue(&mut job, &mut f, &lock, "STRSQL", "SELECT 1").succeeded());
    assert!(f.session(0).database.is_none());
    assert!(job.finish().unwrap().teardown.succeeded());
}
#[test]
fn direct_delivery_rechecks_actual_target_anchor_and_cancellation_before_handoff() {
    for variant in 0..4 {
        let (mut f, mut job, lock) = prepared_direct("CL_REQUEST");
        let mut response = call(
            &mut job,
            &mut f,
            &lock,
            "PGM(APP/CLJOB) PARM((3 (*INT 4)) (4 (*INT 4)))",
        );
        assert!(response.succeeded(), "{}", response.message);
        if variant == 0 {
            exclude(&f, "APP/CLJOB");
        }
        if variant == 1 {
            exclude(&f, "APP/CLANCHOR");
        }
        if variant == 3 {
            f.session(0)
                .own_services
                .clone()
                .unwrap()
                .revoke(f.session(0), "APP/PURE", &lock)
                .unwrap();
        }
        crate::cancellation::scope(
            Arc::new(std::sync::atomic::AtomicBool::new(variant == 2)),
            || {
                job.verify_cl_delivery(f.session_mut(0), &lock, None, &mut response);
            },
        );
        assert!(!response.succeeded() && !response.message.contains("[L400 SNDPGMMSG] pure"));
        assert!(response.tables.is_empty() && response.session.is_none());
        assert!(job.finish().unwrap().teardown.succeeded());
    }
}
// The first expression checkpoint validates identity after SNDPGMMSG has
// buffered output. Extra catalog or lifetime checks cannot move the trigger.
const BUFFERED_CL: &str = "PGM PARM(&A &B)
DCL VAR(&A) TYPE(*INT)
DCL VAR(&B) TYPE(*INT)
SNDPGMMSG MSG('buffered')
DOWHILE COND(&A GT 0)
CHGVAR VAR(&A) VALUE(&A - 1)
ENDDO
ENDPGM";

fn assert_cancelled_delivery(result: Result<service::Response, Error>) {
    // Both the guard and the enclosing Job revalidate the lifetime. Once
    // cancelled they must withhold the entire response, including its tables.
    let Err(Error::Io(error)) = result else {
        panic!("Cancelled lifetime must prevent response delivery");
    };
    assert_eq!(error.kind(), std::io::ErrorKind::Interrupted);
    assert!(!error.to_string().contains("[L400 SNDPGMMSG] buffered"));
}

#[test]
fn direct_during_execution_revocation_and_cancellation_do_not_release_buffered_output() {
    use crate::service::activation::binder::imports::resources::host::lifecycle::Registration;
    use std::sync::atomic::{AtomicBool, Ordering};
    for revoke in [false, true] {
        observed();
        responses();
        let (mut f, _job, lock, _) = setup(BUFFERED_CL, false);
        let fired = Arc::new(AtomicBool::new(false));
        let cancelled = Arc::new(AtomicBool::new(false));
        let path = f.root.path().join("APP/CLJOB");
        let profile = f.session(0).context.identity.profile.clone();
        let (uid, _) = crate::identity::named_account("DAEMON").unwrap().unwrap();
        let guard = {
            let fired = fired.clone();
            let cancelled = cancelled.clone();
            Arc::new(move || {
                if crate::execution_witness::current_checkpoint() == Some(cl::Step::Expression)
                    && !fired.swap(true, Ordering::AcqRel)
                {
                    if revoke {
                        xattr::set(&path, object::L400_OWNER_ATTR, b"DAEMON").unwrap();
                        xattr::set(
                            &path,
                            object::L400_OWNER_UID_ATTR,
                            uid.to_string().as_bytes(),
                        )
                        .unwrap();
                        crate::auth::set_object_authorities(
                            &path,
                            &[
                                (profile.clone(), L400Authority::Exclude),
                                ("*PUBLIC".into(), L400Authority::Exclude),
                            ]
                            .into(),
                        )
                        .unwrap();
                    } else {
                        cancelled.store(true, Ordering::Release);
                    }
                }
                Ok(())
            })
        };
        let registration =
            Registration::rust("APP/PURE".into(), "pure-cl-id".into(), pure_registry(false))
                .unwrap();
        let mut running = f
            .session_mut(0)
            .start_resource_host_guarded(vec![registration], lock.clone(), Some(guard))
            .unwrap_or_else(|e| panic!("{}", e.error));
        let selected = crate::service::own_services::cl_job::Authorization::select(
            &crate::service::own_services::cl_job::Borrowed::new(f.session(0), &lock),
            "APP/CLJOB",
        )
        .unwrap();
        let request = wire_request("PGM(APP/CLJOB) PARM((3 (*INT 4)) (4 (*INT 4)))");
        let result = crate::cancellation::job_scope(cancelled, || {
            running.enter(f.session_mut(0), |view| {
                view.respond_cl_request(
                    0,
                    "CL_REQUEST",
                    Limits {
                        work: 2048,
                        calls: 64,
                        depth: 8,
                    },
                    &request,
                    selected,
                )
            })
        });
        assert!(
            fired.load(Ordering::Acquire),
            "Execution checkpoint trigger did not fire"
        );
        if revoke {
            let response = result.unwrap();
            assert!(!response.succeeded(), "{}", response.message);
            assert!(
                !response.message.contains("[L400 SNDPGMMSG] buffered")
                    && response.tables.is_empty()
            );
        } else {
            assert_cancelled_delivery(result);
        }
        assert!(observed().is_empty() && responses().is_empty());
        assert!(running.complete(Ok(())).teardown.succeeded());
    }
}

/// In-process real Context/CL adapter qualification only. The unit fixture
/// supplies protocol intent; this is not durable Control/ENDJOB or child proof.
#[test]
fn cancellation_inside_identity_validation_never_relabels_failure_as_engine_ack() {
    use crate::cancellation::end_ack::{Mode, Signal};
    use crate::service::activation::binder::imports::resources::host::lifecycle::Registration;
    use std::sync::atomic::{AtomicBool, Ordering};
    for mode in [
        "owned",
        "owned-controlled",
        "absent",
        "peer",
        "peer-controlled",
    ] {
        let (mut f, _job, lock, _) = setup(BUFFERED_CL, false);
        let fired = Arc::new(AtomicBool::new(false));
        let cancelled = Arc::new(AtomicBool::new(false));
        let signal = Signal::new();
        let binding = signal.bind(f.session(0).resource_owner().unwrap());
        let (monitor, peer) = std::os::unix::net::UnixStream::pair().unwrap();
        let peer = Arc::new(std::sync::Mutex::new(Some(peer)));
        let guard = {
            let fired = fired.clone();
            let cancelled = cancelled.clone();
            let signal = signal.clone();
            let peer = peer.clone();
            Arc::new(move || {
                if crate::execution_witness::current_checkpoint() == Some(cl::Step::Expression)
                    && !fired.swap(true, Ordering::AcqRel)
                {
                    if mode.ends_with("controlled") {
                        assert!(
                            signal
                                .try_admit_controlled(
                                    std::time::Instant::now() + std::time::Duration::from_secs(1),
                                    &AtomicBool::new(false)
                                )
                                .is_err(),
                            "Actual in-flight identity validation must reject admission before intent"
                        );
                    }
                    if mode != "absent" {
                        signal.issue_after_durable_intent(if mode.ends_with("controlled") {
                            Mode::Controlled
                        } else {
                            Mode::Immediate
                        });
                    }
                    if mode.starts_with("peer") {
                        drop(peer.lock().unwrap().take());
                    }
                    cancelled.store(true, Ordering::Release);
                }
                Ok(())
            })
        };
        let registration =
            Registration::rust("APP/PURE".into(), "pure-cl-id".into(), pure_registry(false))
                .unwrap();
        let mut running = f
            .session_mut(0)
            .start_resource_host_guarded(vec![registration], lock.clone(), Some(guard))
            .unwrap_or_else(|e| panic!("{}", e.error));
        let selected = crate::service::own_services::cl_job::Authorization::select(
            &crate::service::own_services::cl_job::Borrowed::new(f.session(0), &lock),
            "APP/CLJOB",
        )
        .unwrap();
        let request = wire_request("PGM(APP/CLJOB) PARM((3 (*INT 4)) (4 (*INT 4)))");
        let result = crate::cancellation::peer(monitor, || {
            crate::cancellation::job_scope(cancelled, || {
                running.enter(f.session_mut(0), |view| {
                    view.respond_cl_request(
                        0,
                        "CL_REQUEST",
                        Limits {
                            work: 2048,
                            calls: 64,
                            depth: 8,
                        },
                        &request,
                        selected,
                    )
                })
            })
        });
        assert!(
            fired.load(Ordering::Acquire),
            "Engine trigger did not fire: {mode}"
        );
        assert_cancelled_delivery(result);
        assert!(
            binding.take_engine_exit().is_none(),
            "Failure inside identity validation must not be reclassified after the fact: {mode}"
        );
        assert!(running.complete(Ok(())).teardown.succeeded());
    }
}

struct StopProbe {
    mode: &'static str,
    signal: Arc<crate::cancellation::end_ack::Signal>,
    cancelled: Arc<std::sync::atomic::AtomicBool>,
    peer: Option<std::os::unix::net::UnixStream>,
    entered: Arc<std::sync::atomic::AtomicBool>,
}
thread_local! {
    static STOP_PROBE: std::cell::RefCell<Option<StopProbe>> = const { std::cell::RefCell::new(None) };
}
/// Test producer deliberately requests a stop after its first real Host effect.
/// The Resource Context/Job/frame/budget are genuine. No scheduler intent, child,
/// SQL capability or ENDJOB acceptance is claimed by this in-process test.
pub(super) fn stop_probe_entry(
    context: &mut Context<'_, '_, mixed::State>,
) -> Result<Option<String>, String> {
    struct ProbeHost;
    impl crate::compiler::cl_plan::Host for ProbeHost {
        type Error = &'static str;
        fn run_sql(&mut self, _: &str) -> Result<(), Self::Error> {
            Err("No SQL in stop probe")
        }
        fn send_message(&mut self, _: &str) -> Result<(), Self::Error> {
            let mut probe = STOP_PROBE
                .with(|value| value.borrow_mut().take())
                .ok_or("Unexpected second effect")?;
            probe
                .entered
                .store(true, std::sync::atomic::Ordering::Release);
            if probe.mode != "absent" {
                probe
                    .signal
                    .issue_after_durable_intent(if probe.mode.contains("controlled") {
                        crate::cancellation::end_ack::Mode::Controlled
                    } else {
                        crate::cancellation::end_ack::Mode::Immediate
                    });
            }
            if probe.mode.starts_with("peer") {
                drop(probe.peer.take());
            }
            // Preserve the live peer through the actual engine return.
            STOP_PROBE.with(|value| *value.borrow_mut() = Some(probe));
            STOP_PROBE.with(|value| {
                value
                    .borrow()
                    .as_ref()
                    .unwrap()
                    .cancelled
                    .store(true, std::sync::atomic::Ordering::Release)
            });
            Ok(())
        }
    }
    let mut frame = context.cl_frame().map_err(|e| e.to_string())?;
    let template =
        cl::Template::parse("PGM\nSNDPGMMSG MSG('first')\nSNDPGMMSG MSG('must-not-run')\nENDPGM")
            .map_err(|e| format!("{e:?}"))?;
    let execution = context.execute_cl(&mut ProbeHost, &mut frame, &template, &[]);
    if STOP_PROBE.with(|value| {
        value
            .borrow()
            .as_ref()
            .is_some_and(|probe| probe.mode.ends_with("unwind"))
    }) {
        assert!(matches!(
            execution,
            Err(cl::ExecuteError::Host(cl::resource::Error::Stopped(_)))
        ));
        panic!("owned producer unwind after actual typed engine exit");
    }
    execution.map_err(|e| format!("{e:?}"))?;
    Err("Stopped producer must not accept output".into())
}
#[test]
fn typed_stop_receipt_from_actual_context_requires_intent_and_live_peer() {
    use crate::cancellation::end_ack::Signal;
    use std::sync::atomic::{AtomicBool, Ordering};
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            STOP_PROBE.with(|value| value.borrow_mut().take());
        }
    }
    for mode in [
        "owned",
        "owned-controlled",
        "owned-unwind",
        "owned-controlled-unwind",
        "owned-late-peer",
        "owned-controlled-late-deadline",
        "owned-late-outer",
        "absent",
        "peer",
        "peer-controlled",
    ] {
        let _restore = Restore;
        let (mut f, mut job, lock, program) = setup(SOURCE, false);
        let signal = Signal::new();
        let binding = signal.bind(f.session(0).resource_owner().unwrap());
        let cancelled = Arc::new(AtomicBool::new(false));
        let entered = Arc::new(AtomicBool::new(false));
        let (monitor, peer) = std::os::unix::net::UnixStream::pair().unwrap();
        STOP_PROBE.with(|value| {
            *value.borrow_mut() = Some(StopProbe {
                mode,
                signal: signal.clone(),
                cancelled: cancelled.clone(),
                peer: Some(peer),
                entered: entered.clone(),
            })
        });
        let result = crate::cancellation::peer(monitor, || {
            crate::cancellation::job_scope(cancelled, || {
                job.invoke(f.session_mut(0), &program, &["14".into()], lock)
            })
        });
        assert!(
            entered.load(Ordering::Acquire),
            "Actual CL Host effect must have run: {mode}"
        );
        assert!(
            result.is_err(),
            "Cancellation cannot accept producer output"
        );
        // Losing the caller after a real frame exit must veto that receipt
        // even after the transient cancellation binding has been restored.
        let refuse = || assert!(binding.take_engine_exit().is_none(), "{mode}");
        match mode {
            "owned-late-peer" => {
                let (monitor, caller) = std::os::unix::net::UnixStream::pair().unwrap();
                drop(caller);
                crate::cancellation::peer(monitor, refuse);
            }
            "owned-controlled-late-deadline" => {
                crate::cancellation::deadline(std::time::Duration::ZERO, refuse);
            }
            "owned-late-outer" => {
                crate::cancellation::scope(Arc::new(AtomicBool::new(true)), refuse);
            }
            _ => {}
        }
        let exit = binding.take_engine_exit();
        if matches!(mode, "owned" | "owned-controlled") {
            let exit = exit.expect("Actual Context frame exit must issue typed receipt");
            assert!(binding.take_engine_exit().is_none());
            assert!(Signal::new().accept(exit.clone()).is_none());
            assert!(signal.accept(exit).is_some());
        } else {
            assert!(
                exit.is_none(),
                "Missing intent, unwind, timeout or lost caller cannot acknowledge: {mode}"
            );
        }
        assert!(job.finish().unwrap().teardown.succeeded());
        assert!(f.session(0).database.is_none());
    }
}

#[test]
fn direct_delivery_keeps_the_original_deadline_after_execution_scope_ends() {
    let (mut f, mut job, lock) = prepared_direct("CL_REQUEST");
    let mut response = crate::cancellation::deadline(std::time::Duration::from_secs(2), || {
        call(
            &mut job,
            &mut f,
            &lock,
            "PGM(APP/CLJOB) PARM((3 (*INT 4)) (4 (*INT 4)))",
        )
    });
    assert!(response.succeeded(), "{}", response.message);
    std::thread::sleep(std::time::Duration::from_millis(2100));
    assert!(!crate::cancellation::requested());
    job.verify_cl_delivery(f.session_mut(0), &lock, None, &mut response);
    assert!(!response.succeeded() && response.message.contains("deadline"));
    assert!(response.tables.is_empty() && response.session.is_none());
    assert!(job.finish().unwrap().teardown.succeeded());
}
#[test]
fn direct_socket_write_is_bounded_restores_old_timeout_and_never_retries_partial_frames() {
    use std::time::{Duration, Instant};
    let (mut writer, _reader) = std::os::unix::net::UnixStream::pair().unwrap();
    let response = service::Response::status("CPF0000", "x".repeat(512 * 1024));
    writer
        .set_write_timeout(Some(Duration::from_millis(5)))
        .unwrap();
    let old = writer.write_timeout().unwrap();
    assert!(
        own_services::cl_job::write_candidate_response(
            &mut writer,
            &response,
            Some(Instant::now() + Duration::from_millis(200))
        )
        .is_err()
    );
    assert_eq!(writer.write_timeout().unwrap(), old);
    assert!(
        own_services::cl_job::write_candidate_response(
            &mut writer,
            &response,
            Some(Instant::now() - Duration::from_secs(1))
        )
        .is_err()
    );
    assert_eq!(writer.write_timeout().unwrap(), old);
}

#[test]
fn direct_ingress_consumes_the_anchors_actual_root_and_local_quotas() {
    for limits in [
        Limits {
            work: 1,
            calls: 64,
            depth: 8,
        },
        Limits {
            work: 2048,
            calls: 1,
            depth: 8,
        },
        Limits {
            work: 2048,
            calls: 64,
            depth: 1,
        },
    ] {
        observed();
        responses();
        let (mut f, mut job, lock) = prepared_limits("CL_REQUEST", limits);
        let reply = call(
            &mut job,
            &mut f,
            &lock,
            "PGM(APP/CLJOB) PARM((3 (*INT 4)) (4 (*INT 4)))",
        );
        assert!(!reply.succeeded(), "{}", reply.message);
        assert!(reply.tables.is_empty() && !reply.message.contains("[L400 SNDPGMMSG] pure"));
        assert!(observed().is_empty() && responses().is_empty());
        assert!(
            job.take_cl_delivery_deadline().is_some(),
            "An error must retain its transport deadline"
        );
        assert!(
            job.take_cl_delivery_deadline().is_none(),
            "A deadline is consumed once per response"
        );
        assert!(job.finish().unwrap().teardown.succeeded());
    }
}

#[test]
fn direct_ingress_pins_the_resolved_qtemp_target_without_reconstructing_its_physical_path() {
    let (mut f, mut job, lock) = prepared_direct("CL_REQUEST");
    let created = issue(
        &mut job,
        &mut f,
        &lock,
        "CRTCLPGM",
        "PGM(QTEMP/TEMPCL) SRCFILE(APP/CLSOURCE) SRCMBR(MAIN) L400CTX(*JOBPARM)",
    );
    assert!(created.succeeded(), "{}", created.message);
    let mut reply = call(
        &mut job,
        &mut f,
        &lock,
        "PGM(QTEMP/TEMPCL) PARM((3 (*INT 4)) (4 (*INT 4)))",
    );
    assert!(reply.succeeded(), "{}", reply.message);
    job.verify_cl_delivery(f.session_mut(0), &lock, None, &mut reply);
    assert!(reply.succeeded(), "{}", reply.message);
    assert!(job.finish().unwrap().teardown.succeeded());
}
