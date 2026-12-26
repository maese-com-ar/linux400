//! Native program invocation with a private channel into the calling job.
pub(super) mod inspection;
use super::{KernelGuard, MAX_FRAME, Request, Session, execute_request_with_resources};
use crate::{auth::L400Authority, object};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{
            fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
            net::UnixStream,
            process::CommandExt,
        },
    },
    path::Path,
    process::{Child, Command, Stdio},
    sync::{Arc, RwLock, Weak},
    time::Duration,
};

const MAX_PROGRAM: u64 = 128 * 1024 * 1024;
const MAX_OUTPUT: u64 = 128 * 1024;
pub(super) const DEFAULT_CPU_SECONDS: u64 = 20;
pub(super) const DEFAULT_AS_BYTES: u64 = 2 * 1024 * 1024 * 1024;
pub(super) const CHILD_FILE_BYTES: u64 = 8 * 1024 * 1024;
pub(super) const CHILD_OPEN_FILES: u64 = 128;
pub(super) fn elapsed_seconds(session: &Session) -> io::Result<u64> {
    match session.batch_host_execution_seconds {
        Some(host) if session.control.is_some() => {
            crate::scheduler::execution::effective(host, session.batch_policy.as_ref())
        }
        _ if session.control.is_some() => Err(invalid("Batch CALL omitted captured host budget")),
        _ => Ok(session
            .batch_policy
            .as_ref()
            .map_or(30, |p| p.elapsed_seconds)),
    }
}
pub(super) fn cpu_seconds(session: &Session) -> u64 {
    session
        .batch_policy
        .as_ref()
        .map_or(DEFAULT_CPU_SECONDS, |p| p.cpu_seconds)
}
pub(super) fn address_bytes(session: &Session) -> u64 {
    session
        .batch_policy
        .as_ref()
        .map_or(DEFAULT_AS_BYTES, |p| p.memory_mb * 1024 * 1024)
}
#[derive(PartialEq)]
struct ImageKey {
    device: u64,
    inode: u64,
    changed: i64,
    changed_ns: i64,
    size: u64,
}

/// Reuse only images still held by the active call stack. Catalog generations
/// are replaced by rename, never edited in place; authorities are checked anew.
#[derive(Default)]
pub(super) struct Images(Vec<(ImageKey, Weak<File>)>);
fn invalid(error: impl std::fmt::Display) -> io::Error {
    io::Error::other(error.to_string())
}

pub(super) fn parameters(
    arguments: &[String],
) -> io::Result<(String, Option<String>, Vec<String>)> {
    crate::cl::validate_arguments(arguments).map_err(invalid)?;
    let raw = arguments.join(" ");
    let fields = crate::cl::parse_fields(&raw).map_err(invalid)?;
    if fields
        .keys()
        .any(|key| !["PGM", "LIB", "PARM", "DSPMODE"].contains(&key.as_str()))
    {
        return Err(invalid("Unsupported CALL parameter"));
    }
    if fields
        .get("DSPMODE")
        .is_some_and(|m| !["*NONE", "*CHANNEL"].contains(&m.to_ascii_uppercase().as_str()))
    {
        return Err(invalid("CALL DSPMODE supports *NONE/*CHANNEL"));
    }
    let program = fields
        .get("PGM")
        .filter(|s| !s.is_empty())
        .ok_or_else(|| invalid("PGM is required"))?
        .clone();
    let mut values = Vec::new();
    if fields.contains_key("PARM") {
        let tokens = crate::cl::tokenize(&raw).map_err(invalid)?;
        let list = tokens.iter().find_map(|token| {
            token
                .split_once('(')
                .filter(|(key, _)| key.eq_ignore_ascii_case("PARM"))
                .map(|(_, value)| value)
        });
        let list = list
            .and_then(|value| value.strip_suffix(')'))
            .ok_or_else(|| invalid("CALL requires PARM(value ...)"))?;
        values = crate::cl::tokenize(list)
            .map_err(invalid)?
            .iter()
            .map(|v| crate::cl::decode_value(v))
            .collect();
        if values.len() > 64
            || values.iter().any(|value| value.len() > 4096)
            || values.iter().map(String::len).sum::<usize>() > 65536
        {
            return Err(invalid(
                "CALL supports up to 64 character arguments, 4096 bytes each and 65536 bytes total",
            ));
        }
    }
    Ok((program, fields.get("LIB").cloned(), values))
}

fn image(
    cache: &mut Images,
    root: &Path,
    program: &str,
    library: Option<&str>,
    retained: bool,
) -> io::Result<Arc<File>> {
    pinned_image(cache, root, program, library, retained, None, None)
}

