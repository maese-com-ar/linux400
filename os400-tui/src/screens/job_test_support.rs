//! Protocol fixtures for failure and identity transitions, without global env.
use crate::SessionContext;
use l400::scheduler::JobState;
use l400::service::{PROTOCOL_VERSION, Request, Response, ResultTable, read_frame, write_frame};
use std::os::unix::net::{UnixListener, UnixStream};

pub(crate) fn job(number: u64, state: JobState, pid: Option<u32>) -> l400::service::JobView {
    l400::service::JobView {
        number,
        name: "TEST".into(),
        user: "USER".into(),
        uid: 1001,
        state,
        queue: "QBATCH".into(),
        subsystem: "QBATCHSBS".into(),
        command: "CALL PGM(QGPL/P)".into(),
        process_id: pid,
        result: None,
        observation: None,
        sample: None,
        execution_seconds: None,
        database_context: None,
        priority: None,
    }
}
pub(crate) fn status(code: &str, message: &str) -> Response {
    Response {
        version: PROTOCOL_VERSION,
        code: code.into(),
        message: message.into(),
        session: None,
        tables: vec![],
    }
}
pub(crate) fn rows(jobs: &[l400::service::JobView]) -> Response {
    Response {
        tables: vec![ResultTable {
            columns: [
                "NUMBER",
                "NAME",
                "USER",
                "UID",
                "STATUS",
                "JOBQ",
                "PID",
                "RESULT",
                "SUBSYSTEM",
                "COMMAND",
                "STATE",
            ]
            .into_iter()
            .map(String::from)
            .collect(),
            rows: jobs
                .iter()
                .map(|job| {
                    vec![
                        Some(job.number.to_string()),
                        Some(job.name.clone()),
                        Some(job.user.clone()),
                        Some(job.uid.to_string()),
                        Some(job.state.to_string()),
                        Some(job.queue.clone()),
                        job.process_id.map(|pid| pid.to_string()),
                        job.result.clone(),
                        Some(job.subsystem.clone()),
                        Some(job.command.clone()),
                        Some(format!("{:?}", job.state)),
                    ]
                })
                .collect(),
        }],
        ..status("CPF0000", "jobs")
    }
}
pub(crate) fn server(
    responses: Vec<Response>,
) -> (
    tempfile::TempDir,
    SessionContext,
    std::thread::JoinHandle<Vec<Request>>,
) {
    server_with_optional_response(responses.into_iter().map(Some).collect())
}

pub(super) fn server_with_optional_response(
    responses: Vec<Option<Response>>,
) -> (
    tempfile::TempDir,
    SessionContext,
    std::thread::JoinHandle<Vec<Request>>,
) {
    connected_server(move |stream| {
        let mut requests = vec![];
        for response in responses {
            requests.push(read_frame(stream).unwrap());
            let Some(response) = response else {
                break;
            };
            write_frame(stream, &response).unwrap();
        }
        requests
    })
}

/// Record every request until the screen drops its connection, including an
/// unexpected control after a refreshed view. Time and request count are bounded.
pub(super) fn server_until_disconnect(
    mut respond: impl FnMut(&Request) -> Response + Send + 'static,
) -> (
    tempfile::TempDir,
    SessionContext,
    std::thread::JoinHandle<Vec<Request>>,
) {
    connected_server(move |stream| {
        let mut requests = vec![];
        loop {
            let request = match read_frame(stream) {
                Ok(request) => request,
                Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => break,
                Err(error) => panic!("Job view protocol failed: {error}"),
            };
            assert!(requests.len() < 16, "Unexpected repeated job requests");
            let response = respond(&request);
            requests.push(request);
            write_frame(stream, &response).unwrap();
        }
        requests
    })
}

fn connected_server(
    handler: impl FnOnce(&mut UnixStream) -> Vec<Request> + Send + 'static,
) -> (
    tempfile::TempDir,
    SessionContext,
    std::thread::JoinHandle<Vec<Request>>,
) {
    let root = tempfile::tempdir().unwrap();
    let socket = root.path().join("runtime.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    listener.set_nonblocking(true).unwrap();
    let worker = std::thread::spawn(move || {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        let mut stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    assert!(
                        std::time::Instant::now() < deadline,
                        "Job view did not use runtime"
                    );
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                Err(error) => panic!("{error}"),
            }
        };
        stream
            .set_read_timeout(Some(std::time::Duration::from_secs(3)))
            .unwrap();
        handler(&mut stream)
    });
    (root, SessionContext::with_runtime(700100, socket), worker)
}
