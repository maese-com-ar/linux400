use l400::service::{
    Client, MAX_FRAME, PROTOCOL_VERSION, Request, Response, read_frame, write_frame,
};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

struct Runtime {
    _directory: tempfile::TempDir,
    root: PathBuf,
    socket: PathBuf,
    child: Child,
}

impl Runtime {
    fn start() -> Self {
        Self::start_with_bootstrap(false)
    }

    fn start_source() -> Self {
        Self::start_with_bootstrap(true)
    }

    fn start_with_bootstrap(source_catalog: bool) -> Self {
        let directory = tempfile::tempdir().unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(directory.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        let root = directory.path().join("root");
        std::fs::create_dir(&root).unwrap();
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700)).unwrap();
        l400::object::create_library(&root, "QGPL").unwrap();
        l400::object::create_library(&root, "QSYS").unwrap();
        if source_catalog {
            l400::bootstrap::bootstrap_l400_root(&root).unwrap();
        }
        let socket = directory.path().join("runtime.sock");
        let mut child = Command::new(env!("CARGO_BIN_EXE_l400-runtime"))
            .args([
                "--root",
                root.to_str().unwrap(),
                "--socket",
                socket.to_str().unwrap(),
            ])
            .env("L400_USER", "IMPOSTOR")
            .env("L400_GROUPS", "IMPOSTOR")
            .env("L400_ROOT", "/nonexistent/forged")
            .env("L400_CURLIB", "FORGED")
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let mut ready = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut ready)
            .unwrap();
        assert!(ready.contains("runtime ready"), "{ready}");
        Self {
            _directory: directory,
            root,
            socket,
            child,
        }
    }

    fn crash_and_restart(&mut self) {
        self.child.kill().unwrap();
        self.child.wait().unwrap();
        self.child = Command::new(env!("CARGO_BIN_EXE_l400-runtime"))
            .args([
                "--root",
                self.root.to_str().unwrap(),
                "--socket",
                self.socket.to_str().unwrap(),
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let mut ready = String::new();
        BufReader::new(self.child.stdout.take().unwrap())
            .read_line(&mut ready)
            .unwrap();
        assert!(
            ready.contains("runtime ready"),
            "{ready}; interactive entries: {:?}",
            std::fs::read_dir(self.root.join(".interactive-logs")).map(|entries| entries
                .filter_map(Result::ok)
                .map(|entry| entry.file_name())
                .collect::<Vec<_>>())
        );
    }

    fn connect(&self) -> Client {
        Client::connect(&self.socket).unwrap()
    }

    fn command(&self, source: &str) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_l400-session"));
        command.args([
            "--socket",
            self.socket.to_str().unwrap(),
            "--json",
            "--command",
            source,
        ]);
        command
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        if self.child.try_wait().unwrap().is_some() {
            return;
        }
        unsafe {
            libc::kill(self.child.id() as i32, libc::SIGTERM);
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if self.child.try_wait().unwrap().is_some() {
                return;
            }
            if Instant::now() >= deadline {
                let _ = self.child.kill();
                let _ = self.child.wait();
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

fn call(client: &mut Client, source: &str) -> Response {
    let tokens = l400::cl::tokenize(source).unwrap();
    client.command(&tokens[0], &tokens[1..]).unwrap()
}

fn identity(path: &Path) -> (u64, u64) {
    let metadata = path.symlink_metadata().unwrap();
    assert!(!metadata.is_symlink());
    (metadata.dev(), metadata.ino())
}

fn qtemp_namespaces(runtime: &Runtime) -> std::collections::BTreeMap<PathBuf, (u64, u64)> {
    std::fs::read_dir(runtime.root.join(".jobs"))
        .unwrap()
        .map(|entry| {
            let path = entry.unwrap().path().join("QTEMP");
            let id = identity(&path);
            (path, id)
        })
        .collect()
}

#[test]
fn signoff_retires_only_the_owned_job_and_cannot_reopen_its_channel() {
    use l400::service::RuntimeSession;
    let runtime = Runtime::start_source();
    let mut owner = RuntimeSession::new(&runtime.socket);
    let mut other = runtime.connect();
    let first = owner.command("SESSION", &[]).unwrap().session.unwrap();
    let second = call(&mut other, "SESSION").session.unwrap();
    let jobs = runtime.root.join(".jobs");
    let path = jobs.join(&first.job_id);
    let sibling = jobs.join(&second.job_id);
    let before = identity(&sibling);
    assert!(
        !owner
            .command("SIGNOFF", &[format!("JOB({})", second.job_id)])
            .unwrap()
            .succeeded()
    );
    assert!(path.join("QTEMP").is_dir());
    owner.sign_off().unwrap();
    assert!(!path.try_exists().unwrap());
    assert_eq!(identity(&sibling), before);
    assert!(owner.command("SESSION", &[]).is_err());
    assert!(call(&mut other, "SIGNOFF").succeeded());
    assert!(!sibling.try_exists().unwrap());
}

#[test]
fn signoff_retires_only_issued_private_objects_and_updated_source_generations() {
    let runtime = Runtime::start_source();
    let mut owner = runtime.connect();
    let mut other = runtime.connect();
    let job = call(&mut owner, "SESSION").session.unwrap().job_id;
    let sibling = call(&mut other, "SESSION").session.unwrap().job_id;
    for client in [&mut owner, &mut other] {
        for command in [
            "CRTDTAARA DTAARA(QTEMP/STATUS) TYPE(*CHAR) LEN(8) VALUE(FIRST)",
            "CHGDTAARA DTAARA(QTEMP/STATUS) VALUE(SECOND)",
            "CRTMSGF MSGF(QTEMP/MESSAGES)",
            "ADDMSGD MSGF(QTEMP/MESSAGES) MSGID(TMP0001) MSGTYPE(*INFO) MSG(OK)",
            "CRTSRCPF FILE(QTEMP/SOURCES)",
            "ADDPFM FILE(QTEMP/SOURCES) MBR(TEMP.CLP)",
        ] {
            let response = call(client, command);
            assert!(response.succeeded(), "{command}: {}", response.message);
        }
    }
    let revision = source_document(&mut owner, "QTEMP/SOURCES", "TEMP.CLP", None).tables[0].rows[0]
        [1]
    .clone()
    .unwrap();
    assert!(
        source_document(
            &mut owner,
            "QTEMP/SOURCES",
            "TEMP.CLP",
            Some(("PGM\nENDPGM\n", &revision))
        )
        .succeeded()
    );
    let jobs = runtime.root.join(".jobs");
    let protected = jobs.join(&sibling).join("QTEMP/STATUS");
    let before = identity(&protected);
    let response = call(&mut owner, "SIGNOFF");
    assert!(response.succeeded(), "{}", response.message);
    assert!(!jobs.join(job).try_exists().unwrap());
    assert_eq!(identity(&protected), before);
    assert!(
        call(&mut other, "DSPDTAARA DTAARA(QTEMP/STATUS)")
            .message
            .contains("SECOND")
    );
    assert!(call(&mut other, "SIGNOFF").succeeded());
    assert!(!jobs.join(sibling).try_exists().unwrap());
}

#[test]
fn signoff_keeps_all_publications_if_even_one_member_is_unverified() {
    let runtime = Runtime::start_source();
    for variant in [
        "foreign", "renamed", "extra", "hardlink", "link", "changed", "retagged",
    ] {
        let mut owner = runtime.connect();
        let job = call(&mut owner, "SESSION").session.unwrap().job_id;
        for command in [
            "CRTDTAARA DTAARA(QTEMP/KEEP) TYPE(*CHAR) LEN(8) VALUE(SAFE)",
            "CRTSRCPF FILE(QTEMP/SOURCES)",
            "ADDPFM FILE(QTEMP/SOURCES) MBR(TEMP.CLP)",
        ] {
            let result = call(&mut owner, command);
            assert!(result.succeeded(), "{}", result.message);
        }
        let temp = runtime.root.join(".jobs").join(job).join("QTEMP");
        let before = identity(&temp.join("KEEP"));
        let member = temp.join("SOURCES/TEMP.CLP");
        let extra = temp.join("SOURCES/OTHER.CLP");
        let outside = runtime.root.join(format!("outside-{variant}"));
        match variant {
            "foreign" => {
                std::fs::rename(&member, &outside).unwrap();
                std::fs::write(&member, b"replacement").unwrap();
                xattr::set(&member, "user.l400.srctype", b"CLP").unwrap();
            }
            "renamed" => std::fs::rename(&member, &extra).unwrap(),
            "extra" => std::fs::write(&extra, b"unpublished").unwrap(),
            "hardlink" => std::fs::hard_link(&member, &outside).unwrap(),
            "link" => std::os::unix::fs::symlink(&member, &extra).unwrap(),
            "changed" => std::fs::write(&member, b"unexpected edit").unwrap(),
            "retagged" => xattr::set(temp.join("KEEP"), "user.l400.objtype", b"*PGM").unwrap(),
            _ => unreachable!(),
        }
        assert!(!call(&mut owner, "SIGNOFF").succeeded(), "{variant}");
        assert_eq!(identity(&temp.join("KEEP")), before);
        assert!(member.exists() || extra.exists());
    }
}

#[test]
fn signoff_keeps_the_complete_job_if_its_publication_limit_was_exceeded() {
    let runtime = Runtime::start_source();
    let mut owner = runtime.connect();
    let job = call(&mut owner, "SESSION").session.unwrap().job_id;
    for i in 0..65 {
        let result = call(
            &mut owner,
            &format!("CRTDTAARA DTAARA(QTEMP/ITEM{i}) TYPE(*CHAR) LEN(1) VALUE(X)"),
        );
        assert!(result.succeeded(), "{}", result.message);
    }
    let temp = runtime.root.join(".jobs").join(job).join("QTEMP");
    let before = identity(&temp);
    assert!(!call(&mut owner, "SIGNOFF").succeeded());
    assert_eq!(identity(&temp), before);
    assert_eq!(std::fs::read_dir(&temp).unwrap().count(), 65);
}

#[test]
fn signoff_never_follows_replaced_directories_or_discards_untracked_content() {
    let runtime = Runtime::start_source();
    for variant in ["file", "symlink", "replacement", "tag", "job"] {
        let mut owner = runtime.connect();
        let first = call(&mut owner, "SESSION").session.unwrap();
        let path = runtime.root.join(".jobs").join(&first.job_id);
        let temp = path.join("QTEMP");
        let saved = runtime.root.join(format!("original-{variant}"));
        let marker = temp.join("orphan");
        let original = identity(&temp);
        match variant {
            "file" => std::fs::write(&marker, b"keep").unwrap(),
            "symlink" | "replacement" => {
                std::fs::rename(&temp, &saved).unwrap();
                if variant == "symlink" {
                    std::os::unix::fs::symlink(&saved, &temp).unwrap();
                } else {
                    std::fs::create_dir(&temp).unwrap();
                    l400::catalog_object(&temp, "*LIB", None, None).unwrap();
                }
            }
            "tag" => xattr::set(&temp, l400::object::L400_ID_ATTR, b"invalid").unwrap(),
            _ => {
                std::fs::rename(&path, &saved).unwrap();
                std::fs::create_dir(&path).unwrap();
                std::fs::create_dir(&temp).unwrap();
            }
        }
        let result = call(&mut owner, "SIGNOFF");
        assert!(!result.succeeded(), "{variant}");
        assert!(temp.try_exists().unwrap(), "{variant}");
        match variant {
            "file" => assert_eq!(std::fs::read(marker).unwrap(), b"keep"),
            "symlink" | "replacement" => assert_eq!(identity(&saved), original),
            "job" => assert_eq!(identity(&saved.join("QTEMP")), original),
            _ => assert_eq!(identity(&temp), original),
        }
    }
}

#[test]
fn sessions_have_kernel_identity_private_qtemp_and_independent_library_context() {
    let runtime = Runtime::start();
    let mut first = runtime.connect();
    let mut second = runtime.connect();
    let first_info = call(&mut first, "SESSION").session.unwrap();
    let second_info = call(&mut second, "SESSION").session.unwrap();
    assert_eq!(first_info.uid, unsafe { libc::geteuid() });
    assert_eq!(first_info.profile, l400::identity::current_profile());
    assert_ne!(first_info.job_id, second_info.job_id);
    assert!(call(&mut first, "CRTPF FILE(QTEMP/PRIVATE)").succeeded());
    assert!(call(&mut first, "WRTPFM FILE(QTEMP/PRIVATE) KEY(A) DATA(one)").succeeded());
    assert!(!call(&mut second, "DSPPFM FILE(QTEMP/PRIVATE)").succeeded());
    assert!(call(&mut second, "CRTPF FILE(QTEMP/PRIVATE)").succeeded());
    assert!(call(&mut second, "WRTPFM FILE(QTEMP/PRIVATE) KEY(A) DATA(two)").succeeded());
    assert!(
        call(&mut first, "DSPPFM FILE(QTEMP/PRIVATE)")
            .message
            .contains("one")
    );
    assert!(
        call(&mut second, "DSPPFM FILE(QTEMP/PRIVATE)")
            .message
            .contains("two")
    );
    assert!(call(&mut first, "CHGCURLIB LIB(QTEMP)").succeeded());
    assert!(
        call(&mut first, "DSPPFM FILE(PRIVATE)")
            .message
            .contains("one")
    );
    let selected = call(&mut first, "STRSQL SELECT KEY, DATA FROM PRIVATE");
    assert!(selected.succeeded(), "{}", selected.message);
    assert!(selected.message.contains("one"));
    assert!(
        call(
            &mut first,
            "STRSQL UPDATE PRIVATE SET DATA='sql' WHERE KEY='A'"
        )
        .succeeded()
    );
    assert!(
        call(&mut first, "DSPPFM FILE(PRIVATE)")
            .message
            .contains("sql")
    );
    assert_eq!(
        call(&mut second, "SESSION")
            .session
            .unwrap()
            .current_library,
        "QGPL"
    );
    assert!(!runtime.root.join("QTEMP").exists());
    let namespaces = qtemp_namespaces(&runtime);
    let private = runtime
        .root
        .join(".jobs")
        .join(&first_info.job_id)
        .join("QTEMP/PRIVATE");
    let private_id = identity(&private);
    let log = runtime
        .root
        .join(".interactive-logs")
        .join(format!("{}.json", first_info.job_id));
    drop(first);
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let history: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&log).unwrap()).unwrap();
        if history["closure"] == true {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "no clean session closure observed"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(qtemp_namespaces(&runtime), namespaces);
    assert_eq!(identity(&private), private_id);
    assert!(
        call(&mut second, "DSPPFM FILE(QTEMP/PRIVATE)")
            .message
            .contains("two")
    );
    let mut replacement = runtime.connect();
    assert!(!call(&mut replacement, "DSPPFM FILE(QTEMP/PRIVATE)").succeeded());
}

#[test]
fn independent_processes_share_a_queue_and_wait_without_storage_lock_conflicts() {
    let runtime = Runtime::start();
    let mut setup = runtime.connect();
    assert!(call(&mut setup, "CRTDTAQ DTAQ(QGPL/REQUESTS)").succeeded());
    let mut receiver = runtime
        .command("RCVDTAQ DTAQ(QGPL/REQUESTS) WAIT(2)")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_millis(100));
    assert!(receiver.try_wait().unwrap().is_none());
    let sent = runtime
        .command("SNDDTAQ DTAQ(QGPL/REQUESTS) MSG('from another process')")
        .output()
        .unwrap();
    assert!(
        sent.status.success(),
        "{} {}",
        String::from_utf8_lossy(&sent.stdout),
        String::from_utf8_lossy(&sent.stderr)
    );
    let received = receiver.wait_with_output().unwrap();
    assert!(
        received.status.success(),
        "{} {}",
        String::from_utf8_lossy(&received.stdout),
        String::from_utf8_lossy(&received.stderr)
    );
    let response: Response = serde_json::from_slice(&received.stdout).unwrap();
    assert_eq!(response.message, "from another process");
    assert!(!call(&mut setup, "RCVDTAQ DTAQ(QGPL/REQUESTS) WAIT(0)").succeeded());
}

#[test]
fn untrusted_protocol_fields_and_oversized_frames_are_rejected_without_killing_service() {
    let runtime = Runtime::start();
    for invalid in [
        serde_json::json!({"version":1,"command":"SESSION","arguments":[],"profile":"QSECOFR"}),
        serde_json::json!({"version":1,"command":"SESSION","arguments":[],"uid":0}),
        serde_json::json!({"version":1,"command":"SESSION","arguments":[],"root":"/"}),
    ] {
        let mut stream = UnixStream::connect(&runtime.socket).unwrap();
        write_frame(&mut stream, &invalid).unwrap();
        let response: Response = read_frame(&mut stream).unwrap();
        assert!(!response.succeeded());
    }
    let mut stream = UnixStream::connect(&runtime.socket).unwrap();
    stream
        .write_all(&((MAX_FRAME + 1) as u32).to_be_bytes())
        .unwrap();
    assert!(!read_frame::<Response>(&mut stream).unwrap().succeeded());
    let mut stream = UnixStream::connect(&runtime.socket).unwrap();
    write_frame(
        &mut stream,
        &Request {
            structured: false,
            version: PROTOCOL_VERSION + 1,
            command: "CRTPF".into(),
            arguments: vec!["FILE(QGPL/BAD)".into()],
        },
    )
    .unwrap();
    assert!(!read_frame::<Response>(&mut stream).unwrap().succeeded());
    assert!(!runtime.root.join("QGPL/BAD").exists());
    let mut client = runtime.connect();
    for query in [
        "STRSQL SELECT KEY FROM ı",
        "STRSQL CREATE TABLE BAD ) (",
        "STRSQL UPDATE T SET DATA='ı",
    ] {
        assert!(
            !client
                .command("STRSQL", &[query.trim_start_matches("STRSQL ").to_string()])
                .unwrap()
                .succeeded()
        );
    }
    assert!(call(&mut runtime.connect(), "SESSION").succeeded());
}

#[test]
fn a_second_service_cannot_open_the_same_data_root() {
    let runtime = Runtime::start();
    let output = Command::new(env!("CARGO_BIN_EXE_l400-runtime"))
        .args([
            "--root",
            runtime.root.to_str().unwrap(),
            "--socket",
            runtime.socket.with_extension("other").to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(call(&mut runtime.connect(), "SESSION").succeeded());
}

#[test]
fn restart_preserves_isolated_qtemp_and_confirmed_queue_data() {
    let mut runtime = Runtime::start();
    let mut client = runtime.connect();
    let job = call(&mut client, "SESSION").session.unwrap().job_id;
    assert!(call(&mut client, "CRTDTAQ DTAQ(QTEMP/PRIVATE)").succeeded());
    assert!(call(&mut client, "CRTDTAQ DTAQ(QGPL/PERSIST)").succeeded());
    assert!(call(&mut client, "SNDDTAQ DTAQ(QGPL/PERSIST) MSG(confirmed)").succeeded());
    let namespaces = qtemp_namespaces(&runtime);
    let private = runtime.root.join(".jobs").join(&job).join("QTEMP/PRIVATE");
    let private_id = identity(&private);
    runtime.crash_and_restart();
    assert!(client.command("SESSION", &[]).is_err());
    assert_eq!(qtemp_namespaces(&runtime), namespaces);
    assert_eq!(identity(&private), private_id);
    let mut new_client = runtime.connect();
    assert_ne!(
        call(&mut new_client, "SESSION").session.unwrap().job_id,
        job
    );
    assert_eq!(
        call(&mut new_client, "RCVDTAQ DTAQ(QGPL/PERSIST)").message,
        "confirmed"
    );
    assert!(!call(&mut new_client, "DSPDTAQ DTAQ(QTEMP/PRIVATE)").succeeded());
}

#[test]
fn restart_ignores_private_interactive_history_temporaries_without_replacing_committed_state() {
    use std::os::unix::fs::OpenOptionsExt;

    let mut runtime = Runtime::start();
    let mut client = runtime.connect();
    let job = call(&mut client, "SESSION").session.unwrap().job_id;
    assert!(call(&mut client, "CRTDTAQ DTAQ(QGPL/PERSIST)").succeeded());
    assert!(call(&mut client, "SNDDTAQ DTAQ(QGPL/PERSIST) MSG(confirmed)").succeeded());

    // Keep the client connected so no session closure races the simulated crash.
    let directory = runtime.root.join(".interactive-logs");
    let header = directory.join(format!("{job}.json"));
    let committed = std::fs::read(&header).unwrap();
    let pid = runtime.child.id();
    let truncated = b"{\"version\":";
    let pending = ["l400", "history-page"].map(|prefix| {
        let path = directory.join(format!(".{prefix}-{pid}-31.tmp"));
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .unwrap();
        file.write_all(truncated).unwrap();
        file.sync_all().unwrap();
        (identity(&path), path)
    });

    runtime.crash_and_restart();
    let mut next = runtime.connect();
    assert_ne!(call(&mut next, "SESSION").session.unwrap().job_id, job);
    assert_eq!(
        call(&mut next, "RCVDTAQ DTAQ(QGPL/PERSIST)").message,
        "confirmed"
    );
    assert_eq!(std::fs::read(header).unwrap(), committed);
    for (original, path) in pending {
        assert_eq!(identity(&path), original);
        let metadata = path.symlink_metadata().unwrap();
        assert_eq!(metadata.mode() & 0o777, 0o600);
        assert_eq!(metadata.len(), truncated.len() as u64);
    }
}

#[test]
fn persistent_client_does_not_reconnect_or_replay_after_transport_failure() {
    let mut runtime = Runtime::start();
    let mut client = l400::service::RuntimeSession::new(runtime.socket.clone());
    let original = client.command("SESSION", &[]).unwrap().session.unwrap();
    runtime.crash_and_restart();
    assert!(
        client
            .command("CRTPF", &["FILE(QGPL/NOREPLAY)".into()])
            .is_err()
    );
    assert!(client.command("SESSION", &[]).is_err());
    assert!(!runtime.root.join("QGPL/NOREPLAY").exists());
    let mut replacement = l400::service::RuntimeSession::new(runtime.socket.clone());
    let replacement = replacement
        .command("SESSION", &[])
        .unwrap()
        .session
        .unwrap();
    assert_ne!(original.job_id, replacement.job_id);
}

#[test]
fn library_commands_update_only_the_authenticated_session_and_reject_invalid_lists() {
    let runtime = Runtime::start();
    let mut first = runtime.connect();
    let mut second = runtime.connect();
    assert!(call(&mut first, "CHGLIBL LIBL(QSYS QTEMP)").succeeded());
    let first_info = call(&mut first, "DSPLIBL").session.unwrap();
    assert_eq!(first_info.library_list, ["QSYS", "QTEMP"]);
    assert_eq!(
        call(&mut second, "DSPLIBL").session.unwrap().library_list,
        ["QTEMP", "QGPL", "QSYS"]
    );
    assert!(!call(&mut first, "CHGLIBL LIBL(QSYS MISSING)").succeeded());
    assert_eq!(
        call(&mut first, "DSPLIBL").session.unwrap().library_list,
        first_info.library_list
    );
    assert!(call(&mut first, "ADDLIBLE LIB(QGPL) POSITION(*LAST)").succeeded());
    assert!(call(&mut first, "RMVLIBLE LIB(QSYS)").succeeded());
    assert!(call(&mut first, "CHGCURLIB CURLIB(QTEMP)").succeeded());
    assert!(!call(&mut first, "CHGCURLIB LIB(QSYS) CURLIB(QGPL)").succeeded());
    assert_eq!(
        call(&mut first, "SESSION").session.unwrap().current_library,
        "QTEMP"
    );
}

#[test]
fn one_shot_clients_close_their_own_job_and_preserve_the_original_result() {
    let runtime = Runtime::start_source();
    let jobs = runtime.root.join(".jobs");
    let mut other = runtime.connect();
    let id = call(&mut other, "SESSION").session.unwrap().job_id;
    let before = identity(&jobs.join(&id));
    for success in [true, false] {
        let command = if success {
            "CRTDTAARA DTAARA(QTEMP/ITEM) TYPE(*CHAR) LEN(4) VALUE(AB)"
        } else {
            "DSPDTAARA DTAARA(QTEMP/MISSING)"
        };
        let record = runtime.command(command).output().unwrap();
        assert_eq!(record.status.success(), success);
        let response: Response = serde_json::from_slice(&record.stdout).unwrap();
        assert_eq!(response.succeeded(), success);
        assert!(
            record.stderr.is_empty(),
            "{:?}",
            String::from_utf8_lossy(&record.stderr)
        );
        let output = Command::new(env!("CARGO_BIN_EXE_l400cmd"))
            .args(command.split_whitespace())
            .env_remove("L400_RUNTIME_FD")
            .env("L400_RUNTIME_SOCKET", &runtime.socket)
            .output()
            .unwrap();
        assert_eq!(output.status.success(), success);
        assert!(!String::from_utf8_lossy(&output.stdout).contains("Signed off"));
        assert!(
            output.stderr.is_empty(),
            "{:?}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(std::fs::read_dir(&jobs).unwrap().count(), 1);
        assert_eq!(identity(&jobs.join(&id)), before);
    }
    assert!(call(&mut other, "SIGNOFF").succeeded());
}

#[test]
fn configured_cli_fails_closed_when_service_is_unavailable() {
    let runtime = Runtime::start();
    let output = Command::new(env!("CARGO_BIN_EXE_l400cmd"))
        .args(["CRTLIB", "LIB(NOFALLBACK)"])
        .env("L400_ROOT", &runtime.root)
        .env("L400_RUNTIME_SOCKET", runtime.root.join("missing.sock"))
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(!runtime.root.join("NOFALLBACK").exists());
    let output = Command::new(env!("CARGO_BIN_EXE_l400cmd"))
        .args(["CRTPF", "FILE(QGPL/REMOTE)"])
        .env("L400_ROOT", "/nonexistent/forged")
        .env("L400_RUNTIME_SOCKET", &runtime.socket)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(runtime.root.join("QGPL/REMOTE").exists());
}

#[test]
fn catalog_without_database_resolves_libraries_and_private_job_objects() {
    let runtime = Runtime::start();
    l400::object::create_object_with_metadata(
        &runtime.root.join("QGPL"),
        "VISIBLE",
        "*PGM",
        Some("CL"),
        Some("catalog evidence"),
    )
    .unwrap();
    let mut first = runtime.connect();
    let mut second = runtime.connect();
    let listed = first
        .command_with_format("WRKOBJ", &["OBJ(QGPL/VIS*)".into()], true)
        .unwrap();
    assert!(listed.succeeded(), "{listed:?}");
    assert_eq!(listed.tables[0].rows.len(), 1);
    assert_eq!(listed.tables[0].rows[0][10].as_deref(), Some("filesystem"));
    assert!(call(&mut first, "DSPOBJD OBJ(QSYS/QGPL) OBJTYPE(*LIB)").succeeded());
    assert!(call(&mut first, "WRKLIB LIB(*LIBL)").succeeded());
    assert!(call(&mut first, "CRTPF FILE(QTEMP/PRIVATE)").succeeded());
    assert!(call(&mut first, "DSPOBJD OBJ(QTEMP/PRIVATE)").succeeded());
    assert!(!call(&mut second, "DSPOBJD OBJ(QTEMP/PRIVATE)").succeeded());
    let own = call(&mut first, "WRKOBJ OBJ(*LIBL/PRIVATE)");
    assert!(own.succeeded() && own.message.contains("PRIVATE"));
    assert!(call(&mut first, "CHGOBJD OBJ(QGPL/VISIBLE) TEXT(changed)").succeeded());
    assert_eq!(
        l400::object::describe_object(&runtime.root.join("QGPL/VISIBLE"))
            .unwrap()
            .text
            .as_deref(),
        Some("changed")
    );
    assert!(!call(&mut first, "DLTOBJ OBJ(QGPL/*ALL) CONFIRM(*YES)").succeeded());
    assert!(!call(&mut first, "DSPOBJD OBJ(QGPL/../VISIBLE)").succeeded());
}

#[test]
fn filesystem_catalog_operations_preserve_identity_and_queue_contents() {
    let mut runtime = Runtime::start();
    let mut client = runtime.connect();
    assert!(
        call(
            &mut client,
            "CRTLIB LIB(APPLIB) TEXT('Application O''Brien')"
        )
        .succeeded()
    );
    let library = call(&mut client, "DSPOBJD OBJ(QSYS/APPLIB) OBJTYPE(*LIB)");
    assert!(library.succeeded() && library.message.contains("Application O'Brien"));
    assert!(!call(&mut client, "CRTLIB LIB(APPLIB)").succeeded());
    assert!(!call(&mut client, "CRTLIB LIB(QTEMP)").succeeded());
    assert!(call(&mut client, "CRTDTAQ DTAQ(APPLIB/QUEUE)").succeeded());
    assert!(call(&mut client, "SNDDTAQ DTAQ(APPLIB/QUEUE) MSG(persisted)").succeeded());
    let before = l400::service::Client::command_with_format(
        &mut client,
        "DSPOBJD",
        &["OBJ(APPLIB/QUEUE)".into()],
        true,
    )
    .unwrap()
    .tables[0]
        .rows[0][11]
        .clone()
        .unwrap();
    assert!(
        call(
            &mut client,
            &format!("RNMOBJ OBJ(APPLIB/QUEUE) NEWNAME(RENAMED) OBJID({before})")
        )
        .succeeded()
    );
    let after = client
        .command_with_format("DSPOBJD", &["OBJ(APPLIB/RENAMED)".into()], true)
        .unwrap()
        .tables[0]
        .rows[0][11]
        .clone()
        .unwrap();
    assert_eq!(before, after);
    assert!(
        call(&mut client, "RCVDTAQ DTAQ(APPLIB/RENAMED) WAIT(0)")
            .message
            .contains("persisted")
    );
    assert!(call(&mut client, "CHGOBJD OBJ(APPLIB/RENAMED) TEXT(updated)").succeeded());
    drop(client);
    runtime.crash_and_restart();
    let mut client = runtime.connect();
    assert!(
        call(&mut client, "DSPOBJD OBJ(APPLIB/RENAMED)")
            .message
            .contains("updated")
    );
    assert!(
        call(
            &mut client,
            &format!("DLTOBJ OBJ(APPLIB/RENAMED) OBJID({before}) CONFIRM(*YES)")
        )
        .succeeded()
    );
    assert!(call(&mut client, "CRTDTAQ DTAQ(APPLIB/RENAMED)").succeeded());
    assert!(
        !call(
            &mut client,
            &format!("DLTOBJ OBJ(APPLIB/RENAMED) OBJID({before}) CONFIRM(*YES)")
        )
        .succeeded()
    );
    assert!(call(&mut client, "DSPOBJD OBJ(APPLIB/RENAMED)").succeeded());
    assert!(
        std::fs::read_dir(runtime.root.join(".catalog-audit"))
            .unwrap()
            .count()
            >= 4
    );
}

#[test]
fn waiting_queue_operation_prevents_namespace_changes_without_blocking_senders() {
    let runtime = Runtime::start();
    let mut admin = runtime.connect();
    assert!(call(&mut admin, "CRTDTAQ DTAQ(QGPL/WAITQ)").succeeded());
    let mut receiver = runtime.connect();
    // Complete authentication/QTEMP setup before testing the operation lock.
    assert!(call(&mut receiver, "SESSION").succeeded());
    let waiting =
        std::thread::spawn(move || call(&mut receiver, "RCVDTAQ DTAQ(QGPL/WAITQ) WAIT(5)"));
    // Poll the externally visible busy decision rather than assuming scheduling.
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let response = call(&mut admin, "CHGOBJD OBJ(QGPL/WAITQ) TEXT(waiting)");
        if response.code == "CPF3202" {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "receiver did not hold object use; last response: {response:?}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        call(&mut admin, "RNMOBJ OBJ(QGPL/WAITQ) NEWNAME(MOVED)").code,
        "CPF3202"
    );
    assert!(call(&mut admin, "SNDDTAQ DTAQ(QGPL/WAITQ) MSG(released)").succeeded());
    assert!(waiting.join().unwrap().message.contains("released"));
    assert!(call(&mut admin, "RNMOBJ OBJ(QGPL/WAITQ) NEWNAME(MOVED)").succeeded());
}

#[test]
fn pending_metadata_blocks_commands_and_restart_without_replay_or_deletion() {
    let mut runtime = Runtime::start();
    let path = l400::object::create_object_with_metadata(
        &runtime.root.join("QGPL"),
        "RECOVERY",
        "*PGM",
        Some("CL"),
        Some("before"),
    )
    .unwrap();
    let metadata = std::fs::metadata(&path).unwrap();
    let id = "0123456789abcdef0123456789abcdef";
    let operation = serde_json::json!({"version":1,"id":id,"actor_uid":unsafe{libc::geteuid()},"profile":l400::identity::current_profile(),"job":"interrupted","command":"CHGOBJD","recorded_at":1,"next":0,"actions":[{"action":"Attributes","path":"QGPL/RECOVERY","identity":{"device":metadata.dev(),"inode":metadata.ino()},"values":{"user.l400.text":b"recovered".to_vec()},"before":{"user.l400.text":b"before".to_vec()}}]});
    let pending = runtime
        .root
        .join(".catalog-pending")
        .join(format!("{id}.json"));
    let payload = serde_json::to_vec(&operation).unwrap();
    l400::persistence::atomic_write(&pending, &payload, 0o600).unwrap();
    let pending_id = identity(&pending);
    let socket_id = identity(&runtime.socket);
    let mut client = runtime.connect();
    for (command, code) in [
        ("DSPOBJD OBJ(QGPL/RECOVERY)", "CPF9898"),
        ("CHGOBJD OBJ(QGPL/RECOVERY) TEXT(changed)", "CPF9898"),
        ("WRKACTJOB", "CPF0001"),
    ] {
        let response = call(&mut client, command);
        assert_eq!(response.code, code, "{response:?}");
        assert!(
            response
                .message
                .contains("automatic replay and deletion disabled")
        );
        assert!(response.message.contains("offline inspection"));
    }
    drop(client);
    runtime.child.kill().unwrap();
    runtime.child.wait().unwrap();
    runtime.child = Command::new(env!("CARGO_BIN_EXE_l400-runtime"))
        .arg("--root")
        .arg(&runtime.root)
        .arg("--socket")
        .arg(&runtime.socket)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while runtime.child.try_wait().unwrap().is_none() {
        assert!(
            Instant::now() < deadline,
            "startup did not refuse retained intent"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!runtime.child.wait().unwrap().success());
    let error = std::io::read_to_string(runtime.child.stderr.take().unwrap()).unwrap();
    assert!(
        error.contains("automatic replay and deletion disabled"),
        "{error}"
    );
    assert!(
        std::io::read_to_string(runtime.child.stdout.take().unwrap())
            .unwrap()
            .is_empty()
    );
    assert_eq!(identity(&runtime.socket), socket_id);
    assert_eq!(identity(&pending), pending_id);
    assert_eq!(std::fs::read(pending).unwrap(), payload);
    assert_eq!(identity(&path), (metadata.dev(), metadata.ino()));
    assert_eq!(
        xattr::get(&path, l400::object::L400_TEXT_ATTR)
            .unwrap()
            .unwrap(),
        b"before"
    );
    assert!(
        !runtime
            .root
            .join(".catalog-audit")
            .join(format!("{id}.json"))
            .exists()
    );
    assert_eq!(
        std::fs::read_dir(runtime.root.join(".catalog-pending"))
            .unwrap()
            .count(),
        1
    );
}

#[test]
fn program_copy_is_private_verified_and_has_independent_identity() {
    program_copy_case(false);
}

#[test]
fn program_copy_removes_setid_bits_when_source_creation_is_supported() {
    program_copy_case(true);
}

fn program_copy_case(request_setid: bool) {
    use std::os::unix::fs::PermissionsExt;
    let mut runtime = Runtime::start();
    let source = runtime.root.join("QGPL/ORIGINAL");
    std::fs::write(&source, b"program payload\n").unwrap();
    std::fs::set_permissions(&source, std::fs::Permissions::from_mode(0o755)).unwrap();
    l400::object::catalog_object(&source, "*PGM", Some("ELF"), Some("Source description")).unwrap();
    l400::storage::write_toolchain_manifest(&source, "c400c", "test", Some("SOURCE.C")).unwrap();
    if request_setid {
        use std::os::unix::fs::MetadataExt;
        assert_eq!(std::fs::metadata(&source).unwrap().uid(), unsafe {
            libc::geteuid()
        });
        match std::fs::set_permissions(&source, std::fs::Permissions::from_mode(0o6755)) {
            Ok(()) => {
                let actual = std::fs::metadata(&source).unwrap().mode() & 0o7777;
                assert_eq!(actual & 0o777, 0o755);
                if actual == 0o6755 {
                    writeln!(
                        std::io::stderr().lock(),
                        "CPYOBJ_SETID_SOURCE=supported; real SUID+SGID stripping exercised"
                    )
                    .unwrap();
                } else {
                    writeln!(std::io::stderr().lock(),
                        "CPYOBJ_SETID_SOURCE=limited mode={actual:o}; full SUID+SGID source not available; copy flow still exercised"
                    ).unwrap();
                }
            }
            Err(error) if error.raw_os_error() == Some(libc::EPERM) => {
                assert_eq!(std::fs::metadata(&source).unwrap().mode() & 0o7777, 0o755);
                writeln!(std::io::stderr().lock(),
                    "CPYOBJ_SETID_SOURCE=unavailable EPERM; ordinary copy flow still exercised; real setid-source coverage not certified"
                ).unwrap();
            }
            Err(error) => panic!("Unexpected setid fixture failure: {error}"),
        }
    }
    let source_mode = std::fs::metadata(&source).unwrap().permissions().mode() & 0o7777;
    let mut client = runtime.connect();
    let response = call(&mut client, "CPYOBJ OBJ(QGPL/ORIGINAL) TOOBJ(QGPL/COPIED)");
    assert!(response.succeeded(), "{}", response.message);
    let copy = runtime.root.join("QGPL/COPIED");
    assert_eq!(
        std::fs::read(&copy).unwrap(),
        std::fs::read(&source).unwrap()
    );
    assert_eq!(
        std::fs::metadata(&copy).unwrap().permissions().mode() & 0o7777,
        0o755
    );
    assert_eq!(
        std::fs::metadata(&source).unwrap().permissions().mode() & 0o7777,
        source_mode
    );
    assert_ne!(
        xattr::get(&source, "user.l400.id").unwrap(),
        xattr::get(&copy, "user.l400.id").unwrap()
    );
    let details = l400::object::describe_object(&copy).unwrap();
    assert_eq!(details.text.as_deref(), Some("Source description"));
    assert_eq!(
        details.owner.as_deref(),
        Some(l400::identity::current_profile().as_str())
    );
    assert_eq!(details.public_auth.as_deref(), Some("*EXCLUDE"));
    l400::storage::verify_toolchain_manifest(&copy).unwrap();
    assert!(!call(&mut client, "CPYOBJ OBJ(QGPL/ORIGINAL) TOOBJ(QGPL/COPIED)").succeeded());
    assert!(
        !call(
            &mut client,
            "CPYOBJ OBJ(QGPL/ORIGINAL) TOOBJ(QGPL/EMPTY) DATA(*NO)"
        )
        .succeeded()
    );
    assert!(!runtime.root.join("QGPL/EMPTY").exists());
    std::fs::write(&source, b"tampered").unwrap();
    assert!(!call(&mut client, "CPYOBJ OBJ(QGPL/ORIGINAL) TOOBJ(QGPL/BAD)").succeeded());
    assert!(!runtime.root.join("QGPL/BAD").exists());
    drop(client);
    runtime.crash_and_restart();
    assert!(call(&mut runtime.connect(), "DSPOBJD OBJ(QGPL/COPIED)").succeeded());
    l400::storage::verify_toolchain_manifest(&copy).unwrap();
    let audited = std::fs::read_dir(runtime.root.join(".catalog-audit"))
        .unwrap()
        .any(|entry| {
            let record: serde_json::Value =
                serde_json::from_slice(&std::fs::read(entry.unwrap().path()).unwrap()).unwrap();
            record["command"] == "CPYOBJ"
        });
    assert!(audited);
}

#[test]
fn integrity_checks_content_and_authority_projection_without_repair() {
    let runtime = Runtime::start();
    let source = runtime.root.join("QGPL/CHECKED");
    std::fs::write(&source, b"original").unwrap();
    l400::object::catalog_object(&source, "*PGM", Some("ELF"), Some("Integrity fixture")).unwrap();
    l400::storage::write_toolchain_manifest(&source, "c400c", "test", None).unwrap();
    let mut client = runtime.connect();
    let command = "CHKOBJINT OBJ(QGPL/CHECKED)";
    let response = call(&mut client, command);
    assert!(response.succeeded(), "{}", response.message);
    assert!(call(&mut client, "CHKOBJINT OBJ(QSYS/QGPL) OBJTYPE(*LIB)").succeeded());
    let manifest = xattr::get(&source, l400::auth::L400_AUTH_MANIFEST_ATTR)
        .unwrap()
        .unwrap();
    xattr::set(
        &source,
        l400::auth::L400_AUTH_MANIFEST_ATTR,
        b"version=2;entries=forged",
    )
    .unwrap();
    let response = call(&mut client, command);
    assert!(!response.succeeded());
    assert!(
        response.message.contains("Authority manifest"),
        "{}",
        response.message
    );
    assert!(!call(&mut client, "CHKOBJINT OBJ(QGPL/CHECKED) REPAIR(*YES)").succeeded());
    assert_eq!(
        xattr::get(&source, l400::auth::L400_AUTH_MANIFEST_ATTR)
            .unwrap()
            .unwrap(),
        b"version=2;entries=forged"
    );
    xattr::set(&source, l400::auth::L400_AUTH_MANIFEST_ATTR, &manifest).unwrap();
    std::fs::write(&source, b"modified").unwrap();
    let response = call(&mut client, command);
    assert!(!response.succeeded());
    assert!(
        response.message.contains("checksum mismatch"),
        "{}",
        response.message
    );
    std::fs::write(&source, b"original").unwrap();
    assert!(call(&mut client, command).succeeded());
    assert!(
        xattr::get(&source, l400::object::L400_LAST_INTEGRITY_CHECK_ATTR)
            .unwrap()
            .is_none()
    );
    std::os::unix::fs::symlink(&source, runtime.root.join("QGPL/LINK")).unwrap();
    assert!(!call(&mut client, "CHKOBJINT OBJ(QGPL/LINK)").succeeded());
    assert!(!call(&mut client, "CHKOBJINT OBJ(QGPL/CHECKED) OBJID(stale)").succeeded());
    assert!(call(&mut client, "CRTDTAQ DTAQ(QGPL/QUEUE)").succeeded());
    let response = call(&mut client, "CHKOBJINT OBJ(QGPL/QUEUE)");
    assert!(!response.succeeded());
    assert!(
        response.message.contains("unavailable"),
        "{}",
        response.message
    );
}

#[test]
fn kernel_catalog_loading_excludes_the_runtime_process() {
    let mut runtime = Runtime::start();
    assert_eq!(
        l400::service::lock_catalog_root(&runtime.root)
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::WouldBlock
    );
    runtime.child.kill().unwrap();
    runtime.child.wait().unwrap();
    let guard = l400::service::lock_catalog_root(&runtime.root).unwrap();
    let failed = Command::new(env!("CARGO_BIN_EXE_l400-runtime"))
        .arg("--root")
        .arg(&runtime.root)
        .arg("--socket")
        .arg(&runtime.socket)
        .output()
        .unwrap();
    assert!(!failed.status.success());
    assert!(String::from_utf8_lossy(&failed.stderr).contains("Catalog root is in use"));
    drop(guard);
    runtime.child = Command::new(env!("CARGO_BIN_EXE_l400-runtime"))
        .arg("--root")
        .arg(&runtime.root)
        .arg("--socket")
        .arg(&runtime.socket)
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    let mut ready = String::new();
    BufReader::new(runtime.child.stdout.take().unwrap())
        .read_line(&mut ready)
        .unwrap();
    assert!(ready.contains("runtime ready"));
    assert!(l400::service::lock_catalog_root(&runtime.root).is_err());
}

#[test]
fn shutdown_interrupts_a_long_queue_wait_and_preserves_session_namespaces() {
    let mut runtime = Runtime::start();
    let mut setup = runtime.connect();
    assert!(call(&mut setup, "CRTDTAQ DTAQ(QGPL/CANCEL)").succeeded());
    let mut receiver = runtime
        .command("RCVDTAQ DTAQ(QGPL/CANCEL) WAIT(30)")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    while std::fs::read_dir(runtime.root.join(".jobs"))
        .unwrap()
        .count()
        < 2
    {
        assert!(Instant::now() < deadline);
        assert!(receiver.try_wait().unwrap().is_none());
        std::thread::sleep(Duration::from_millis(10));
    }
    std::thread::sleep(Duration::from_millis(100));
    assert!(receiver.try_wait().unwrap().is_none());
    let namespaces = qtemp_namespaces(&runtime);
    assert_eq!(namespaces.len(), 2);
    assert_eq!(
        unsafe { libc::kill(runtime.child.id() as i32, libc::SIGTERM) },
        0
    );
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        if let Some(status) = runtime.child.try_wait().unwrap() {
            assert!(status.success());
            break;
        }
        assert!(Instant::now() < deadline, "queue wait prevented shutdown");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!receiver.wait().unwrap().success());
    assert_eq!(qtemp_namespaces(&runtime), namespaces);
}

fn source_document(
    client: &mut Client,
    file: &str,
    member: &str,
    update: Option<(&str, &str)>,
) -> Response {
    let mut arguments = vec![
        format!("FILE({file})"),
        format!("MBR({member})"),
        format!("OP({})", if update.is_some() { "WRITE" } else { "READ" }),
    ];
    if let Some((content, revision)) = update {
        arguments.push(format!("CONTENT({})", l400::cl::quote_value(content)));
        arguments.push(format!("REVISION({revision})"));
    }
    client
        .command_with_format("L400SRC", &arguments, true)
        .unwrap()
}

#[test]
fn registered_source_command_without_bootstrap_is_denied_without_implicit_repair() {
    let runtime = Runtime::start();
    let mut client = runtime.connect();
    let response = call(&mut client, "CRTSRCPF FILE(QGPL/SOURCES)");
    assert!(!response.succeeded());
    assert_eq!(response.code, "CPF0001");
    assert!(!runtime.root.join("QGPL/SOURCES").exists());
    assert!(!runtime.root.join("QSYS/CRTSRCPF").exists());
    assert!(response.tables.is_empty());
    assert!(response.session.is_some());
}

#[test]
fn source_members_preserve_text_reject_stale_writes_and_survive_restart() {
    let mut runtime = Runtime::start_source();
    let mut first = runtime.connect();
    let mut second = runtime.connect();
    assert!(call(&mut first, "CRTSRCPF FILE(QGPL/QDDSSRC) TEXT('Sources')").succeeded());
    assert!(
        call(
            &mut first,
            "ADDPFM FILE(QGPL/QDDSSRC) MBR(BALANCE) SRCTYPE(PF) TEXT('Balance definition')"
        )
        .succeeded()
    );
    let source = "     A* Description O'Brien\n";
    let before = source_document(&mut first, "QGPL/QDDSSRC", "BALANCE", None);
    let revision = before.tables[0].rows[0][1].clone().unwrap();
    let saved = source_document(
        &mut first,
        "QGPL/QDDSSRC",
        "BALANCE",
        Some((source, &revision)),
    );
    assert!(saved.succeeded(), "{}", saved.message);
    assert!(
        !source_document(
            &mut second,
            "QGPL/QDDSSRC",
            "BALANCE",
            Some(("stale", &revision))
        )
        .succeeded()
    );
    assert_eq!(
        source_document(&mut second, "QGPL/QDDSSRC", "BALANCE", None).tables[0].rows[0][0]
            .as_deref(),
        Some(source)
    );
    assert!(!call(&mut first, "ADDPFM FILE(QGPL/QDDSSRC) MBR(BALANCE)").succeeded());
    assert!(
        call(&mut first, "WRKMBRPDM FILE(QGPL/QDDSSRC)")
            .message
            .contains("Balance definition")
    );
    // Closing a socket does not acknowledge the service's durable history
    // closure. This source-persistence test cuts an idle runtime, not an
    // interactive-history atomic write; keep that boundary observable.
    let session_ids =
        [&mut first, &mut second].map(|client| call(client, "SESSION").session.unwrap().job_id);
    drop(first);
    drop(second);
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let closed = session_ids.iter().all(|id| {
            let path = runtime
                .root
                .join(".interactive-logs")
                .join(format!("{id}.json"));
            std::fs::read(path)
                .ok()
                .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
                .is_some_and(|history| history["closure"] == true)
        });
        if closed {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "Interactive session closure was not persisted"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    runtime.crash_and_restart();
    let document = source_document(&mut runtime.connect(), "QGPL/QDDSSRC", "BALANCE", None);
    assert!(document.succeeded(), "{}", document.message);
    assert_eq!(document.tables[0].rows[0][0].as_deref(), Some(source));
}

#[test]
fn source_members_reject_path_substitution_and_invalid_writes() {
    let runtime = Runtime::start_source();
    let mut client = runtime.connect();
    assert!(call(&mut client, "CRTSRCPF FILE(QGPL/SOURCES)").succeeded());
    assert!(call(&mut client, "ADDPFM FILE(QGPL/SOURCES) MBR(VALID.PF)").succeeded());
    for source in [
        "ADDPFM FILE(QGPL/SOURCES) MBR(../ESCAPE)",
        "CRTSRCPF FILE(QGPL/SOURCES) REPLACE(*YES)",
        "L400SRC OP(READ) FILE(QGPL/SOURCES) MBR(VALID.PF) CONTENT(ignored)",
    ] {
        assert!(!call(&mut client, source).succeeded(), "{source}");
    }
    let revision = source_document(&mut client, "QGPL/SOURCES", "VALID.PF", None).tables[0].rows[0]
        [1]
    .clone()
    .unwrap();
    assert!(
        !source_document(
            &mut client,
            "QGPL/SOURCES",
            "VALID.PF",
            Some((&"a".repeat(65537), &revision))
        )
        .succeeded()
    );
    let source = runtime.root.join("QGPL/SOURCES");
    let external = runtime.root.join("EXTERNAL");
    std::fs::write(&external, "must remain unchanged").unwrap();
    std::os::unix::fs::symlink(&external, source.join("LINK")).unwrap();
    std::fs::hard_link(&external, source.join("HARD")).unwrap();
    for member in ["LINK", "HARD"] {
        assert!(!source_document(&mut client, "QGPL/SOURCES", member, None).succeeded());
    }
    assert!(!call(&mut client, "WRKMBRPDM FILE(QGPL/SOURCES)").succeeded());
    assert_eq!(
        std::fs::read_to_string(external).unwrap(),
        "must remain unchanged"
    );
    std::fs::remove_file(source.join("VALID.PF")).unwrap();
    assert!(call(&mut client, "ADDPFM FILE(QGPL/SOURCES) MBR(VALID.PF)").succeeded());
    assert!(
        !source_document(
            &mut client,
            "QGPL/SOURCES",
            "VALID.PF",
            Some(("replaced", &revision))
        )
        .succeeded()
    );
}

#[test]
fn source_qtemp_members_are_isolated_between_jobs() {
    let runtime = Runtime::start_source();
    let mut first = runtime.connect();
    let mut second = runtime.connect();
    for client in [&mut first, &mut second] {
        assert!(call(client, "CRTSRCPF FILE(QTEMP/SOURCES)").succeeded());
        assert!(call(client, "ADDPFM FILE(QTEMP/SOURCES) MBR(TEST.CLP)").succeeded());
    }
    let revision = source_document(&mut first, "QTEMP/SOURCES", "TEST.CLP", None).tables[0].rows[0]
        [1]
    .clone()
    .unwrap();
    assert!(
        source_document(
            &mut first,
            "QTEMP/SOURCES",
            "TEST.CLP",
            Some(("PGM\nENDPGM\n", &revision))
        )
        .succeeded()
    );
    assert_eq!(
        source_document(&mut second, "QTEMP/SOURCES", "TEST.CLP", None).tables[0].rows[0][0]
            .as_deref(),
        Some("")
    );
}

#[test]
fn source_copy_modes_and_metadata_share_one_recoverable_generation() {
    let mut runtime = Runtime::start_source();
    let mut client = runtime.connect();
    for file in ["FROM", "TO"] {
        assert!(call(&mut client, &format!("CRTSRCPF FILE(QGPL/{file})")).succeeded());
    }
    assert!(
        call(
            &mut client,
            "ADDPFM FILE(QGPL/FROM) MBR(ONE) SRCTYPE(PF) TEXT('Original')"
        )
        .succeeded()
    );
    let previous = source_document(&mut client, "QGPL/FROM", "ONE", None);
    let rev = previous.tables[0].rows[0][1].as_deref().unwrap();
    assert!(
        source_document(
            &mut client,
            "QGPL/FROM",
            "ONE",
            Some(("café\nline two", rev))
        )
        .succeeded()
    );
    assert!(
        call(
            &mut client,
            "CPYSRCF FROMFILE(QGPL/FROM) FROMMBR(ONE) TOFILE(QGPL/TO)"
        )
        .succeeded()
    );
    let copied = source_document(&mut client, "QGPL/TO", "ONE", None);
    assert_eq!(
        copied.tables[0].rows[0][0].as_deref(),
        Some("café\nline two")
    );
    assert_eq!(copied.tables[0].rows[0][2].as_deref(), Some("PF"));
    assert!(
        call(
            &mut client,
            "CHGPFM FILE(QGPL/TO) MBR(ONE) SRCTYPE(*NONE) TEXT('Target')"
        )
        .succeeded()
    );
    assert!(
        call(
            &mut client,
            "CPYSRCF FROMFILE(QGPL/FROM) FROMMBR(ONE) TOFILE(QGPL/TO) MBROPT(*ADD)"
        )
        .succeeded()
    );
    let appended = source_document(&mut client, "QGPL/TO", "ONE", None);
    assert_eq!(
        appended.tables[0].rows[0][0].as_deref(),
        Some("café\nline two\ncafé\nline two")
    );
    assert_eq!(appended.tables[0].rows[0][2].as_deref(), Some("*NONE"));
    assert_eq!(appended.tables[0].rows[0][3].as_deref(), Some("Target"));
    let stale = copied.tables[0].rows[0][1].as_deref().unwrap();
    assert!(
        !call(
            &mut client,
            &format!(
                "CPYSRCF FROMFILE(QGPL/FROM) FROMMBR(ONE) TOFILE(QGPL/TO) TOREVISION({stale})"
            )
        )
        .succeeded()
    );
    assert!(
        !call(
            &mut client,
            "CPYSRCF FROMFILE(QGPL/FROM) FROMMBR(ONE) TOFILE(QGPL/TO) TOREVISION(*NEW)"
        )
        .succeeded()
    );
    assert!(
        !call(
            &mut client,
            "CPYMBR FILE(QGPL/FROM) MBR(ONE) TOFILE(QGPL/TO) TOMBR(ONE)"
        )
        .succeeded()
    );
    assert!(call(&mut client,"CPYSRCF FROMFILE(QGPL/FROM) FROMMBR(ONE) TOFILE(QGPL/TO) TEXT(*FROMMBR) SRCTYPE(*FROMMBR)").succeeded());
    assert!(call(&mut client, "CPYMBR FILE(QGPL/TO) MBR(ONE) TOMBR(TWO)").succeeded());
    drop(client);
    runtime.crash_and_restart();
    let mut client = runtime.connect();
    for member in ["ONE", "TWO"] {
        let row = &source_document(&mut client, "QGPL/TO", member, None).tables[0].rows[0];
        assert_eq!(row[0].as_deref(), Some("café\nline two"));
        assert_eq!(row[2].as_deref(), Some("PF"));
        assert_eq!(row[3].as_deref(), Some("Original"));
    }
}

#[test]
fn source_lifecycle_rejects_stale_selection_and_does_not_affect_other_members() {
    let mut runtime = Runtime::start_source();
    let mut client = runtime.connect();
    assert!(call(&mut client, "CRTSRCPF FILE(QGPL/SOURCES)").succeeded());
    assert!(call(&mut client, "ADDPFM FILE(QGPL/SOURCES) MBR(ONE)").succeeded());
    assert!(call(&mut client, "ADDPFM FILE(QGPL/SOURCES) MBR(KEEP)").succeeded());
    let listed = client
        .command_with_format("WRKMBRPDM", &["FILE(QGPL/SOURCES)".into()], true)
        .unwrap();
    let row = listed.tables[0]
        .rows
        .iter()
        .find(|r| r[0].as_deref() == Some("ONE"))
        .unwrap();
    let revision = row[4].as_deref().unwrap();
    assert!(
        call(
            &mut client,
            "CHGPFM FILE(QGPL/SOURCES) MBR(ONE) TEXT('Changed')"
        )
        .succeeded()
    );
    for command in [
        format!("RMVM FILE(QGPL/SOURCES) MBR(ONE) REVISION({revision})"),
        format!("CHGPFM FILE(QGPL/SOURCES) MBR(ONE) TEXT(stale) REVISION({revision})"),
        format!("CPYMBR FILE(QGPL/SOURCES) MBR(ONE) TOMBR(STALE) REVISION({revision})"),
        "DLTMBR FILE(QGPL/SOURCES) MBR(ONE)".into(),
        "CHGPFM FILE(QGPL/SOURCES) MBR(ONE) SRCTYPE(2BAD)".into(),
        "CPYSRCF FROMFILE(QGPL/SOURCES) FROMMBR(ONE) TOFILE(QGPL/SOURCES)".into(),
    ] {
        assert!(!call(&mut client, &command).succeeded(), "{command}");
    }
    assert!(
        call(
            &mut client,
            "CHGMBRD FILE(QGPL/SOURCES) MBR(ONE) TEXT(*BLANK) SRCTYPE(*NONE)"
        )
        .succeeded()
    );
    assert!(
        call(
            &mut client,
            "DLTMBR FILE(QGPL/SOURCES) MBR(ONE) CONFIRM(*YES)"
        )
        .succeeded()
    );
    assert!(!source_document(&mut client, "QGPL/SOURCES", "ONE", None).succeeded());
    assert!(source_document(&mut client, "QGPL/SOURCES", "KEEP", None).succeeded());
    assert!(call(&mut client, "ADDPFM FILE(QGPL/SOURCES) MBR(ONE)").succeeded());
    assert!(call(&mut client, "RMVM FILE(QGPL/SOURCES) MBR(ONE)").succeeded());
    drop(client);
    runtime.crash_and_restart();
    let mut client = runtime.connect();
    assert!(!source_document(&mut client, "QGPL/SOURCES", "ONE", None).succeeded());
    assert!(source_document(&mut client, "QGPL/SOURCES", "KEEP", None).succeeded());
    let commands = std::fs::read_dir(runtime.root.join(".catalog-audit"))
        .unwrap()
        .map(|entry| {
            let value: serde_json::Value =
                serde_json::from_slice(&std::fs::read(entry.unwrap().path()).unwrap()).unwrap();
            value["command"].as_str().unwrap().to_string()
        })
        .collect::<Vec<_>>();
    for command in ["CHGPFM", "CHGMBRD", "DLTMBR", "RMVM"] {
        assert!(commands.iter().any(|c| c == command), "{commands:?}");
    }
}

#[test]
fn source_copy_rejects_oversized_append_and_invalid_modes_without_changing_target() {
    let runtime = Runtime::start_source();
    let mut client = runtime.connect();
    assert!(call(&mut client, "CRTSRCPF FILE(QGPL/SOURCES)").succeeded());
    for member in ["ONE", "TWO"] {
        assert!(
            call(
                &mut client,
                &format!("ADDPFM FILE(QGPL/SOURCES) MBR({member})")
            )
            .succeeded()
        );
        let document = source_document(&mut client, "QGPL/SOURCES", member, None);
        let revision = document.tables[0].rows[0][1].as_deref().unwrap();
        assert!(
            source_document(
                &mut client,
                "QGPL/SOURCES",
                member,
                Some((&"x".repeat(40000), revision))
            )
            .succeeded()
        );
    }
    let before = source_document(&mut client, "QGPL/SOURCES", "TWO", None);
    for extra in [
        "MBROPT(*ADD)",
        "MBROPT(INVALID)",
        "TEXT(INVALID)",
        "SRCTYPE(INVALID)",
    ] {
        assert!(!call(&mut client,&format!("CPYSRCF FROMFILE(QGPL/SOURCES) FROMMBR(ONE) TOFILE(QGPL/SOURCES) TOMBR(TWO) {extra}")).succeeded());
    }
    assert_eq!(
        before.tables[0].rows,
        source_document(&mut client, "QGPL/SOURCES", "TWO", None).tables[0].rows
    );
    let revision = before.tables[0].rows[0][1].as_deref().unwrap();
    assert!(call(&mut client,&format!("CPYSRCF FROMFILE(QGPL/SOURCES) FROMMBR(ONE) TOFILE(QGPL/SOURCES) TOMBR(TWO) TOREVISION({revision})")).succeeded());
}

#[test]
fn initial_menu_is_profile_scoped_durable_and_pinned_to_the_selected_identity() {
    let mut runtime = Runtime::start_source();
    let mut client = runtime.connect();
    let uid = l400::identity::current_uid();
    let change =
        |name: &str| format!("CHGUSRPRF USRPRF(*CURRENT) UID({uid}) INLMNU({name}) CONFIRM(*YES)");
    let create = r#"CRTMNU MENU(QGPL/MYTOOLS) TEXT('Operations') OPTIONS('[{"number":1,"label":"Objects","command":"WRKOBJ OBJ(QGPL/*ALL)"},{"number":5,"label":"Run report","command":"CALL PGM(QGPL/RPT)"},{"number":6,"label":"Return","command":"GO MAIN"}]')"#;
    let initial = |client: &mut Client| {
        let response = client.command_with_format("SESSION", &[], true).unwrap();
        assert!(response.succeeded(), "{response:?}");
        response.tables.first().map(|t| {
            assert_eq!(t.columns, ["INITIAL_MENU"]);
            t.rows[0][0].clone().unwrap()
        })
    };
    assert_eq!(initial(&mut client), None);
    let result = call(&mut client, create);
    assert!(result.succeeded(), "{result:?}");
    assert!(!call(&mut client, create).succeeded());
    for command in [
        "WRKOBJ OBJ(QGPL/MYTOOLS) OBJTYPE(*MENU)",
        "CHKOBJINT OBJ(QGPL/MYTOOLS) OBJTYPE(*MENU)",
        "GO MYTOOLS",
        "DSPMNU MENU(QGPL/MYTOOLS)",
    ] {
        let result = call(&mut client, command);
        assert!(result.succeeded(), "{command}: {result:?}");
    }
    let menu = client
        .command_with_format("GO", &["MENU(QGPL/MYTOOLS)".into()], true)
        .unwrap();
    let rows = &menu.tables[0].rows;
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[1][5].as_deref(), Some("CALL PGM(QGPL/RPT)"));
    let id = rows[0][1].as_deref().unwrap();
    let result = call(&mut client, &change("MYTOOLS"));
    assert!(result.succeeded(), "{result:?}");
    assert_eq!(initial(&mut client).as_deref(), Some("*INL"));
    drop(client);
    runtime.crash_and_restart();
    let mut client = runtime.connect();
    assert_eq!(initial(&mut client).as_deref(), Some("*INL"));
    assert!(
        call(&mut client, "GO MENU(*INL)")
            .message
            .contains("Operations")
    );
    assert!(
        call(
            &mut client,
            &format!("RNMOBJ OBJ(QGPL/MYTOOLS) OBJTYPE(*MENU) NEWNAME(OLDTOOLS) OBJID({id})")
        )
        .succeeded()
    );
    assert!(call(&mut client, create).succeeded());
    assert_eq!(initial(&mut client).as_deref(), Some("*UNAVAILABLE"));
    assert!(!call(&mut client, "GO MENU(*INL)").succeeded());
    assert!(!call(&mut client, &format!("GO MENU(QGPL/MYTOOLS) OBJID({id})")).succeeded());
    assert!(call(&mut client, &change("USER")).succeeded());
    assert!(call(&mut client, "GO MENU(*INL)").message.contains("USER"));
    assert!(call(&mut client, &change("MAIN")).succeeded());
    assert_eq!(initial(&mut client), None);
    assert!(
        call(
            &mut client,
            &format!("DLTOBJ OBJ(QGPL/OLDTOOLS) OBJTYPE(*MENU) OBJID({id}) CONFIRM(*YES)")
        )
        .succeeded()
    );
}

#[test]
fn menu_rejects_malformed_or_unsafe_navigation_and_mixed_profile_changes() {
    let runtime = Runtime::start_source();
    let mut client = runtime.connect();
    let uid = l400::identity::current_uid();
    for definition in [
        "[]",
        r#"[{"number":90,"label":"Exit","command":"WRKOBJ"}]"#,
        r#"[{"number":1,"label":"Exit","command":"PWRDWNSYS CONFIRM(*YES)"}]"#,
        r#"[{"number":1,"label":"Exit","command":"DLTOBJ OBJ(QGPL/TEST)"}]"#,
        r#"[{"number":1,"label":"Ship","command":"CALL PGM(QGPL/SHIP) PARM(1)"}]"#,
        r#"[{"number":1,"label":"Wrong","command":"WRKOBJ OTHER(X)"}]"#,
        r#"[{"number":1,"label":"A","command":"WRKOBJ"},{"number":1,"label":"B","command":"DSPLOG"}]"#,
        r#"[{"number":1,"label":"A\nB","command":"WRKOBJ"}]"#,
        r#"[{"number":1,"label":"A","command":"GO MENU(../BAD)"}]"#,
        r#"[{"number":1,"label":"A","command":"WRKOBJ","extra":true}]"#,
    ] {
        let cmd = format!("CRTMNU MENU(QGPL/INVALID) TEXT(Test) OPTIONS('{definition}')");
        assert!(!call(&mut client, &cmd).succeeded(), "{cmd}");
        assert!(!runtime.root.join("QGPL/INVALID").exists());
    }
    for (case, command) in [
        (
            "missing confirmation",
            format!("CHGUSRPRF USRPRF(*CURRENT) UID({uid}) INLMNU(USER)"),
        ),
        (
            "mixed profile changes",
            format!(
                "CHGUSRPRF USRPRF(*CURRENT) UID({uid}) INLMNU(USER) CONFIRM(*YES) STATUS(*DISABLED)"
            ),
        ),
        (
            "mismatched identity",
            format!(
                "CHGUSRPRF USRPRF(*CURRENT) UID({}) INLMNU(USER) CONFIRM(*YES)",
                uid.wrapping_add(1)
            ),
        ),
        (
            "unknown menu",
            format!("CHGUSRPRF USRPRF(*CURRENT) UID({uid}) INLMNU(NOSUCHMENU) CONFIRM(*YES)"),
        ),
    ] {
        assert!(!call(&mut client, &command).succeeded(), "Accepted {case}");
    }
    assert!(
        !runtime
            .root
            .join(format!(".initial-menu-{uid}.json"))
            .exists()
    );
}