fn pinned_image(
    cache: &mut Images,
    root: &Path,
    program: &str,
    library: Option<&str>,
    retained: bool,
    expected: Option<&str>,
    debugger: Option<&mut inspection::Live<'_>>,
) -> io::Result<Arc<File>> {
    use xattr::FileExt;
    let retained = retained || debugger.is_some();
    let path =
        object::resolve_typed_object_path(root, program, library, "*PGM").map_err(invalid)?;
    let parent = path
        .parent()
        .ok_or_else(|| invalid("Missing program library"))?;
    if fs::symlink_metadata(parent)?.file_type().is_symlink() {
        return Err(invalid("Program library cannot be a symbolic link"));
    }
    let library = parent
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| invalid("Invalid program library"))?;
    super::catalog::library_authority(library, L400Authority::Use).map_err(invalid)?;
    let input = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(&path)?;
    if let Some(id) = expected
        && input.get_xattr(object::L400_ID_ATTR)?.as_deref() != Some(id.as_bytes())
    {
        return Err(invalid(
            "Program identity changed. Review the application command.",
        ));
    }
    let meta = input.metadata()?;
    if !meta.is_file()
        || meta.nlink() != 1
        || meta.len() > MAX_PROGRAM
        || object::describe_object(&path).map_err(invalid)?.objtype != "*PGM"
    {
        return Err(invalid("CALL requires a regular single-link native *PGM"));
    }
    if !crate::auth::check_authority_for_identity(
        &path,
        &crate::auth::L400Identity::from_env(),
        L400Authority::Use,
    )
    .map_err(invalid)?
    {
        return Err(invalid("Authority insufficient to call program"));
    }
    let key = ImageKey {
        device: meta.dev(),
        inode: meta.ino(),
        changed: meta.ctime(),
        changed_ns: meta.ctime_nsec(),
        size: meta.len(),
    };
    cache.0.retain(|(_, image)| image.strong_count() != 0);
    if !retained
        && let Some(image) = cache
            .0
            .iter()
            .find_map(|(existing, image)| (*existing == key).then(|| image.upgrade()).flatten())
    {
        return Ok(image);
    }
    if !retained {
        crate::storage::verify_toolchain_manifest(&path).map_err(invalid)?;
    }
    let mut bytes = Vec::new();
    (&input).take(MAX_PROGRAM + 1).read_to_end(&mut bytes)?;
    if retained {
        let debug_source = super::program_view::broker_source(&input, &bytes)?;
        if let Some(live) = debugger {
            let source = debug_source.ok_or_else(|| {
                invalid("BRKPT requires a recompiled ordinary RPG program with statement support")
            })?;
            live.bind(&path, &input, source)?;
        }
        let after = fs::symlink_metadata(&path)?;
        if key.device != after.dev()
            || key.inode != after.ino()
            || key.changed != after.ctime()
            || key.changed_ns != after.ctime_nsec()
            || key.size != after.len()
        {
            return Err(invalid("Native program changed during admission"));
        }
    }
    if bytes.len() > MAX_PROGRAM as usize || bytes.len() < 64 || &bytes[..4] != b"\x7fELF" {
        return Err(invalid("CALL requires a native ELF program"));
    }
    let fd = unsafe {
        libc::memfd_create(
            c"l400-program".as_ptr(),
            libc::MFD_CLOEXEC | libc::MFD_ALLOW_SEALING | libc::MFD_EXEC,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    let mut image = unsafe { File::from_raw_fd(fd) };
    image.write_all(&bytes)?;
    image.set_permissions(fs::Permissions::from_mode(0o555))?;
    if unsafe {
        libc::fcntl(
            fd,
            libc::F_ADD_SEALS,
            libc::F_SEAL_WRITE | libc::F_SEAL_GROW | libc::F_SEAL_SHRINK | libc::F_SEAL_SEAL,
        )
    } < 0
    {
        return Err(io::Error::last_os_error());
    }
    let image = Arc::new(image);
    cache.0.push((key, Arc::downgrade(&image)));
    Ok(image)
}

pub(super) fn admit_application(root: &Path, program: &str, id: &str) -> io::Result<()> {
    pinned_image(
        &mut Images::default(),
        root,
        program,
        None,
        true,
        Some(id),
        None,
    )
    .map(|_| ())
}

pub(super) fn admit(root: &Path, program: &str, library: Option<&str>) -> io::Result<()> {
    image(&mut Images::default(), root, program, library, false).map(|_| ())
}

#[derive(Debug)]
struct ControlledStop;
impl std::fmt::Display for ControlledStop {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Owned controlled engine stop")
    }
}
impl std::error::Error for ControlledStop {}
/// Issued only adjacent to the owned Child::wait, never from a PID/result record.
/// Retains original runtime authority until this live observation is discarded.
pub(super) struct ReapedChild {
    identity: crate::scheduler::ProcessIdentity,
    lifetime: super::lifetime::Lease,
}
impl ReapedChild {
    pub(super) fn matches(
        &self,
        session: &Session,
        expected: &crate::scheduler::ProcessIdentity,
    ) -> io::Result<bool> {
        if !self.lifetime.same_original(&session.lifetime) || &self.identity != expected {
            return Ok(false);
        }
        self.lifetime.check()?;
        Ok(true)
    }
}
struct Process(
    Child,
    Option<Arc<super::batch::Control>>,
    bool,
    super::lifetime::Lease,
);
impl Process {
    fn poll(&mut self) -> io::Result<Option<std::process::ExitStatus>> {
        if !self.2 {
            return self.0.try_wait();
        }
        let Some(control) = &self.1 else {
            let status = wait_ready_owned(&mut self.0)?;
            if status.is_some() {
                self.2 = false;
            }
            return Ok(status);
        };
        let mut processes = control
            .state
            .lock()
            .map_err(|_| invalid("Batch control lock poisoned"))?;
        let identity = processes.groups.get(&self.0.id()).cloned();
        let Some(status) = wait_ready_owned(&mut self.0)? else {
            return Ok(None);
        };
        let reaped = identity.map(|identity| ReapedChild {
            identity,
            lifetime: self.3.clone(),
        });
        #[cfg(test)]
        crate::execution_witness::current(
            crate::execution_witness::Kind::ChildReaped,
            u64::from(self.0.id()),
        );
        self.2 = false;
        super::batch::Control::exited(&mut processes, self.0.id(), status, reaped);
        Ok(Some(status))
    }
}
impl Drop for Process {
    fn drop(&mut self) {
        if let Some(control) = &self.1 {
            if self.2 {
                // Even failed registration owns this unreaped Child. Recover a
                // poisoned bookkeeping lock solely for mandatory child cleanup.
                let mut processes = control
                    .state
                    .lock()
                    .unwrap_or_else(|error| error.into_inner());
                unsafe {
                    libc::kill(-(self.0.id() as i32), libc::SIGKILL);
                }
                let identity = processes.groups.get(&self.0.id()).cloned();
                if let Ok(status) = self.0.wait() {
                    let reaped = identity.map(|identity| ReapedChild {
                        identity,
                        lifetime: self.3.clone(),
                    });
                    #[cfg(test)]
                    crate::execution_witness::current(
                        crate::execution_witness::Kind::ChildReaped,
                        u64::from(self.0.id()),
                    );
                    super::batch::Control::exited(&mut processes, self.0.id(), status, reaped);
                }
            }
        } else if self.2 {
            unsafe {
                libc::kill(-(self.0.id() as i32), libc::SIGKILL);
            }
            let _ = self.0.wait();
        }
    }
}

fn wait_ready_owned(child: &mut Child) -> io::Result<Option<std::process::ExitStatus>> {
    let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
    if unsafe {
        libc::waitid(
            libc::P_PID,
            child.id(),
            &mut info,
            libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
        )
    } != 0
    {
        return Err(io::Error::last_os_error());
    }
    if unsafe { info.si_pid() } == 0 {
        return Ok(None);
    }
    // Kill remaining descendants while the unreaped leader still owns its
    // PID/group. Never signal a group after reaping and releasing that PID.
    unsafe {
        libc::kill(-(child.id() as i32), libc::SIGKILL);
    }
    child.wait().map(Some)
}

#[derive(Debug)]
pub(super) struct Escape {
    pub code: String,
    output: String,
}
impl std::fmt::Display for Escape {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Uncaught program escape {}:\n{}", self.code, self.output)
    }
}
impl std::error::Error for Escape {}
pub(super) fn propagated(code: String, output: String) -> io::Error {
    io::Error::other(Escape { code, output })
}

fn returned_cpf(request: &Request) -> io::Result<String> {
    if request.version != super::PROTOCOL_VERSION || request.arguments.len() != 1 {
        return Err(invalid("Invalid private program return"));
    }
    let tokens = crate::cl::tokenize(&request.arguments[0]).map_err(invalid)?;
    if tokens.len() != 1
        || crate::cl::named_argument(&tokens[0])
            .map_err(invalid)?
            .is_none()
    {
        return Err(invalid("Private return requires a single keyword"));
    }
    let fields = crate::cl::parse_fields(&request.arguments[0]).map_err(invalid)?;
    let code = fields
        .get("MSGID")
        .filter(|c| crate::status::is_cpf_identifier(c) && *c != "CPF0000")
        .ok_or_else(|| invalid("Program return requires nonzero exact CPF"))?;
    if fields.len() != 1 {
        return Err(invalid("Unknown program return field"));
    }
    Ok(code.clone())
}

/// Standalone native fixture adapter; production supplies its retained caller Job.
#[cfg(test)]
pub(super) fn execute(
    session: &mut Session,
    arguments: &[String],
    lock: &RwLock<()>,
    guard: Option<&KernelGuard>,
) -> io::Result<String> {
    let mut resources = super::own_services::Job::default();
    let result = execute_with_resources(session, arguments, lock, guard, &mut resources);
    if let Some(completed) = resources.finish()
        && !completed.teardown.succeeded()
    {
        return Err(invalid(
            "Native caller Resource teardown uncertain; no replay",
        ));
    }
    result
}

/// Existing native CALL, sharing the authenticated caller's retained Resource Job.
/// This adds no candidate batch opt-in, account transition or new SQL context.
pub(super) fn execute_with_resources(
    session: &mut Session,
    arguments: &[String],
    lock: &RwLock<()>,
    guard: Option<&KernelGuard>,
    resources: &mut super::own_services::Job,
) -> io::Result<String> {
    execute_program(session, arguments, lock, guard, resources, None)
}

pub(super) fn execute_program(
    session: &mut Session,
    arguments: &[String],
    lock: &RwLock<()>,
    guard: Option<&KernelGuard>,
    resources: &mut super::own_services::Job,
    command: Option<&str>,
) -> io::Result<String> {
    execute_entry(session, arguments, lock, guard, resources, command, None)
}

fn execute_entry(
    session: &mut Session,
    arguments: &[String],
    lock: &RwLock<()>,
    guard: Option<&KernelGuard>,
    resources: &mut super::own_services::Job,
    command: Option<&str>,
    mut debugger: Option<&mut inspection::Live<'_>>,
) -> io::Result<String> {
    if session.call_depth >= 16 {
        return Err(invalid("Maximum CALL nesting depth is 16"));
    }
    let retained = resources.bound() || session.resource_job.is_some();
    let (program, values, executable) = {
        let _locked = lock
            .try_read()
            .map_err(|_| invalid("Catalog is in use; retry CALL"))?;
        if let Some(guard) = guard {
            guard.check()?;
        }
        if super::filesystem::pending(&session.context.root)? {
            return Err(invalid(super::filesystem::RETAINED_CATALOG));
        }
        if retained {
            resources.check_parked_job(session)?;
        }
        if retained || command.is_some() || debugger.is_some() {
            super::command_catalog::authorize_compiled(session, "CALL")?;
        }
        if debugger.is_some() {
            inspection::authorize(session)?;
        }
        super::batch::definitions::verify(session)?;
        if let Some(binding) = &session.batch_binding {
            super::batch::verify_binding(session, binding)?;
        }
        let context = session.context.clone();
        crate::context::with_context(&context, || {
            // Keep binding resolution, authority, and descriptor admission under
            // the same read lock. Only the sealed image leaves this scope.
            let bound = command
                .map(|name| super::user_command::invocation(session, name, arguments))
                .transpose()?;
            let (program, library, values) =
                parameters(bound.as_ref().map_or(arguments, |(args, _)| args))?;
            let executable = pinned_image(
                &mut session.images,
                &context.root,
                &program,
                library.as_deref(),
                retained || bound.is_some(),
                bound.as_ref().map(|(_, id)| id.as_str()),
                debugger.as_deref_mut(),
            )
            .map_err(|error| invalid(format!("Program admission failed: {error}")))?;
            Ok::<_, io::Error>((program, values, executable))
        })?
    };
    let elapsed = elapsed_seconds(session)?;
    session.call_depth += 1;
    if let Some(job) = session.database.as_mut() {
        job.enter_call();
    }
    let result = crate::cancellation::deadline(Duration::from_secs(elapsed), || {
        run(
            session,
            executable,
            (&program, &values),
            lock,
            guard,
            resources,
            debugger.as_deref_mut(),
        )
        .and_then(|output| {
            if let Some(live) = debugger {
                live.check(session, lock, guard)?;
            }
            Ok(output)
        })
    });
    if let Some(job) = session.database.as_mut() {
        job.leave_call();
    }
    session.call_depth -= 1;
    if retained {
        resources.check_parked_job(session)?;
    }
    result.map(|output| format!("Program completed: {program}\n{output}"))
}

fn cancellation_cause(reason: crate::cancellation::Reason) -> &'static str {
    use crate::cancellation::Reason;
    match reason {
        Reason::ExplicitCancellation => "explicit cancellation requested",
        Reason::ElapsedDeadline => "elapsed execution deadline exceeded",
        Reason::PeerDisconnected => "calling session disconnected",
    }
}

/// One private RPC on the native caller's actual retained Resource Job.
/// Only this private endpoint supplies peer cancellation for the RPC.
pub(super) fn broker_request(
    session: &mut Session,
    broker: &mut UnixStream,
    request: Request,
    lock: &RwLock<()>,
    guard: Option<&KernelGuard>,
    resources: &mut super::own_services::Job,
    escape: &mut Option<String>,
) -> io::Result<()> {
    let mut service_work = session
        .control
        .clone()
        .map(|control| control.enter_service_work(session))
        .transpose()?;
    let stop_scope = service_work
        .as_ref()
        .map(|work| work.bind_stop(session))
        .transpose()?;
    let monitor = broker.try_clone()?;
    let result = crate::cancellation::peer(monitor, || -> io::Result<()> {
        let mut response = if request.command == "L400RETURNCPF" {
            match returned_cpf(&request) {
                Ok(code) if escape.is_none() => {
                    *escape = Some(code);
                    super::Response::status("CPF0000", "Private program return recorded")
                }
                _ => super::Response::status("CPF0006", "Invalid or repeated private return"),
            }
        } else if escape.is_some() {
            super::Response::status("CPF0006", "Program already returned; command denied")
        } else {
            execute_request_with_resources(session, request, lock, guard, resources, None)
        };
        // Only a receipt from the actual Context after leaving its local frame
        // can classify this abort. No CPF/error text or socket EOF is an ack.
        if let Some(exit) = stop_scope
            .as_ref()
            .and_then(|scope| scope.take_engine_exit())
        {
            if let Some(work) = service_work.as_mut() {
                work.finish_requested_stop(exit)?;
                if work.controlled_stop() {
                    return Err(io::Error::other(ControlledStop));
                }
            }
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Owned CL stop recognized; cleanup and child collection remain pending",
            ));
        }
        let deadline = resources.take_cl_delivery_deadline();
        resources.verify_cl_delivery(session, lock, guard, &mut response);
        if let Some(reason) = crate::cancellation::reason() {
            // Observe the cause while the peer and deadline are still bound.
            // No response was sent, so the service loan remains uncertain.
            let cause = cancellation_cause(reason);
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                format!(
                    "Private CALL cancelled before result delivery ({cause}). Check committed effects. No replay."
                ),
            ));
        }
        // A reservation serializes candidate intent against the whole bounded
        // write. No Control lock is held during I/O: a concurrent candidate end
        // is rejected before persistence if delivery has already started.
        let _delivery = service_work
            .as_ref()
            .map(|work| work.begin_delivery(session))
            .transpose()?;
        broker.set_nonblocking(false)?;
        let written =
            super::own_services::cl_job::write_candidate_response(broker, &response, deadline);
        let restored = broker.set_nonblocking(true);
        #[cfg(test)]
        if written.is_ok() {
            crate::execution_witness::current(
                if response.succeeded() {
                    crate::execution_witness::Kind::ReplyWrittenSuccess
                } else {
                    crate::execution_witness::Kind::ReplyWrittenError
                },
                0,
            );
        }
        written.and(restored)
    });
    if result.is_err()
        && service_work
            .as_ref()
            .is_none_or(|work| !work.has_requested_stop())
    {
        crate::cancellation::end_ack::note_unowned_failure();
    }
    if result.is_ok()
        && let Some(work) = service_work.as_mut()
    {
        work.finish_local();
    }
    result
}

fn run(
    session: &mut Session,
    executable: Arc<File>,
    entry: (&str, &[String]),
    lock: &RwLock<()>,
    guard: Option<&KernelGuard>,
    resources: &mut super::own_services::Job,
    mut debugger: Option<&mut inspection::Live<'_>>,
) -> io::Result<String> {
    let (program, values) = entry;
    let daemon_uid = unsafe { libc::geteuid() };
    let peer = session.peer;
    if daemon_uid != 0 && peer.uid != daemon_uid {
        return Err(invalid(
            "Unprivileged service cannot execute for another UID",
        ));
    }
    let (uid, gid) = if peer.uid == 0 {
        crate::identity::named_account("nobody")?
            .filter(|(uid, _)| *uid != 0)
            .ok_or_else(|| invalid("Administrative CALL requires an unprivileged nobody account"))?
    } else {
        (peer.uid, peer.gid)
    };
    let outer = tempfile::Builder::new()
        .prefix("l400-call-")
        .tempdir_in("/tmp")?;
    fs::set_permissions(outer.path(), fs::Permissions::from_mode(0o711))?;
    let work = outer.path().join("work");
    fs::create_dir(&work)?;
    fs::set_permissions(&work, fs::Permissions::from_mode(0o700))?;
    if daemon_uid == 0 && unsafe { libc::fchown(File::open(&work)?.as_raw_fd(), uid, gid) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let (output_path, output) = if session.control.is_some() && session.call_depth == 1 {
        session
            .batch
            .as_ref()
            .ok_or_else(|| invalid("Owned batch output manager unavailable"))?
            .native_output(session)?
    } else {
        let path = outer.path().join("output");
        let file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)?;
        (path, file)
    };
    let (mut broker, endpoint) = UnixStream::pair()?;
    broker.set_nonblocking(true)?;
    broker.set_write_timeout(Some(Duration::from_millis(250)))?;
    let fd = endpoint.as_raw_fd();
    let mut command = Command::new(format!("/proc/self/fd/{}", executable.as_raw_fd()));
    command
        .arg0(program)
        .args(values)
        .current_dir(&work)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("LANG", "C.UTF-8")
        .env("HOME", &work)
        .env("TMPDIR", &work)
        .env("L400_RUNTIME_FD", fd.to_string())
        .stdin(Stdio::null())
        .stdout(output.try_clone()?)
        .stderr(output)
        .process_group(0);
    if let Some(live) = debugger.as_ref() {
        command.env("L400_RPG_DEBUG", live.breakpoints());
    }
    let cpu_limit = cpu_seconds(session);
    let memory_limit = address_bytes(session);
    let parent_pid = std::process::id();
    let run_nice = session
        .batch_policy
        .as_ref()
        .and_then(|p| p.run_priority)
        .map(crate::scheduler::priority::linux_nice)
        .transpose()?;
    if let Some(target) = run_nice {
        crate::scheduler::priority::preflight(target)?;
    }
    super::job_cgroup::attach(&mut command, session.worker_group()?)?;
    // Only syscalls after fork. The caller's job capability is the sole inherited
    // non-stdio descriptor; database sockets and catalog files never reach the program.
    unsafe {
        command.pre_exec(move || {
            if libc::syscall(
                libc::SYS_close_range,
                3u32,
                u32::MAX,
                libc::CLOSE_RANGE_CLOEXEC,
            ) != 0
                || libc::fcntl(fd, libc::F_SETFD, 0) < 0
                || libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0
            {
                return Err(io::Error::last_os_error());
            }
            for (resource, maximum) in [
                (libc::RLIMIT_CORE, 0),
                (libc::RLIMIT_CPU, cpu_limit),
                (libc::RLIMIT_AS, memory_limit),
                (libc::RLIMIT_FSIZE, CHILD_FILE_BYTES),
                (libc::RLIMIT_NOFILE, CHILD_OPEN_FILES),
            ] {
                let limit = libc::rlimit {
                    rlim_cur: maximum,
                    rlim_max: maximum,
                };
                if libc::setrlimit(resource, &limit) != 0 {
                    return Err(io::Error::last_os_error());
                }
            }
            if daemon_uid == 0
                && (libc::setgroups(0, std::ptr::null()) != 0
                    || libc::setresgid(gid, gid, gid) != 0
                    || libc::setresuid(uid, uid, uid) != 0)
            {
                return Err(io::Error::last_os_error());
            }
            if let Some(target) = run_nice {
                crate::scheduler::priority::apply_in_child(target)?;
            }
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL, 0, 0, 0) != 0 {
                return Err(io::Error::last_os_error());
            }
            if libc::getppid() as u32 != parent_pid {
                return Err(io::Error::from_raw_os_error(libc::EPIPE));
            }
            Ok(())
        });
    }
    let mut process = Process(
        command
            .spawn()
            .map_err(|error| invalid(format!("Native spawn failed: {error}")))?,
        session.control.clone(),
        true,
        session.lifetime.clone(),
    );
    if let Some(control) = &process.1
        && let Err(error) = control.spawned(process.0.id())
    {
        // Drop stops and reaps under the control lock, including an unregistered
        // child. Do not release its PID before owned-group cleanup is complete.
        return Err(error);
    }
    drop(endpoint);
    // Retain the sealed image through return so recursive calls share its pages.
    let mut buffer = Vec::new();
    let mut requests = 0;
    let mut connected = true;
    let mut escape = None;
    let mut controlled = false;
    let status = loop {
        if controlled {
            let control = session
                .control
                .as_ref()
                .ok_or_else(|| invalid("Controlled owner absent"))?;
            let waiting = match control.controlled_wait() {
                Ok(waiting) => waiting,
                Err(error) => {
                    control.abandon_controlled_ending()?;
                    return Err(error);
                }
            };
            if crate::cancellation::ambient_requested() || !waiting {
                control.abandon_controlled_ending()?;
                return Err(invalid(
                    "Controlled grace expired or outer cancellation observed; forced termination is not cleanup success",
                ));
            }
            if let Some(guard) = guard
                && let Err(error) = guard.check()
            {
                control.abandon_controlled_ending()?;
                return Err(error);
            }
            match process.poll() {
                Ok(Some(status)) => break status,
                Ok(None) => {}
                Err(error) => {
                    control.abandon_controlled_ending()?;
                    return Err(error);
                }
            }
            std::thread::sleep(Duration::from_millis(2));
            continue;
        }
        if let Some(reason) = crate::cancellation::reason() {
            let cause = cancellation_cause(reason);
            return Err(invalid(format!(
                "CALL stopped: {cause}; check committed effects"
            )));
        }
        if let Some(guard) = guard {
            guard.check()?;
        }
        if connected {
            let mut chunk = [0u8; 65536];
            let capacity = chunk.len().min(MAX_FRAME + 4 - buffer.len());
            match broker.read(&mut chunk[..capacity]) {
                Ok(0) => {
                    connected = false;
                    if !buffer.is_empty() {
                        return Err(invalid("Program closed an incomplete runtime request"));
                    }
                }
                Ok(count) => buffer.extend_from_slice(&chunk[..count]),
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                Err(error) => return Err(error),
            }
        }
        if buffer.len() >= 4 {
            let size = u32::from_be_bytes(buffer[..4].try_into().unwrap()) as usize;
            if size == 0 || size > MAX_FRAME {
                return Err(invalid("Program request exceeds transport limit"));
            }
            if buffer.len() >= size + 4 {
                let request: Request =
                    serde_json::from_slice(&buffer[4..size + 4]).map_err(invalid)?;
                buffer.drain(..size + 4);
                requests += 1;
                if requests > 10000 {
                    return Err(invalid("CALL exceeded 10000 runtime requests"));
                }
                if request.command == "L400DBGSTOP" {
                    let live = debugger
                        .as_deref_mut()
                        .filter(|_| escape.is_none())
                        .ok_or_else(|| invalid("Unexpected private inspection request"))?;
                    live.exchange(session, lock, guard, request, &mut broker)?;
                    continue;
                }
                if debugger.is_some() && request.command != "L400RETURNCPF" {
                    return Err(invalid("Inspection cannot execute a nested command"));
                }
                if let Err(error) = broker_request(
                    session,
                    &mut broker,
                    request,
                    lock,
                    guard,
                    resources,
                    &mut escape,
                ) {
                    if error
                        .get_ref()
                        .is_some_and(|error| error.is::<ControlledStop>())
                        && session.control.is_some()
                        && buffer.is_empty()
                    {
                        // Deliberate endpoint retirement gives this owned carrier
                        // its cleanup opportunity. EOF itself is never an ack.
                        broker.shutdown(std::net::Shutdown::Both)?;
                        session
                            .control
                            .as_ref()
                            .ok_or_else(|| invalid("Controlled owner absent"))?
                            .begin_controlled_wait()?;
                        connected = false;
                        controlled = true;
                        // Check the original deadline before observing an exit;
                        // zero DELAY must not accidentally gain a cleanup window.
                        continue;
                    } else {
                        return Err(error);
                    }
                }
            }
        }
        if let Some(status) = process.poll()? {
            break status;
        }
        std::thread::sleep(Duration::from_millis(2));
    };
    drop(process);
    if controlled && status.code().is_none() {
        if let Some(control) = &session.control {
            control.abandon_controlled_ending()?;
        }
        return Err(invalid(
            "Controlled carrier was signalled, not naturally reaped",
        ));
    }
    let mut bytes = Vec::new();
    File::open(output_path)?
        .take(MAX_OUTPUT + 1)
        .read_to_end(&mut bytes)?;
    let truncated = bytes.len() > MAX_OUTPUT as usize;
    bytes.truncate(MAX_OUTPUT as usize);
    let mut output: String = String::from_utf8_lossy(&bytes)
        .chars()
        .map(|c| {
            if c.is_control() && !matches!(c, '\n' | '\t') {
                ' '
            } else {
                c
            }
        })
        .collect();
    if truncated {
        output.push_str("\n[Program output truncated]");
    }
    if let Some(code) = escape {
        return Err(io::Error::other(Escape { code, output }));
    }
    if !status.success() {
        return Err(invalid(format!("Program ended with {status}:\n{output}")));
    }
    Ok(output)
}

#[cfg(test)]
pub(super) fn fixture_observe_owned_wait(
    session: &Session,
    control: Arc<super::batch::Control>,
) -> io::Result<()> {
    let child = Command::new("/bin/true").process_group(0).spawn()?;
    let mut process = Process(child, Some(control.clone()), true, session.lifetime.clone());
    control.spawned(process.0.id())?;
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    loop {
        if process.poll()?.is_some() {
            return Ok(());
        }
        if std::time::Instant::now() >= deadline {
            return Err(invalid("Own wait fixture deadline"));
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn private_return_requires_exact_nonzero_cpf_without_extra_fields() {
        for code in ["CPF12AB", "CPF2204"] {
            let r = Request {
                version: super::super::PROTOCOL_VERSION,
                command: "L400RETURNCPF".into(),
                arguments: vec![format!("MSGID({code})")],
                structured: false,
            };
            assert_eq!(returned_cpf(&r).unwrap(), code);
        }
        for raw in [
            "MSGID(CPF0000)",
            "MSGID(APP0001)",
            "MSGID(CPF12AB) USER(ROOT)",
            "MSGID(CPF12AB) extra",
            "MSGID(CPF12AB) MSGID(CPF0001)",
            "MSGID(cpf12ab)",
        ] {
            let r = Request {
                version: 1,
                command: "L400RETURNCPF".into(),
                arguments: vec![raw.into()],
                structured: false,
            };
            assert!(returned_cpf(&r).is_err(), "{raw}");
        }
        let r = Request {
            version: 99,
            command: "L400RETURNCPF".into(),
            arguments: vec!["MSGID(CPF12AB)".into()],
            structured: false,
        };
        assert!(returned_cpf(&r).is_err());
    }
    #[test]
    fn uncontrolled_wait_releases_signal_ownership_before_drop_or_second_poll() {
        let root = tempfile::tempdir().unwrap();
        let child = Command::new("/bin/true").process_group(0).spawn().unwrap();
        let pid = child.id();
        let mut process = Process(
            child,
            None,
            true,
            super::super::lifetime::fixture_lease(root.path()).unwrap(),
        );
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        loop {
            if let Some(status) = process.poll().unwrap() {
                assert!(status.success());
                break;
            }
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(
            !process.2,
            "A reaped PID must no longer grant group-signal ownership"
        );
        assert!(process.poll().unwrap().unwrap().success());
        drop(process);
        assert_eq!(
            unsafe { libc::waitpid(pid as i32, std::ptr::null_mut(), libc::WNOHANG) },
            -1
        );
        assert_eq!(
            io::Error::last_os_error().raw_os_error(),
            Some(libc::ECHILD)
        );
    }

    #[test]
    fn failed_batch_registration_still_kills_and_reaps_owned_child() {
        use crate::scheduler::{JobContext, JobQueue, Scheduler, Subsystem};
        use std::sync::Mutex;
        let root = tempfile::tempdir().unwrap();
        let mut store = Scheduler::open(&root.path().join("scheduler")).unwrap();
        store
            .configure_subsystem(
                "BATCH",
                Subsystem {
                    active: true,
                    max_active: 1,
                },
            )
            .unwrap();
        store
            .configure_queue(
                "BATCH",
                JobQueue {
                    subsystem: "BATCH".into(),
                    held: false,
                    max_active: 1,
                },
            )
            .unwrap();
        let number = store
            .submit(
                "TEST",
                "BATCH",
                "CALL PGM(QGPL/TEST)",
                JobContext {
                    uid: unsafe { libc::geteuid() },
                    gid: unsafe { libc::getegid() },
                    supplementary_gids: vec![],
                    profile: "TEST".into(),
                    current_library: "QGPL".into(),
                    library_list: vec!["QGPL".into()],
                },
                50,
            )
            .unwrap();
        store.cancel_pending(number).unwrap();
        let control = super::super::batch::Control::new(Arc::new(Mutex::new(store)), number);
        let child = Command::new("/bin/sleep")
            .arg("30")
            .process_group(0)
            .spawn()
            .unwrap();
        let pid = child.id();
        let process = Process(
            child,
            Some(control.clone()),
            true,
            super::super::lifetime::fixture_lease(root.path()).unwrap(),
        );
        assert!(control.spawned(pid).is_err());
        drop(process);
        assert!(control.state.lock().unwrap().groups.is_empty());
        assert_eq!(
            unsafe { libc::waitpid(pid as i32, std::ptr::null_mut(), libc::WNOHANG) },
            -1
        );
        assert_eq!(
            io::Error::last_os_error().raw_os_error(),
            Some(libc::ECHILD)
        );
        assert!(!crate::scheduler::ProcessIdentity::read(pid).is_ok());
    }
    #[test]
    fn execution_image_is_sealed_and_rejects_changed_or_linked_objects() {
        use std::io::{Seek, SeekFrom};
        let root = tempfile::tempdir().unwrap();
        let library = root.path().join("QGPL");
        fs::create_dir(&library).unwrap();
        let context = crate::context::ExecutionContext {
            identity: crate::auth::L400Identity::from_env(),
            root: root.path().into(),
            qtemp: root.path().join("QTEMP"),
            current_library: "QGPL".into(),
            library_list: vec!["QGPL".into()],
        };
        crate::context::with_context(&context, || {
            let mut cache = Images::default();
            object::catalog_object(&library, "*LIB", Some("LIB"), None).unwrap();
            let path = library.join("PROGRAM");
            fs::copy("/bin/true", &path).unwrap();
            object::catalog_object(&path, "*PGM", Some("C"), None).unwrap();
            crate::storage::write_toolchain_manifest(
                &path,
                "c400c",
                env!("CARGO_PKG_VERSION"),
                None,
            )
            .unwrap();
            let expected = fs::read(&path).unwrap();
            let original = image(&mut cache, root.path(), "QGPL/PROGRAM", None, false).unwrap();
            let cached = image(&mut cache, root.path(), "QGPL/PROGRAM", None, false).unwrap();
            assert!(Arc::ptr_eq(&original, &cached));
            let mut sealed = original.try_clone().unwrap();
            assert!(sealed.write_all(b"changed").is_err());
            let mut changed = expected.clone();
            *changed.last_mut().unwrap() ^= 1;
            fs::write(&path, &changed).unwrap();
            assert!(image(&mut cache, root.path(), "QGPL/PROGRAM", None, false).is_err());
            sealed.seek(SeekFrom::Start(0)).unwrap();
            let mut bytes = Vec::new();
            sealed.read_to_end(&mut bytes).unwrap();
            assert_eq!(bytes, expected);
            fs::write(&path, &expected).unwrap();
            fs::hard_link(&path, library.join("LINK")).unwrap();
            assert!(image(&mut cache, root.path(), "QGPL/PROGRAM", None, false).is_err());
            fs::remove_file(library.join("LINK")).unwrap();
            fs::rename(&path, library.join("OTHER")).unwrap();
            std::os::unix::fs::symlink("OTHER", &path).unwrap();
            assert!(image(&mut cache, root.path(), "QGPL/PROGRAM", None, false).is_err());
        });
    }
    #[test]
    fn parameters_preserve_character_boundaries() {
        for (source, expected) in [
            ("PGM(QGPL/P) PARM('two words')", vec!["two words"]),
            (
                "PGM(P) PARM('two words' '' 'O''Brien' 0123)",
                vec!["two words", "", "O'Brien", "0123"],
            ),
            ("PGM(P)", vec![]),
        ] {
            assert_eq!(
                parameters(&crate::cl::tokenize(source).unwrap()).unwrap().2,
                expected
            );
        }
        for source in ["PGM(P) BAD(X)", "PARM(X)", "PGM(P) PGM(Q)", "PGM(P) PARM=x"] {
            assert!(parameters(&crate::cl::tokenize(source).unwrap()).is_err());
        }
        assert!(parameters(&["PGM(P)".into(), format!("PARM('{}')", "x".repeat(4097))]).is_err());
        assert!(parameters(&["PGM(P)".into(), format!("PARM({})", "x ".repeat(65))]).is_err());
    }
}

/// Shared CALL envelope: exact typed escapes survive; diagnostic text never selects a CPF.
pub(super) fn completion(result: io::Result<String>) -> super::Response {
    match result {
        Ok(message) => super::Response::status("CPF0000", message),
        Err(error) => {
            let code = error
                .get_ref()
                .and_then(|e| e.downcast_ref::<Escape>())
                .map_or("CPF0001", |e| e.code.as_str());
            super::Response::status(code, &error)
        }
    }
}
#[cfg(test)]
mod completion_tests {
    use super::*;
    #[test]
    fn exact_typed_escape_is_preserved_without_success_tables_or_session() {
        let reply = completion(Err(propagated("CPF12AB".into(), "failed body".into())));
        assert_eq!(reply.code, "CPF12AB");
        assert!(!reply.succeeded());
        assert!(reply.tables.is_empty() && reply.session.is_none());
    }
    #[test]
    fn diagnostic_cpf_text_cannot_forge_the_typed_escape_and_success_is_exact() {
        let failed = completion(Err(io::Error::other("CPF2204 CPF0000 untrusted text")));
        assert_eq!(failed.code, "CPF0001");
        assert!(failed.tables.is_empty());
        let success = completion(Ok("literal output".into()));
        assert_eq!(success.code, "CPF0000");
        assert_eq!(success.message, "literal output");
    }
}
