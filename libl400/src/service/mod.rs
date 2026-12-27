//! Versioned local execution service. The socket peer supplies identity; the
//! wire format supplies only commands. This is the D02 integration prototype.

use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

pub mod activation;
pub mod authority;
mod connection_failure;
mod interactive_log;
mod messages;
pub mod own_services;
mod parked;
pub use connection_failure::RequestCloseFailure;
mod peer_namespace;
mod spool;
#[derive(Clone)]
struct Managers {
    batch: Arc<batch::Manager>,
    messages: Arc<messages::Manager>,
    interactive_log: Arc<interactive_log::Manager>,
    shutdown: Arc<AtomicBool>,
    own_services: Option<Arc<activation::binder::imports::resources::host::admission::Provisioner>>,
    own_embedding: Option<Arc<own_services::ReviewedEmbedding>>,
    candidate_cl_ingress: Option<String>,
    lifetime: lifetime::Lease,
}
mod batch;
pub(crate) use batch::definitions::cohort::capture as capture_cohort_catalog;
pub(crate) use batch::definitions::cohort::validate as validate_cohort_catalog;
pub(crate) use batch::inspect_committed_batch_log;
pub(crate) use batch::inspect_complete_batch_log;
pub(crate) use filesystem::prepublication::Payload as CatalogPayloadPreparation;
mod command_catalog;
pub(crate) mod data_area;
mod data_queue_wait;
mod job_queue_budget_view;
mod job_queue_view;
mod user_command;
pub use job_queue_budget_view::JobQueueBudgetView;
mod job_view;
pub use job_queue_view::JobQueueView;
mod message_file;
pub use job_view::{
    ActiveJobQuery, InteractiveJob, InteractiveQuery, JobPriorityView, JobSelector, JobUserFilter,
    JobView,
};
mod job_wait_view;
pub use job_wait_view::JobWaitView;
mod binding_directory;
mod call;
pub(crate) mod catalog;
mod compile;
mod filesystem;
// Exercise the historical replay algorithm separately from retained startup.
#[cfg(test)]
pub(crate) use filesystem::recover as recover_catalog_for_test;
pub(crate) mod integrity;
pub(crate) mod job_cgroup;
mod kernel_guard;
pub(crate) mod lifetime;
mod message_queue;
mod policy_view;
mod program_view;
pub(crate) use program_view::verify_rpg_constructor;
mod operations;
mod root_lock;
mod service_program;
pub(crate) mod source;
mod system_status;
mod system_values;
use kernel_guard::KernelGuard;
mod menu;
mod session_client;
mod signoff;
pub use root_lock::lock_catalog_root;
pub use session_client::{CommandOutput, ResultTable, RuntimeSession};

// Narrow read-only adapter for offline message component archives. The persistence
// types and live wait store remain private to the authenticated service.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MessageWaitArchiveEntry {
    pub id: u64,
    pub job: u64,
    pub session: String,
    pub uid: u32,
    pub profile: String,
    pub queue: String,
    pub queue_id: String,
    pub message: u64,
    pub state: String,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MessageWaitArchiveInfo {
    pub next: u64,
    pub attempts: Vec<MessageWaitArchiveEntry>,
}
/// Offline verification shares the runtime MSGF decoder; it never adopts data.
pub(crate) fn inspect_message_definition_archive(
    payload: &[u8],
    message_id: &str,
    arguments: &[String],
) -> io::Result<(crate::messaging::Kind, String, u8)> {
    message_file::inspect_archive(payload, message_id, arguments).map_err(io::Error::other)
}
pub(crate) fn inspect_message_file_catalog(
    root: &std::path::Path,
    path: &std::path::Path,
) -> io::Result<()> {
    let identity =
        crate::identity::account_identity(unsafe { libc::geteuid() }, unsafe { libc::getegid() })?;
    let context = crate::context::ExecutionContext {
        identity,
        root: root.into(),
        qtemp: root.join(".unused-offline-qtemp"),
        current_library: "QGPL".into(),
        library_list: vec!["QSYS".into(), "QGPL".into()],
    };
    crate::context::with_context(&context, || {
        message_file::catalog::snapshot(path)
            .map(|_| ())
            .map_err(io::Error::other)
    })
}
/// Cold restores use actual OS/NSS identity. An all-zero job marks an offline
/// operation in the existing journal; no runtime session or job is impersonated.
pub(crate) fn publish_message_restore(
    root: &std::path::Path,
    messages: &std::path::Path,
    files: &[&crate::component_backup::CatalogEntry],
    validate: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    with_component_restore_context(root, || {
        filesystem::restore_messages(root, messages, files, validate)
    })
}
pub(crate) fn publish_spool_restore(
    root: &std::path::Path,
    spool: &std::path::Path,
    files: &[&crate::component_backup::CatalogEntry],
    validate: impl FnOnce(&std::path::Path) -> io::Result<()>,
) -> io::Result<()> {
    with_component_restore_context(root, || {
        filesystem::restore_spool(root, spool, files, validate)
    })
}
fn with_component_restore_context<T>(
    root: &std::path::Path,
    operation: impl FnOnce() -> io::Result<T>,
) -> io::Result<T> {
    let identity =
        crate::identity::account_identity(unsafe { libc::geteuid() }, unsafe { libc::getegid() })?;
    let context = crate::context::ExecutionContext {
        identity,
        root: root.into(),
        qtemp: root
            .join(".offline")
            .join("00000000000000000000000000000000")
            .join("QTEMP"),
        current_library: "QGPL".into(),
        library_list: vec!["QSYS".into(), "QGPL".into()],
    };
    crate::context::with_context(&context, operation)
}
pub(crate) fn inspect_message_wait_archive(
    bytes: &[u8],
    binding: (u64, u64),
) -> io::Result<MessageWaitArchiveInfo> {
    messages::inspect_wait_archive(bytes, binding)
}
pub(crate) fn rebind_message_wait_archive(
    bytes: &[u8],
    source: (u64, u64),
    target: (u64, u64),
) -> io::Result<Vec<u8>> {
    messages::rebind_wait_archive(bytes, source, target)
}

pub(crate) fn require_component_catalog_ready(root: &Path) -> io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    if data_area::backup::mixed::pending(root)? {
        return Err(io::Error::other("Library restore decision pending"));
    }
    let path = root.join(".catalog-pending");
    let dir = match fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(&path)
    {
        Ok(dir) => dir,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    if fs::read_dir(format!("/proc/self/fd/{}", dir.as_raw_fd()))?
        .next()
        .is_some()
    {
        return Err(io::Error::other(
            "Catalog recovery is pending; component backup never repairs it",
        ));
    }
    Ok(())
}

pub const PROTOCOL_VERSION: u32 = 1;
pub const MAX_FRAME: usize = 1024 * 1024;
const MAX_CLIENTS: usize = 128;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub version: u32,
    pub command: String,
    pub arguments: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub structured: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionInfo {
    pub job_id: String,
    pub profile: String,
    pub uid: u32,
    pub current_library: String,
    pub library_list: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Response {
    pub version: u32,
    pub code: String,
    pub message: String,
    pub session: Option<SessionInfo>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tables: Vec<ResultTable>,
}

impl Response {
    fn status(code: &str, message: impl ToString) -> Self {
        Self {
            version: PROTOCOL_VERSION,
            code: code.into(),
            message: message.to_string(),
            session: None,
            tables: Vec::new(),
        }
    }

    pub fn succeeded(&self) -> bool {
        self.code == "CPF0000"
    }
}

fn invalid(message: impl ToString) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_string())
}

pub fn read_frame<T: serde::de::DeserializeOwned>(
    reader: &mut (impl Read + ?Sized),
) -> io::Result<T> {
    let mut size = [0u8; 4];
    reader.read_exact(&mut size)?;
    let size = u32::from_be_bytes(size) as usize;
    if size == 0 || size > MAX_FRAME {
        return Err(invalid("Frame size out of range"));
    }
    let mut bytes = vec![0; size];
    reader.read_exact(&mut bytes)?;
    serde_json::from_slice(&bytes).map_err(invalid)
}

pub fn write_frame<T: Serialize>(writer: &mut (impl Write + ?Sized), value: &T) -> io::Result<()> {
    let bytes = serde_json::to_vec(value).map_err(invalid)?;
    if bytes.len() > MAX_FRAME {
        return Err(invalid("Response too large"));
    }
    writer.write_all(&(bytes.len() as u32).to_be_bytes())?;
    writer.write_all(&bytes)?;
    writer.flush()
}

#[derive(Debug, Clone, Copy)]
pub struct PeerCredentials {
    pub pid: i32,
    pub uid: u32,
    pub gid: u32,
}

pub fn peer_credentials(stream: &UnixStream) -> io::Result<PeerCredentials> {
    let mut credentials: libc::ucred = unsafe { std::mem::zeroed() };
    let mut size = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    let result = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut credentials as *mut libc::ucred).cast(),
            &mut size,
        )
    };
    if result != 0 {
        return Err(io::Error::last_os_error());
    }
    if size as usize != std::mem::size_of::<libc::ucred>() || credentials.pid <= 0 {
        return Err(invalid("Invalid peer credentials"));
    }
    Ok(PeerCredentials {
        pid: credentials.pid,
        uid: credentials.uid,
        gid: credentials.gid,
    })
}

#[derive(Debug)]
pub struct Client {
    stream: UnixStream,
    replies: crate::display_transport::channel::Replies,
    poisoned: bool,
}

impl Client {
    fn inherited(fd: i32) -> io::Result<Self> {
        if fd < 3 {
            return Err(invalid("Invalid inherited job descriptor"));
        }
        let mut domain: libc::c_int = 0;
        let mut size = std::mem::size_of_val(&domain) as libc::socklen_t;
        if unsafe {
            libc::getsockopt(
                fd,
                libc::SOL_SOCKET,
                libc::SO_DOMAIN,
                (&mut domain as *mut libc::c_int).cast(),
                &mut size,
            )
        } != 0
            || domain != libc::AF_UNIX
        {
            return Err(invalid("Inherited job channel must be a Unix socket"));
        }
        if unsafe {
            libc::getsockopt(
                fd,
                libc::SOL_SOCKET,
                libc::SO_TYPE,
                (&mut domain as *mut libc::c_int).cast(),
                &mut size,
            )
        } != 0
            || domain != libc::SOCK_STREAM
        {
            return Err(invalid("Inherited job channel requires a stream socket"));
        }
        // Duplication retains the capability, never invents a job identity.
        // Prevent incidental propagation through subsequent exec calls.
        if unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) } < 0 {
            return Err(io::Error::last_os_error());
        }
        let copy = unsafe { libc::fcntl(fd, libc::F_DUPFD_CLOEXEC, 3) };
        if copy < 0 {
            return Err(io::Error::last_os_error());
        }
        let stream = unsafe { UnixStream::from_raw_fd(copy) };
        peer_credentials(&stream)?;
        stream.set_read_timeout(Some(Duration::from_secs(40)))?;
        stream.set_write_timeout(Some(Duration::from_secs(5)))?;
        Ok(Self {
            stream,
            replies: Default::default(),
            poisoned: false,
        })
    }

    pub fn connect(socket: &Path) -> io::Result<Self> {
        let metadata = fs::symlink_metadata(socket)?;
        let stream = UnixStream::connect(socket)?;
        if peer_credentials(&stream)?.uid != metadata.uid() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Socket owner and server identity differ",
            ));
        }
        stream.set_read_timeout(Some(Duration::from_secs(40)))?;
        stream.set_write_timeout(Some(Duration::from_secs(5)))?;
        Ok(Self {
            stream,
            replies: Default::default(),
            poisoned: false,
        })
    }

    pub fn command(&mut self, command: &str, arguments: &[String]) -> io::Result<Response> {
        self.command_with_format(command, arguments, false)
    }

    pub fn command_with_format(
        &mut self,
        command: &str,
        arguments: &[String],
        structured: bool,
    ) -> io::Result<Response> {
        if self.poisoned {
            return Err(invalid("Runtime channel ended; no command replay"));
        }
        if command.eq_ignore_ascii_case("CALL")
            && crate::cl::parse_fields(&arguments.join(" ")).is_ok_and(|f| {
                f.get("DSPMODE")
                    .is_some_and(|s| s.eq_ignore_ascii_case("*CHANNEL"))
            })
        {
            return Err(invalid(
                "Use interactive CALL API for DSPMODE(*CHANNEL); nothing sent",
            ));
        }
        let r = (|| {
            write_frame(
                &mut self.stream,
                &Request {
                    version: PROTOCOL_VERSION,
                    command: command.into(),
                    arguments: arguments.to_vec(),
                    structured,
                },
            )?;
            let response: Response = read_frame(&mut self.stream)?;
            self.replies.observe(&response)?;
            Ok(response)
        })();
        if r.is_err() {
            self.poisoned = true;
        }
        r
    }
    /// Exclusive use of the SAME already authenticated stream. The callback must
    /// not issue nested commands. No new socket, reader, reconnect or auth mode.
    pub fn call_with_display(
        &mut self,
        arguments: &[String],
        ui: &mut impl FnMut(
            &crate::display_transport::channel::DisplayFrame,
            Option<&str>,
        ) -> io::Result<crate::display_transport::channel::DisplayInput>,
    ) -> io::Result<Response> {
        if self.poisoned {
            return Err(invalid("Runtime channel ended"));
        }
        let fields = crate::cl::parse_fields(&arguments.join(" ")).map_err(invalid)?;
        let mut args = arguments.to_vec();
        match fields.get("DSPMODE") {
            None => args.push("DSPMODE(*CHANNEL)".into()),
            Some(m) if m.eq_ignore_ascii_case("*CHANNEL") => (),
            _ => {
                return Err(invalid(
                    "Interactive CALL conflicts with explicit DSPMODE(*NONE); nothing sent",
                ));
            }
        }
        if fields.contains_key("BRKPT") {
            call::inspection::plan(&args)?;
        } else {
            call::parameters(&args)?;
        }
        let result = (|| {
            if !self.replies.is_bound() {
                let r = self.command_with_format("SESSION", &[], true)?;
                if !r.succeeded() || !self.replies.is_bound() {
                    return Err(invalid("Existing runtime session binding unavailable"));
                }
            }
            write_frame(
                &mut self.stream,
                &Request {
                    version: PROTOCOL_VERSION,
                    command: "CALL".into(),
                    arguments: args,
                    structured: true,
                },
            )?;
            self.replies.read(&mut self.stream, ui)
        })();
        if result.is_err() {
            self.poisoned = true;
        }
        result
    }
}

fn private_directory(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            if !metadata.is_dir()
                || metadata.uid() != unsafe { libc::geteuid() }
                || metadata.mode() & 0o077 != 0
            {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!("Private service directory required: {}", path.display()),
                ));
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            fs::DirBuilder::new().mode(0o700).create(path)?;
        }
        Err(error) => return Err(error),
    }
    Ok(())
}

pub struct Service {
    listener: UnixListener,
    root: PathBuf,
    socket: PathBuf,
    socket_inode: u64,
    lifetime_owner: lifetime::Owner,
    kernel_guard: Option<KernelGuard>,
    batch: Arc<batch::Manager>,
    messages: Arc<messages::Manager>,
    interactive_log: Arc<interactive_log::Manager>,
    database: Option<Arc<dyn crate::data::Engine>>,
    toolchain: Option<Arc<compile::Toolchain>>,
    own_services: Option<Arc<activation::binder::imports::resources::host::admission::Provisioner>>,
    own_embedding: Option<Arc<own_services::ReviewedEmbedding>>,
    candidate_cl_ingress: Option<String>,
}

impl Service {
    /// Data root is private to the daemon. Socket directory is prepared by the
    /// launcher; its owner must be the daemon, and clients cannot write it.
    pub fn bind(root: &Path, socket: &Path) -> io::Result<Self> {
        private_directory(root)?;
        let root = fs::canonicalize(root)?;
        let parent = socket
            .parent()
            .ok_or_else(|| invalid("Socket requires a directory"))?;
        let metadata = fs::symlink_metadata(parent)?;
        if !metadata.is_dir()
            || metadata.uid() != unsafe { libc::geteuid() }
            || metadata.mode() & 0o022 != 0
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Unsafe socket directory",
            ));
        }
        let owner = lifetime::Owner::acquire(&root)?;
        // Check retained evidence under the original root lock before probing
        // or replacing the transport and before opening runtime managers.
        filesystem::initialize_retaining(&root)?;
        owner.bind_catalog_origins()?;
        if let Ok(metadata) = fs::symlink_metadata(socket) {
            use std::os::unix::fs::FileTypeExt;
            if !metadata.file_type().is_socket() || metadata.uid() != unsafe { libc::geteuid() } {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "Socket path occupied",
                ));
            }
            match UnixStream::connect(socket) {
                Ok(_) => return Err(io::Error::new(io::ErrorKind::AddrInUse, "Socket is active")),
                Err(error) if error.kind() == io::ErrorKind::ConnectionRefused => {
                    fs::remove_file(socket)?
                }
                Err(error) => return Err(error),
            }
        }
        private_directory(&root.join(".jobs"))?;
        match fs::symlink_metadata(root.join(".scheduler/state.json")) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                if fs::read_dir(root.join(".jobs"))?
                    .next()
                    .transpose()?
                    .is_some()
                {
                    return Err(invalid(
                        "Missing scheduler metadata beside retained job storage; no automatic reconstruction or deletion",
                    ));
                }
            }
            Err(error) => return Err(error),
            Ok(_) => {} // Scheduler::open applies full file/owner/schema checks.
        }
        let batch = batch::Manager::open(&root)?;
        let messages = messages::Manager::open(&root)?;
        let interactive_log = interactive_log::Manager::open(&root)?;
        // Generated names and a root lock do not prove namespace disposal or
        // whole job-tree death. Startup inspects but never prunes Session data.
        inspect_retained_job_storage(&root)?;
        let listener = UnixListener::bind(socket)?;
        fs::set_permissions(socket, fs::Permissions::from_mode(0o660))?;
        let socket_inode = fs::symlink_metadata(socket)?.ino();
        Ok(Self {
            listener,
            root,
            socket: socket.into(),
            socket_inode,
            lifetime_owner: owner,
            kernel_guard: None,
            batch,
            messages,
            interactive_log,
            database: None,
            toolchain: None,
            own_services: None,
            own_embedding: None,
            candidate_cl_ingress: None,
        })
    }

    pub fn bind_with_kernel_policy(root: &Path, socket: &Path, status: &Path) -> io::Result<Self> {
        let guard = KernelGuard::bind(root, status)?;
        let mut service = Self::bind(root, socket)?;
        guard.check()?;
        service.kernel_guard = Some(guard);
        Ok(service)
    }

    /// Enforce the compiled QSYS definition and its current *USE grant
    /// before dispatch. Bare development fixtures can omit the catalog.
    #[must_use]
    pub fn with_command_catalog(self) -> Self {
        self.lifetime_owner.require_command_catalog();
        self
    }

    /// Use only the supervisor's delegation. This never enables host controllers.
    pub fn with_job_cgroups(mut self) -> io::Result<Self> {
        let guard = self
            .kernel_guard
            .as_mut()
            .ok_or_else(|| invalid("Worker cgroups require a bound kernel policy"))?;
        guard.check()?;
        job_cgroup::check_delegation()?;
        guard.job_cgroups = true;
        Ok(self)
    }

    /// Finite Linux preview host ceiling, configured before accepting sessions.
    /// Default remains30s; captures admission, does not mutate existing jobs/classes.
    pub fn with_batch_execution_seconds(mut self, seconds: u64) -> io::Result<Self> {
        crate::scheduler::execution::validate(seconds)?;
        let batch = Arc::get_mut(&mut self.batch)
            .ok_or_else(|| invalid("Configure batch ceiling before sharing service"))?;
        batch.host_execution_seconds = seconds;
        Ok(self)
    }

    pub fn with_database(mut self, config: &Path) -> io::Result<Self> {
        self.database = Some(
            crate::postgres::Database::from_config_file_with_lifetime(
                config,
                self.lifetime_owner.lease()?,
            )
            .map_err(io::Error::other)?,
        );
        Ok(self)
    }

    /// Read a single bounded connection configuration from a supervisor's private pipe.
    pub fn with_database_pipe(mut self, pipe: File) -> io::Result<Self> {
        self.database = Some(
            crate::postgres::Database::from_config_pipe_with_lifetime(
                pipe,
                self.lifetime_owner.lease()?,
            )
            .map_err(io::Error::other)?,
        );
        Ok(self)
    }

    pub fn with_toolchain(mut self, config: &Path) -> io::Result<Self> {
        self.toolchain = Some(Arc::new(compile::Toolchain::load(
            config,
            &self.lifetime_owner,
        )?));
        Ok(self)
    }

    /// Trusted embedding must supply opaque own reviews; never load Approval
    /// from configuration files, signatures, hashes or client requests.
    pub fn with_reviewed_own_services(
        mut self,
        reviewed: own_services::ReviewedServices,
    ) -> io::Result<Self> {
        if self.own_services.is_some() || self.own_embedding.is_some() {
            return Err(invalid("Reviewed provider already configured"));
        }
        let provider = reviewed.bind(&self.root, &self.lifetime_owner.lease()?)?;
        let batch = Arc::get_mut(&mut self.batch)
            .ok_or_else(|| invalid("Configure own reviews before sharing service"))?;
        batch.own_services = Some(provider.clone());
        self.own_services = Some(provider);
        Ok(self)
    }

    /// Explicit reviewed-host no-SQL fixture only. Supplies a finite cleanup
    /// opportunity; no default DELAY, wire PARM activation or Ended guarantee.
    pub fn with_candidate_controlled_cleanup(
        mut self,
        delay: crate::scheduler::ending::Delay,
    ) -> io::Result<Self> {
        if self.database.is_some()
            || self.own_services.is_none()
            || self.own_embedding.is_some()
            || self.candidate_cl_ingress.is_none()
        {
            return Err(invalid(
                "Configure explicit reviewed no-SQL CL ingress before controlled cleanup",
            ));
        }
        let batch = Arc::get_mut(&mut self.batch)
            .ok_or_else(|| invalid("Configure candidate before sharing service"))?;
        if batch.controlled_cleanup_candidate.is_some() {
            return Err(invalid("Controlled cleanup candidate already configured"));
        }
        batch.controlled_cleanup_candidate = Some(delay);
        Ok(self)
    }

    /// Trusted host opt-in for candidate qualification only. No file/client input
    /// creates review or admission; normal runtime builders never call this.
    pub fn with_candidate_cl_ingress(mut self, anchor: &str) -> io::Result<Self> {
        if self.own_services.is_none()
            || self.own_embedding.is_some()
            || self.candidate_cl_ingress.is_some()
        {
            return Err(invalid(
                "Configure one explicit reviewed provider before CL ingress",
            ));
        }
        let (lib, name) = anchor
            .split_once('/')
            .ok_or_else(|| invalid("Explicit CL context anchor required"))?;
        for part in [lib, name] {
            crate::object::validate_object_name(part).map_err(invalid)?;
            if part != part.to_ascii_uppercase() {
                return Err(invalid("Canonical CL context anchor required"));
            }
        }
        self.candidate_cl_ingress = Some(anchor.into());
        Ok(self)
    }

    /// Same-thread reviewed host scope, lazily constructed only for own entries
    /// or explicit admission. Does not initialize libcob or activate services here.
    pub fn with_reviewed_embedding(
        mut self,
        embedding: own_services::ReviewedEmbedding,
    ) -> io::Result<Self> {
        if self.own_services.is_some() || self.own_embedding.is_some() {
            return Err(invalid("Reviewed provider already configured"));
        }
        let batch = Arc::get_mut(&mut self.batch)
            .ok_or_else(|| invalid("Configure embedding before sharing service"))?;
        let embedding = Arc::new(embedding);
        batch.own_embedding = Some(embedding.clone());
        self.own_embedding = Some(embedding);
        Ok(self)
    }

    pub fn run(&self, stop: &AtomicBool) -> io::Result<()> {
        self.run_with_ready(stop, || Ok(()))
    }

    /// Notify the supervisor only after the catalog, configured services and
    /// optional worker lease belong to this generation of the listener.
    pub fn run_with_ready(
        &self,
        stop: &AtomicBool,
        ready: impl FnOnce() -> io::Result<()>,
    ) -> io::Result<()> {
        data_area::backup::mixed::reconcile(&self.root, self.database.as_deref())?;
        self.listener.set_nonblocking(true)?;
        let runtime_lifetime = self.lifetime_owner.lease()?;
        let _worker_status = self
            .kernel_guard
            .as_ref()
            .filter(|guard| guard.job_cgroups)
            .map(KernelGuard::publish_worker_status)
            .transpose()?;
        if stop.load(Ordering::Acquire) {
            return Ok(());
        }
        ready()?;
        let active = Arc::new(AtomicUsize::new(0));
        let catalog_lock = Arc::new(std::sync::RwLock::new(()));
        let mut workers = Vec::new();
        let cancellation = Arc::new(AtomicBool::new(false));
        let mut protection_error = None;
        let mut next_check = std::time::Instant::now();
        while !stop.load(Ordering::Relaxed) && !cancellation.load(Ordering::Acquire) {
            if let Err(error) = reap_connections(&mut workers) {
                protection_error = Some(error);
                break;
            }
            if std::time::Instant::now() >= next_check {
                if let Some(guard) = &self.kernel_guard
                    && let Err(error) = guard.check()
                {
                    protection_error = Some(error);
                    break;
                }
                next_check = std::time::Instant::now() + Duration::from_millis(100);
            }
            if let Err(error) = self.batch.tick(
                (
                    self.database.clone(),
                    self.toolchain.clone(),
                    Some(self.messages.clone()),
                    runtime_lifetime.clone(),
                ),
                catalog_lock.clone(),
                self.kernel_guard.clone(),
                cancellation.clone(),
            ) {
                protection_error = Some(error);
                break;
            }
            match self.listener.accept() {
                Ok((mut stream, _)) => {
                    if let Err(error) = stream
                        .set_read_timeout(Some(Duration::from_secs(300)))
                        .and_then(|_| stream.set_write_timeout(Some(Duration::from_secs(5))))
                    {
                        protection_error = Some(error);
                        break;
                    }
                    if active.load(Ordering::Relaxed) >= MAX_CLIENTS {
                        let _ = write_frame(
                            &mut stream,
                            &Response::status("CPF9898", "Session limit reached"),
                        );
                        continue;
                    }
                    let root = self.root.clone();
                    let database = self.database.clone();
                    let toolchain = self.toolchain.clone();
                    let managers = Managers {
                        batch: self.batch.clone(),
                        messages: self.messages.clone(),
                        interactive_log: self.interactive_log.clone(),
                        shutdown: cancellation.clone(),
                        own_services: self.own_services.clone(),
                        own_embedding: self.own_embedding.clone(),
                        candidate_cl_ingress: self.candidate_cl_ingress.clone(),
                        lifetime: runtime_lifetime.clone(),
                    };
                    let catalog_lock = catalog_lock.clone();
                    let active = active.clone();
                    let shutdown = match stream.try_clone() {
                        Ok(stream) => stream,
                        Err(error) => {
                            protection_error = Some(error);
                            break;
                        }
                    };
                    active.fetch_add(1, Ordering::Relaxed);
                    let kernel_guard = self.kernel_guard.clone();
                    let worker_cancellation = cancellation.clone();
                    let worker = std::thread::spawn(move || {
                        let _capacity = ActiveConnection(active);
                        crate::cancellation::scope(worker_cancellation, || {
                            let _ = stream.try_clone().and_then(|monitor| {
                                crate::cancellation::peer(monitor, || {
                                    serve_connection(
                                        stream,
                                        &root,
                                        database,
                                        catalog_lock,
                                        kernel_guard,
                                        toolchain,
                                        managers,
                                    )
                                })
                            });
                        });
                    });
                    workers.push((worker, shutdown));
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(10))
                }
                Err(error) => {
                    protection_error = Some(error);
                    break;
                }
            }
        }
        if cancellation.load(Ordering::Acquire)
            && !stop.load(Ordering::Relaxed)
            && protection_error.is_none()
        {
            protection_error = Some(io::Error::other(
                "Kernel protection lost in a runtime session",
            ));
        }
        cancellation.store(true, Ordering::Release);
        for (_, stream) in &workers {
            let _ = stream.shutdown(std::net::Shutdown::Both);
        }
        for (worker, _) in workers {
            if worker.join().is_err() {
                protection_error.get_or_insert_with(|| {
                    invalid("Runtime connection worker panicked; recovery required")
                });
            }
        }
        let batch_shutdown = self.batch.join();
        // Session Drop joins its writers before QTEMP cleanup. Check durable
        // settlement only after those joins, including handles drained there.
        let spool_shutdown = self.messages.stop_spool();
        match protection_error {
            Some(error) => Err(error),
            None => batch_shutdown.and(spool_shutdown),
        }
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        if fs::symlink_metadata(&self.socket)
            .is_ok_and(|metadata| metadata.ino() == self.socket_inode)
        {
            let _ = fs::remove_file(&self.socket);
        }
    }
}

struct ActiveConnection(Arc<AtomicUsize>);
impl Drop for ActiveConnection {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}
fn reap_connections(
    workers: &mut Vec<(std::thread::JoinHandle<()>, UnixStream)>,
) -> io::Result<()> {
    let mut failure = None;
    let mut index = 0;
    while index < workers.len() {
        if workers[index].0.is_finished() {
            if workers.swap_remove(index).0.join().is_err() {
                failure.get_or_insert_with(|| {
                    invalid("Runtime connection worker panicked; recovery required")
                });
            }
        } else {
            index += 1;
        }
    }
    failure.map_or(Ok(()), Err)
}

struct Session {
    own_services: Option<Arc<activation::binder::imports::resources::host::admission::Provisioner>>,
    own_embedding: Option<Arc<own_services::ReviewedEmbedding>>,
    candidate_cl_ingress: Option<String>,
    resource_job: Option<Arc<activation::binder::imports::resources::host::lifecycle::JobMark>>,
    job_id: String,
    context: crate::context::ExecutionContext,
    directory: PathBuf,
    database: Option<Box<dyn crate::data::JobSession>>,
    toolchain: Option<Arc<compile::Toolchain>>,
    peer: PeerCredentials,
    call_depth: usize,
    worker_group: Option<Arc<job_cgroup::Group>>,
    images: call::Images,
    batch: Option<Arc<batch::Manager>>,
    messages: Option<Arc<messages::Manager>>,
    interactive_log: Option<Arc<interactive_log::Manager>>,
    interactive_history_failed: bool,
    control: Option<Arc<batch::Control>>,
    batch_policy: Option<crate::scheduler::ExecutionPolicy>,
    batch_host_execution_seconds: Option<u64>,
    kernel_guard: Option<KernelGuard>,
    batch_binding: Option<crate::scheduler::QueueBinding>,
    writer_channel: Option<UnixStream>,
    writer_shutdown: Option<Arc<AtomicBool>>,
    writer_catalog: Option<Arc<std::sync::RwLock<()>>>,
    writer_stop: Option<Arc<AtomicBool>>,
    writer_ancestor_stops: Vec<Arc<AtomicBool>>,
    owns_directory: bool,
    end_cleanup_claimed: bool,
    session_cleanup_attempted: bool,
    resource_cleanup_attempted: bool,
    directory_identity: Option<(u64, u64)>,
    terminal_namespace: Option<Arc<signoff::Namespace>>,
    library_use: lifetime::LibraryUse,
    // All Session resources are destroyed before this original lease.
    lifetime: lifetime::Lease,
}

impl Session {
    fn close_database(&mut self) -> io::Result<()> {
        if let Some(database) = self.database.as_mut() {
            let closed = database.close();
            if let Some(observation) = database.close_observation()
                && let Some(control) = &self.control
            {
                control.note_sql_close(self, observation);
            }
            closed.map_err(io::Error::other)?;
            self.database.take();
        }
        Ok(())
    }
    fn writer_snapshot(&self, stop: Arc<AtomicBool>) -> io::Result<Self> {
        self.writer_live()?;
        let channel = self
            .writer_channel
            .as_ref()
            .ok_or_else(|| invalid("Live service connection required for continuous writer"))?
            .try_clone()?;
        let mut writer_ancestor_stops = self.writer_ancestor_stops.clone();
        if let Some(stop) = &self.writer_stop {
            writer_ancestor_stops.push(stop.clone());
        }
        let snapshot = Self {
            own_services: None,
            own_embedding: None,
            candidate_cl_ingress: None,
            job_id: self.job_id.clone(),
            context: self.context.clone(),
            directory: self.directory.clone(),
            database: None,
            toolchain: None,
            peer: self.peer,
            call_depth: self.call_depth,
            worker_group: self.worker_group.clone(),
            images: call::Images::default(),
            resource_job: None,
            batch: self.batch.clone(),
            messages: None,
            interactive_log: None,
            interactive_history_failed: false,
            control: self.control.clone(),
            batch_policy: self.batch_policy.clone(),
            batch_host_execution_seconds: self.batch_host_execution_seconds,
            kernel_guard: self.kernel_guard.clone(),
            batch_binding: self.batch_binding.clone(),
            writer_channel: Some(channel),
            writer_shutdown: self.writer_shutdown.clone(),
            writer_catalog: self.writer_catalog.clone(),
            writer_stop: Some(stop),
            writer_ancestor_stops,
            owns_directory: false,
            end_cleanup_claimed: false,
            session_cleanup_attempted: false,
            resource_cleanup_attempted: false,
            directory_identity: None, // A lifetime lease is not namespace-disposal authority.
            terminal_namespace: self.terminal_namespace.clone(),
            library_use: self.lifetime.register_libraries(&self.context)?,
            lifetime: self.lifetime.clone(),
        };
        snapshot.lifetime.check_root(&snapshot.context.root)?;
        Ok(snapshot)
    }
    fn writer_live(&self) -> io::Result<()> {
        self.lifetime.check_root(&self.context.root)?;
        if self
            .writer_stop
            .as_ref()
            .is_some_and(|s| s.load(Ordering::Acquire))
            || self
                .writer_ancestor_stops
                .iter()
                .any(|s| s.load(Ordering::Acquire))
            || self
                .writer_shutdown
                .as_ref()
                .is_some_and(|s| s.load(Ordering::Acquire))
        {
            return Err(invalid("Continuous writer stopping"));
        }
        if let Some(channel) = &self.writer_channel {
            let mut fd = libc::pollfd {
                fd: channel.as_raw_fd(),
                events: libc::POLLRDHUP,
                revents: 0,
            };
            if unsafe { libc::poll(&mut fd, 1, 0) } < 0 {
                return Err(io::Error::last_os_error());
            }
            if fd.revents & (libc::POLLRDHUP | libc::POLLHUP | libc::POLLERR | libc::POLLNVAL) != 0
            {
                return Err(invalid("Continuous writer initiating connection closed"));
            }
        }
        Ok(())
    }
    #[cfg(test)]
    fn create(
        root: &Path,
        peer: PeerCredentials,
        database: Option<Arc<dyn crate::data::Engine>>,
    ) -> io::Result<Self> {
        Self::create_with_lifetime(root, peer, database, lifetime::fixture_lease(root)?)
    }

    fn create_with_lifetime(
        root: &Path,
        peer: PeerCredentials,
        database: Option<Arc<dyn crate::data::Engine>>,
        lifetime: lifetime::Lease,
    ) -> io::Result<Self> {
        lifetime.check_root(root)?;
        let identity = crate::identity::account_identity(peer.uid, peer.gid)?;
        let mut random = [0u8; 16];
        File::open("/dev/urandom")?.read_exact(&mut random)?;
        let job_id = random
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        let directory = root.join(".jobs").join(&job_id);
        fs::DirBuilder::new().mode(0o700).create(&directory)?;
        let context = crate::context::ExecutionContext {
            identity,
            root: root.into(),
            qtemp: directory.join("QTEMP"),
            current_library: "QGPL".into(),
            library_list: vec!["QTEMP".into(), "QGPL".into(), "QSYS".into()],
        };
        let mut session = Self {
            own_services: None,
            own_embedding: None,
            candidate_cl_ingress: None,
            job_id,
            library_use: lifetime.register_libraries(&context)?,
            context,
            directory,
            database: None,
            toolchain: None,
            peer,
            call_depth: 0,
            worker_group: None,
            images: call::Images::default(),
            resource_job: None,
            batch: None,
            messages: None,
            interactive_log: None,
            interactive_history_failed: false,
            control: None,
            batch_policy: None,
            batch_host_execution_seconds: None,
            kernel_guard: None,
            batch_binding: None,
            writer_channel: None,
            writer_shutdown: None,
            writer_catalog: None,
            writer_stop: None,
            writer_ancestor_stops: Vec::new(),
            owns_directory: true,
            end_cleanup_claimed: false,
            session_cleanup_attempted: false,
            resource_cleanup_attempted: false,
            directory_identity: None,
            terminal_namespace: None,
            lifetime,
        };
        session.lifetime.check_root(root)?;
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&session.context.qtemp)?;
        crate::context::with_context(&session.context, || {
            crate::object::catalog_object(
                &session.context.qtemp,
                "*LIB",
                Some("LIB"),
                Some("Job temporary library"),
            )
        })
        .map_err(io::Error::other)?;
        let metadata = session.directory.symlink_metadata()?;
        if !metadata.is_dir() || metadata.file_type().is_symlink() {
            return Err(invalid("Owned Session directory changed during creation"));
        }
        session.directory_identity = Some((metadata.dev(), metadata.ino()));
        session.lifetime.check_root(root)?;
        session.database =
            crate::data::open_session(database, DataAuthority::for_session(&session)?)
                .map_err(io::Error::other)?;
        session.lifetime.check_root(root)?;
        Ok(session)
    }

    fn info(&self) -> SessionInfo {
        SessionInfo {
            job_id: self.job_id.clone(),
            profile: self.context.identity.profile.clone(),
            uid: self.context.identity.uid,
            current_library: self.context.current_library.clone(),
            library_list: self.context.library_list.clone(),
        }
    }

    fn library_context(
        &self,
        command: &str,
        raw: &str,
    ) -> io::Result<crate::context::ExecutionContext> {
        let mut context = self.context.clone();
        let fields = crate::cl::parse_fields(raw).map_err(invalid)?;
        let allowed: &[&str] = match command {
            "CHGCURLIB" => &["LIB", "CURLIB"],
            "ADDLIBLE" => &["LIB", "POSITION"],
            "CHGLIBL" => &["LIBL"],
            _ => &["LIB"],
        };
        if fields.keys().any(|key| !allowed.contains(&key.as_str())) {
            return Err(invalid("Unsupported library parameter"));
        }
        let value = fields
            .get(if command == "CHGLIBL" { "LIBL" } else { "LIB" })
            .or_else(|| fields.get("CURLIB"))
            .ok_or_else(|| invalid("Library parameter required"))?;
        if fields.contains_key("LIB") && fields.contains_key("CURLIB") {
            return Err(invalid("Duplicate current-library parameter"));
        }
        let libraries = if command == "CHGLIBL" {
            value
                .split_whitespace()
                .map(str::to_ascii_uppercase)
                .collect::<Vec<_>>()
        } else {
            vec![value.to_ascii_uppercase()]
        };
        if libraries.is_empty()
            || libraries.len() > 250
            || libraries
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                != libraries.len()
        {
            return Err(invalid("Invalid or duplicate library list"));
        }
        for library in &libraries {
            crate::context::with_context(&self.context, || -> io::Result<()> {
                let path = crate::object::resolve_library_path(&self.context.root, library)
                    .map_err(io::Error::other)?;
                if crate::object::describe_object(&path)
                    .map_err(io::Error::other)?
                    .objtype
                    != "*LIB"
                    || !crate::auth::check_authority_for_identity(
                        &path,
                        &self.context.identity,
                        crate::auth::L400Authority::Use,
                    )
                    .map_err(io::Error::other)?
                {
                    return Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        "Library unavailable",
                    ));
                }
                Ok(())
            })?;
        }
        let library = &libraries[0];
        match command {
            "CHGCURLIB" => context.current_library = library.clone(),
            "CHGLIBL" => context.library_list = libraries,
            "RMVLIBLE" => {
                let position = context
                    .library_list
                    .iter()
                    .position(|item| item == library)
                    .ok_or_else(|| invalid("Library is not in the list"))?;
                context.library_list.remove(position);
            }
            "ADDLIBLE" => {
                if context.library_list.contains(library) {
                    return Err(invalid("Library is already in the list"));
                }
                match fields
                    .get("POSITION")
                    .map(String::as_str)
                    .unwrap_or("*FIRST")
                {
                    "*FIRST" => context.library_list.insert(0, library.clone()),
                    "*LAST" => context.library_list.push(library.clone()),
                    _ => return Err(invalid("POSITION requires *FIRST or *LAST")),
                }
            }
            _ => unreachable!(),
        }
        Ok(context)
    }
    fn library_command(&mut self, command: &str, raw: &str) -> Response {
        match self.library_context(command, raw) {
            Ok(context) => {
                self.library_use.update(&context);
                self.context = context;
                Response::status("CPF0000", "Library context changed")
            }
            Err(error) => Response::status("CPF0001", error),
        }
    }

    fn execute(&mut self, request: Request) -> Response {
        let lease = self.lifetime.clone();
        crate::storage::with_runtime_lifetime(&lease, || self.execute_scoped(request))
            .unwrap_or_else(|error| Response::status("CPF9898", error))
    }

    fn execute_scoped(&mut self, request: Request) -> Response {
        if let Err(error) = self.lifetime.check_root(&self.context.root) {
            return Response::status("CPF9898", error);
        }
        if request.version != PROTOCOL_VERSION {
            return Response::status("CPF9898", "Unsupported protocol version");
        }
        let mut command = request.command.trim().to_uppercase();
        if command != "STRSQL"
            && let Err(error) = crate::cl::validate_arguments(&request.arguments)
        {
            return Response::status("CPF0006", error);
        }
        let mut raw = request.arguments.join(" ");
        if matches!(
            command.as_str(),
            "CRTPGM"
                | "CRTCMOD"
                | "CRTCLMOD"
                | "CRTCBLMOD"
                | "CRTCLPGM"
                | "CRTCBLPGM"
                | "CRTRPGPGM"
        ) {
            let result = crate::context::with_context(&self.context, || {
                let toolchain = self
                    .toolchain
                    .as_ref()
                    .ok_or_else(|| io::Error::other("Service toolchain is not configured"))?;
                Ok::<_, io::Error>(toolchain.execute(self, &command, &raw))
            });
            return Response {
                session: Some(self.info()),
                ..match result {
                    Ok(response) => response,
                    Err(error) => Response::status("CPF0001", error),
                }
            };
        }
        if command == "STRPDM" {
            let library = match crate::cl::pdm_library(&request.arguments) {
                Ok(name) => name,
                Err(error) => return Response::status("CPF0006", error),
            };
            let list = library == "*ALL";
            for name in ["STRPDM", if list { "WRKLIB" } else { "WRKOBJ" }] {
                if let Err(error) = command_catalog::authorize_compiled(self, name) {
                    return Response::status("CPF2204", error);
                }
            }
            raw = crate::cl::encode_field("LIB", &library);
            if list {
                command = "WRKLIB".into();
            }
        }
        if command == "STRSEU" {
            let (file, member) = match crate::cl::editor_target(&request.arguments) {
                Ok(values) => values,
                Err(error) => return Response::status("CPF0006", error),
            };
            raw = format!(
                "{} {} OP(READ)",
                crate::cl::encode_field("FILE", &file),
                crate::cl::encode_field("MBR", &member)
            );
            command = "L400SRC".into();
        }
        if command == "RUNSQL" {
            match crate::cl::parse_fields(&raw) {
                Ok(fields) if fields.len() == 1 && fields.contains_key("SQL") => {
                    raw = fields["SQL"].clone();
                    command = "STRSQL".into();
                }
                Ok(fields)
                    if fields.len() == 1 && fields.contains_key("BIND") && request.structured =>
                {
                    let result = (|| {
                        let input: crate::embedded_sql::wire::Request =
                            crate::embedded_sql::wire::decode(&fields["BIND"])
                                .map_err(|e| invalid(e.message))?;
                        let library = self.context.current_library.clone();
                        let database = self.database.as_mut().ok_or_else(|| {
                            invalid("Parameterized job SQL requires the configured data backend")
                        })?;
                        let reply = database.embedded_exchange(input, &library);
                        crate::embedded_sql::wire::encode(&reply).map_err(|e| invalid(e.message))
                    })();
                    return Response {
                        session: Some(self.info()),
                        ..match result {
                            Ok(payload) => Response::status("CPF0000", payload),
                            Err(e) => Response::status("CPF0001", e),
                        }
                    };
                }
                _ => {
                    return Response::status(
                        "CPF0006",
                        "RUNSQL requires SQL(statement) or structured BIND(payload)",
                    );
                }
            }
        }
        if command == "DLTMSGQ" {
            let result = self
                .messages
                .as_ref()
                .ok_or_else(|| io::Error::other("Message manager unavailable"))
                .and_then(|manager| manager.delete_queue(self, &raw));
            return Response {
                session: Some(self.info()),
                ..match result {
                    Ok(response) => response,
                    Err(error) => Response::status("CPF0001", error),
                }
            };
        }
        if command == "CRTMSGQ" {
            let result = message_queue::create(self, &raw);
            return Response {
                session: Some(self.info()),
                ..match result {
                    Ok(response) => response,
                    Err(error) => Response::status("CPF0001", error),
                }
            };
        }
        let autl = catalog::autl::handles(&command)
            || (matches!(command.as_str(), "GRTOBJAUT" | "RVKOBJAUT")
                && crate::cl::parse_fields(&raw).is_ok_and(|fields| fields.contains_key("AUTL")));
        if autl && let Err(error) = command_catalog::authorize_compiled(self, &command) {
            return Response {
                session: Some(self.info()),
                ..Response::status("CPF0001", error)
            };
        }
        if autl && catalog::autl::database::selected(&raw) {
            let result = crate::context::with_context(&self.context, || {
                let database = self.database.as_deref().ok_or_else(|| {
                    crate::data::Error::Invalid(
                        "Database lists require the configured data service".into(),
                    )
                })?;
                catalog::autl::database::execute(database, &command, &raw)
            });
            return Response {
                session: Some(self.info()),
                ..match result {
                    Ok(output) => Response {
                        tables: if request.structured {
                            output.tables
                        } else {
                            Vec::new()
                        },
                        ..Response::status("CPF0000", output.message)
                    },
                    Err(e) => Response::status("CPF0001", e.detail()),
                }
            };
        }
        // The newly configured DTAQ bound requires its current shared CMD;
        // legacy parameterless creation keeps the existing dispatch contract.
        if command == "CRTDTAQ"
            && crate::cl::parse_fields(&raw).ok().is_some_and(|fields| {
                fields.contains_key("MAXLEN")
                    || fields.contains_key("MAXENTRIES")
                    || fields.contains_key("MAXBYTES")
            })
            && let Err(error) = command_catalog::authorize_compiled(self, "CRTDTAQ")
        {
            return Response {
                session: Some(self.info()),
                ..Response::status("CPF0001", error)
            };
        }
        if data_area::handles(&command) || message_file::handles(&command) {
            if message_file::handles(&command)
                && let Err(error) = command_catalog::authorize_compiled(self, &command)
            {
                return Response {
                    session: Some(self.info()),
                    ..Response::status("CPF0001", error)
                };
            }
            let result = crate::context::with_context(&self.context, || {
                if message_file::handles(&command) {
                    message_file::execute(
                        self.database
                            .as_ref()
                            .map(|job| job.as_ref() as &dyn crate::data::CatalogLookup),
                        &command,
                        &raw,
                    )
                } else {
                    data_area::execute(
                        self.database
                            .as_ref()
                            .map(|job| job.as_ref() as &dyn crate::data::CatalogLookup),
                        &command,
                        &raw,
                    )
                }
            });
            return match result {
                Ok(output) => Response {
                    tables: if request.structured {
                        output.tables
                    } else {
                        vec![]
                    },
                    session: Some(self.info()),
                    ..Response::status("CPF0000", output.message)
                },
                Err(error) => Response {
                    session: Some(self.info()),
                    ..Response::status("CPF0001", error.detail())
                },
            };
        }
        if matches!(
            command.as_str(),
            "CRTSRCPF"
                | "WRKMBRPDM"
                | "L400SRC"
                | "CPYMBR"
                | "CPYSRCF"
                | "CHGMBRD"
                | "CHGPFM"
                | "DLTMBR"
                | "RMVM"
        ) || (command == "ADDPFM"
            && crate::context::with_context(&self.context, || source::manages(&raw)))
        {
            // The private editor adapter must recheck STRSEU even if access
            // was revoked after opening the member but before saving.
            let required = if command == "L400SRC" {
                "STRSEU"
            } else {
                &command
            };
            if (self.lifetime.requires_command_catalog()
                || command != "L400SRC"
                || request.command.eq_ignore_ascii_case("STRSEU"))
                && let Err(error) = command_catalog::authorize_compiled(self, required)
            {
                return Response {
                    session: Some(self.info()),
                    ..Response::status("CPF0001", error)
                };
            }
            let result = crate::context::with_context(&self.context, || {
                source::execute(
                    self.database
                        .as_ref()
                        .map(|job| job.as_ref() as &dyn crate::data::CatalogLookup),
                    &command,
                    &raw,
                )
            });
            let mut response = match result {
                Ok(output) => Response {
                    tables: if request.structured {
                        output.tables
                    } else {
                        vec![]
                    },
                    ..Response::status("CPF0000", output.message)
                },
                Err(error) => Response::status("CPF0001", error.detail()),
            };
            response.session = Some(self.info());
            return response;
        }
        if matches!(
            command.as_str(),
            "WRKOBJ"
                | "DSPOBJD"
                | "WRKLIB"
                | "STRPDM"
                | "DSPLIB"
                | "DLTLIB"
                | "CRTLIB"
                | "CHGOBJD"
                | "RNMOBJ"
                | "DLTOBJ"
                | "CPYOBJ"
                | "CHKOBJINT"
        ) {
            let context = self.context.clone();
            let result = crate::context::with_context(&context, || {
                if command == "DLTLIB" {
                    catalog::delete_library(self, &raw)
                } else if command == "CHKOBJINT" {
                    integrity::execute(
                        self.database
                            .as_mut()
                            .map(|job| job.as_mut() as &mut dyn crate::data::JobSession),
                        &raw,
                    )
                } else {
                    catalog::execute(
                        self.database
                            .as_mut()
                            .map(|job| job.as_mut() as &mut dyn crate::data::JobSession),
                        &command,
                        &raw,
                    )
                }
            });
            let mut response = match result {
                Ok(output) => {
                    let mut response = Response::status("CPF0000", &output.message);
                    if request.structured {
                        response.tables = output.tables;
                    }
                    response
                }
                Err(error) => Response::status("CPF0001", error.detail()),
            };
            response.session = Some(self.info());
            return response;
        }
        let database_route = match self.database.as_ref() {
            Some(database) => crate::context::with_context(&self.context, || {
                crate::data::routes_command(database.as_ref(), &command, &raw)
            }),
            None => Ok(false),
        };
        let database_route = match database_route {
            Ok(route) => route,
            Err(error) => {
                return Response {
                    session: Some(self.info()),
                    ..Response::status("CPF0001", error.detail())
                };
            }
        };
        if database_route {
            if command == "L400JRNRCV"
                && crate::cl::parse_fields(&raw)
                    .is_ok_and(|fields| fields.get("OP").is_some_and(|op| op == "RECOVER"))
                && let Err(error) = command_catalog::authorize_compiled(self, "CRTPF")
            {
                return Response::status("CPF2204", error);
            }
            let database = self.database.as_mut().expect("selected provider exists");
            let result = crate::context::with_context(&self.context, || {
                database.execute_command(&command, &raw, &self.context.current_library)
            });
            let response = match result {
                Ok(output) => {
                    let mut response = Response::status("CPF0000", &output.message);
                    if request.structured && !output.tables.is_empty() {
                        response.message = "Query completed".into();
                        response.tables = output.tables;
                    }
                    response
                }
                Err(error) => Response::status("CPF0001", error.detail()),
            };
            return Response {
                session: Some(self.info()),
                ..response
            };
        }
        if command == "RCVDTAQ"
            && crate::cl::parse_fields(&raw).ok().is_some_and(|f| {
                f.contains_key("RCVFMT")
                    || f.contains_key("MAXLEN")
                    || (request.structured && f.contains_key("KEYHEX"))
            })
        {
            let result = crate::context::with_context(&self.context, || {
                let fields = crate::cl::parse_fields(&raw).unwrap_or_default();
                if fields.contains_key("RCVFMT") || fields.contains_key("MAXLEN") {
                    crate::data_commands::receive_fifo_queue(&raw)
                } else {
                    crate::data_commands::receive_keyed_queue(&raw)
                }
            });
            return Response {
                session: Some(self.info()),
                ..match result {
                    Ok(output) => Response {
                        tables: output.tables,
                        ..Response::status("CPF0000", output.message)
                    },
                    Err(error) => Response::status(error.code, error.detail),
                }
            };
        }
        if command == "DSPDTAQ" && request.structured {
            let result = crate::context::with_context(&self.context, || {
                crate::data_commands::display_queue(&raw)
            });
            return Response {
                session: Some(self.info()),
                ..match result {
                    Ok(output) => Response {
                        tables: output.tables,
                        ..Response::status("CPF0000", output.message)
                    },
                    Err(error) => Response::status(error.code, error.detail),
                }
            };
        }
        if command == "CRTDTAQ"
            && let Some(job) = self.database.as_ref()
        {
            let checked = crate::context::with_context(&self.context, || -> Result<(), String> {
                let fields = crate::cl::parse_fields(&raw).map_err(|e| e.to_string())?;
                let spec = fields.get("DTAQ").ok_or("DTAQ is required")?;
                let path = crate::object::resolve_object_path(
                    &self.context.root,
                    spec,
                    fields.get("LIB").map(String::as_str),
                )
                .map_err(|e| e.to_string())?;
                let library = path
                    .parent()
                    .and_then(Path::file_name)
                    .and_then(|n| n.to_str())
                    .ok_or("Missing library")?;
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .ok_or("Missing object name")?;
                if job.contains_file(library, name).map_err(|e| e.detail())? {
                    return Err("Name occupied by a database file".into());
                }
                Ok(())
            });
            if let Err(error) = checked {
                return Response::status("CPF0001", error);
            }
        }
        let response = match command.as_str() {
            "CRTCMD" => {
                crate::context::with_context(&self.context, || user_command::create(self, &request))
                    .unwrap_or_else(|error| Response::status("CPF0001", error))
            }
            name if matches!(name, "GO" | "DSPMNU" | "CRTMNU")
                || (name == "CHGUSRPRF"
                    && crate::cl::parse_fields(&raw).is_ok_and(|f| f.contains_key("INLMNU"))) =>
            {
                crate::context::with_context(&self.context, || menu::command(self, name, &request))
                    .unwrap_or_else(|error| Response::status("CPF0001", error))
            }
            "WRKUSRPRF" | "CRTUSRPRF" | "CHGUSRPRF" | "DLTUSRPRF" | "DSPUSRPRF" => {
                match operations::profiles::command(self, &command, &request) {
                    Ok(response) => response,
                    Err(error) => Response::status("CPF0001", error),
                }
            }
            "L400OPS" | "DSPLOG" | "PWRDWNSYS" => match operations::command(self, &request) {
                Ok(response) => response,
                Err(error) => Response::status("CPF0001", error),
            },
            "WRKSYSVAL" | "CHGSYSVAL" => match system_values::command(self, &command, &request) {
                Ok(response) => response,
                Err(error) => Response::status("CPF0001", error),
            },
            "DSPPGM" => match program_view::command(self, &request) {
                Ok(response) => response,
                Err(error) => Response::status("CPF0001", error),
            },
            "WRKSYSSTS" => match system_status::command(self, &request) {
                Ok(response) => response,
                Err(error) => Response::status("CPF0001", error),
            },
            "DSPPOLICY" => match policy_view::command(self, &request) {
                Ok(response) => response,
                Err(error) => Response::status("CPF0001", error),
            },
            "DSPAUD" => match filesystem::audit_view::command(self, &request) {
                Ok(response) => response,
                Err(error) => Response::status("CPF0001", error),
            },
            "DSPCMD" | "WRKCMD" => match command_catalog::command(self, &request) {
                Ok(response) => response,
                Err(error) => Response::status("CPF0001", error),
            },
            _ if autl
                || matches!(
                    command.as_str(),
                    "GRTOBJAUT" | "RVKOBJAUT" | "DSPOBJAUT" | "CHKOBJAUT"
                ) =>
            {
                match crate::context::with_context(&self.context, || {
                    catalog::filesystem_authority(&command, &raw)
                }) {
                    Ok(output) => Response {
                        tables: if request.structured {
                            output.tables
                        } else {
                            Vec::new()
                        },
                        ..Response::status("CPF0000", output.message)
                    },
                    Err(error) => Response::status("CPF0001", error.detail()),
                }
            }
            "DSPLIBL" if !request.arguments.is_empty() => {
                Response::status("CPF0006", "DSPLIBL accepts no parameters")
            }
            "SESSION" | "DSPLIBL" if request.arguments.is_empty() => {
                let mut response = Response::status("CPF0000", "Session context");
                if command == "SESSION" && request.structured {
                    response
                        .tables
                        .extend(crate::context::with_context(&self.context, || {
                            menu::session_table(self)
                        }));
                }
                response
            }
            "CHGCURLIB" | "ADDLIBLE" | "RMVLIBLE" | "CHGLIBL" => {
                self.library_command(&command, &raw)
            }
            "STRSQL" => {
                match crate::context::with_context(&self.context, || {
                    crate::db::run_sql_statement(&raw, None)
                }) {
                    Ok(crate::db::SqlStatementResult::Message(message)) => {
                        Response::status("CPF0000", message)
                    }
                    Ok(crate::db::SqlStatementResult::Query(query)) => {
                        let mut lines = vec![query.columns.join("\t")];
                        lines.extend(query.rows.iter().map(|row| row.join("\t")));
                        if request.structured {
                            Response {
                                tables: vec![ResultTable {
                                    columns: query.columns,
                                    rows: query
                                        .rows
                                        .into_iter()
                                        .map(|row| row.into_iter().map(Some).collect())
                                        .collect(),
                                }],
                                ..Response::status("CPF0000", "Query completed")
                            }
                        } else {
                            Response::status("CPF0000", lines.join("\n"))
                        }
                    }
                    Err(error) => Response::status("CPF0001", error),
                }
            }
            "CRTPF" | "CRTLF" | "DSPPFM" | "WRTPFM" | "ADDPFM" | "CLRPFM" | "CRTDTAQ"
            | "SNDDTAQ" | "RCVDTAQ" | "DSPDTAQ" => {
                match crate::context::with_context(&self.context, || {
                    crate::data_commands::execute(&command, &raw)
                }) {
                    Ok(message) => Response::status("CPF0000", message),
                    Err(error) => Response::status(error.code, error.detail),
                }
            }
            "L400DSPJRN" | "L400JRNRCV" => Response::status(
                "CPF9898",
                "Journal commands require the PostgreSQL runtime data service",
            ),
            _ => Response::status(
                "CPF9898",
                "Command not yet available through the runtime service",
            ),
        };
        Response {
            session: Some(self.info()),
            ..response
        }
    }
}

fn inspect_retained_job_storage(root: &Path) -> io::Result<()> {
    for entry in fs::read_dir(root.join(".jobs"))? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.len() == 32
            && name.bytes().all(|byte| byte.is_ascii_hexdigit())
            && !entry.file_type()?.is_dir()
        {
            return Err(invalid(
                "Unexpected entry in retained private job storage; preserved",
            ));
        }
    }
    Ok(())
}

impl Drop for Session {
    fn drop(&mut self) {
        if !self.owns_directory
            || self.end_cleanup_claimed
            || self
                .control
                .as_ref()
                .is_some_and(|control| control.preserve_session_on_drop())
        {
            return;
        }
        if let Some(manager) = &self.messages {
            manager.stop_spool_session(&self.job_id);
        }
        drop(self.database.take());
        // RetainOnly: dropping local state neither proves all borrowers closed
        // nor grants namespace retirement. Keep files and cache entries intact;
        // an empty cache or a generated directory name is not disposal authority.
        // Only an explicit interactive SIGNOFF can request retirement.
    }
}

fn serve_connection(
    mut stream: UnixStream,
    root: &Path,
    database: Option<Arc<dyn crate::data::Engine>>,
    catalog_lock: Arc<std::sync::RwLock<()>>,
    kernel_guard: Option<KernelGuard>,
    toolchain: Option<Arc<compile::Toolchain>>,
    managers: Managers,
) -> io::Result<()> {
    if let Some(guard) = &kernel_guard {
        guard.check()?;
    }
    let admitted = peer_credentials(&stream).and_then(|peer| {
        peer_namespace::verify(peer.uid, peer.gid)?;
        operations::profiles::admit(root, peer.uid)?;
        Session::create_with_lifetime(root, peer, database, managers.lifetime.clone())
    });
    let mut session = match admitted {
        Ok(session) => session,
        Err(error) => {
            let _ = write_frame(&mut stream, &Response::status("CPF9898", &error));
            return Err(error);
        }
    };
    session.toolchain = toolchain;
    session.own_services = managers.own_services;
    session.own_embedding = managers.own_embedding;
    session.candidate_cl_ingress = managers.candidate_cl_ingress;
    session.kernel_guard = kernel_guard.clone();
    if let Err(error) = session.initialize_group() {
        let _ = write_frame(&mut stream, &Response::status("CPF9898", &error));
        return Err(error);
    }
    session.batch = Some(managers.batch);
    session.messages = Some(managers.messages);
    session.terminal_namespace = match signoff::Namespace::capture(&session) {
        Ok(namespace) => Some(namespace),
        // Older development kernels cannot prove descriptor-relative ownership.
        Err(error) if error.raw_os_error() == Some(libc::ENOSYS) => None,
        Err(error) => return Err(error),
    };
    if let Err(error) = managers.interactive_log.start(&session) {
        let _ = write_frame(&mut stream, &Response::status("CPF9898", &error));
        return Err(error);
    }
    let connected = managers.interactive_log.connect(&session)?;
    session.interactive_log = Some(managers.interactive_log);
    session.writer_channel = Some(stream.try_clone()?);
    session.writer_catalog = Some(catalog_lock.clone());
    session.writer_shutdown = Some(managers.shutdown);
    let mut resource_job = own_services::Job::for_channel();
    let mut requested_signoff = false;
    let result = (|| {
        loop {
            let request = match read_frame::<Request>(&mut stream) {
                Ok(request) => request,
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::UnexpectedEof | io::ErrorKind::ConnectionReset
                    ) =>
                {
                    return Ok(());
                }
                Err(error) => {
                    let _ = write_frame(&mut stream, &Response::status("CPF0006", &error));
                    return Err(error);
                }
            };
            if let Some(guard) = &kernel_guard
                && let Err(error) = guard.check()
            {
                let _ = write_frame(&mut stream, &Response::status("CPF9898", &error));
                return Err(error);
            }
            if crate::cancellation::requested() {
                return Err(io::Error::new(
                    io::ErrorKind::Interrupted,
                    "Service is stopping",
                ));
            }
            let signoff = request.command.trim().eq_ignore_ascii_case("SIGNOFF");
            connected.begin(&request.command)?;
            let mut response = execute_request_with_resources(
                &mut session,
                request,
                &catalog_lock,
                kernel_guard.as_ref(),
                &mut resource_job,
                Some(&mut stream),
            );
            if resource_job.display_poisoned() {
                return Err(invalid(
                    "Display channel ended; command framing not resumed",
                ));
            }
            if signoff && response.succeeded() {
                requested_signoff = true;
                return Ok(());
            }
            let delivery_deadline = resource_job.take_cl_delivery_deadline();
            resource_job.verify_cl_delivery(
                &mut session,
                &catalog_lock,
                kernel_guard.as_ref(),
                &mut response,
            );
            own_services::cl_job::write_candidate_response(
                &mut stream,
                &response,
                delivery_deadline,
            )?;
            connected.waiting()?;
        }
    })();
    drop(connected);
    let teardown = resource_job.finish();
    let result = match teardown {
        Some(c) if !c.teardown.succeeded() => Err(invalid(format!(
            "Resource job teardown failed, no replay: {:?}",
            c.teardown
        ))),
        _ => result,
    };
    let result = if requested_signoff && result.is_ok() && !session.interactive_history_failed {
        signoff::retire(&mut session, &catalog_lock)
    } else {
        result
    };
    let result = connection_failure::merge(result, session.close_database());
    session.interactive_log.as_ref().unwrap().finish(
        &session,
        result.is_ok() && !session.interactive_history_failed,
    )?;
    if requested_signoff {
        let response = match &result {
            Ok(()) => Response::status("CPF0000", "Signed off. Temporary library retired."),
            Err(_) => Response::status(
                "CPF9898",
                "Session closed. Temporary storage retirement unconfirmed. Inspect the job log before recovery.",
            ),
        };
        write_frame(&mut stream, &response)?;
    }
    result
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CatalogReadError {
    Busy,
    Expired,
    Cancelled,
    Poisoned,
}
// No queue/store guard or effect is held while waiting. None is immediate;
// a supplied deadline is never reset after contention or an empty poll.
fn catalog_read_before_effect(
    lock: &std::sync::RwLock<()>,
    deadline: Option<std::time::Instant>,
) -> Result<std::sync::RwLockReadGuard<'_, ()>, CatalogReadError> {
    loop {
        if crate::cancellation::requested() {
            return Err(CatalogReadError::Cancelled);
        }
        if deadline.is_some_and(|end| std::time::Instant::now() >= end) {
            return Err(CatalogReadError::Expired);
        }
        match lock.try_read() {
            Ok(guard) => return Ok(guard),
            Err(std::sync::TryLockError::Poisoned(_)) => return Err(CatalogReadError::Poisoned),
            Err(std::sync::TryLockError::WouldBlock) => {
                let Some(end) = deadline else {
                    return Err(CatalogReadError::Busy);
                };
                std::thread::sleep(
                    Duration::from_millis(2)
                        .min(end.saturating_duration_since(std::time::Instant::now())),
                );
            }
        }
    }
}

// Catalog mutations arbitrate briefly with transient readers before executing once.
// A timeout is explicit and has no effects; never retry a command after execution.
fn catalog_write_before_effect(
    lock: &std::sync::RwLock<()>,
    wait: Duration,
) -> Result<std::sync::RwLockWriteGuard<'_, ()>, (&'static str, &'static str)> {
    let end = std::time::Instant::now() + wait;
    loop {
        if crate::cancellation::requested() {
            return Err(("CPF9898", "Catalog operation cancelled before execution"));
        }
        if std::time::Instant::now() >= end {
            return Err(("CPF3202", "Catalog remains in use; operation not executed"));
        }
        match lock.try_write() {
            Ok(guard) => return Ok(guard),
            Err(std::sync::TryLockError::Poisoned(_)) => {
                return Err((
                    "CPF9898",
                    "Catalog lock unavailable; operation not executed",
                ));
            }
            Err(std::sync::TryLockError::WouldBlock) => {
                let now = std::time::Instant::now();
                if now >= end {
                    return Err(("CPF3202", "Catalog remains in use; operation not executed"));
                }
                std::thread::sleep(Duration::from_millis(2).min(end - now));
            }
        }
    }
}

fn execute_request(
    session: &mut Session,
    request: Request,
    catalog_lock: &std::sync::RwLock<()>,
    kernel_guard: Option<&KernelGuard>,
) -> Response {
    let mut resources = own_services::Job::default();
    let mut response = execute_request_with_resources(
        session,
        request,
        catalog_lock,
        kernel_guard,
        &mut resources,
        None,
    );
    if let Some(control) = session.control.clone() {
        match control.has_controlled_ending() {
            Ok(true) => {
                let closed = control.cleanup_after_return(session, &mut resources, catalog_lock);
                // A failed/partial attempt is quarantined, never retried in Drop.
                session.end_cleanup_claimed = true;
                let reconciled = control.abandon_controlled_ending();
                return Response::status(
                    "CPF9898",
                    match (closed, reconciled) {
                        (Ok(()), Ok(())) => {
                            "Controlled Resource close and Session retention observed; terminal acceptance remains closed"
                                .to_string()
                        }
                        (first, second) => format!(
                            "Controlled cleanup/recovery incomplete; no replay: {first:?}; {second:?}"
                        ),
                    },
                );
            }
            Err(error) => {
                session.end_cleanup_claimed = true;
                return Response::status(
                    "CPF9898",
                    format!("Ending persistence uncertain; no cleanup replay: {error}"),
                );
            }
            Ok(false) if control.preserve_session_on_drop() => {
                // C1 may have armed preservation before a pre-write failure.
                // Missing ledger data is not authority to run normal teardown.
                session.end_cleanup_claimed = true;
                return Response::status(
                    "CPF9898",
                    "Controlled admission not confirmed; resources and Session retained without cleanup replay",
                );
            }
            Ok(false) => {}
        }
    }
    let (completed, cleanup) = resources.finish_with_report(session);
    if let Some(control) = &session.control {
        control.note_resource_cleanup(cleanup);
    }
    if let Some(c) = completed
        && !c.teardown.succeeded()
    {
        response = Response::status(
            "CPF9898",
            format!("Resource teardown failed, no replay: {:?}", c.teardown),
        );
    }
    response
}
fn execute_request_with_resources(
    session: &mut Session,
    request: Request,
    catalog_lock: &std::sync::RwLock<()>,
    kernel_guard: Option<&KernelGuard>,
    resources: &mut own_services::Job,
    channel: Option<&mut dyn crate::display_transport::channel::Duplex>,
) -> Response {
    let lease = session.lifetime.clone();
    crate::storage::with_runtime_lifetime(&lease, || {
        signoff::with_owner(session, |session| {
            execute_request_with_resources_scoped(
                session,
                request,
                catalog_lock,
                kernel_guard,
                resources,
                channel,
            )
        })
    })
    .unwrap_or_else(|error| Response::status("CPF9898", error))
}

fn execute_request_with_resources_scoped(
    session: &mut Session,
    request: Request,
    catalog_lock: &std::sync::RwLock<()>,
    kernel_guard: Option<&KernelGuard>,
    resources: &mut own_services::Job,
    channel: Option<&mut dyn crate::display_transport::channel::Duplex>,
) -> Response {
    // Admission precedes producers such as interactive history, not just commands.
    if let Err(error) = session.lifetime.check_root(&session.context.root) {
        return Response::status("CPF9898", error);
    }
    if session.end_cleanup_claimed
        || session
            .control
            .as_ref()
            .is_some_and(|control| control.preserve_session_on_drop())
    {
        return Response::status(
            "CPF9898",
            "Controlled cleanup claimed; execution and replay are closed",
        );
    }
    if session.interactive_history_failed {
        return Response::status(
            "CPF9898",
            "Interactive history uncertain; inspect from a new authenticated session before recovery",
        );
    }
    let owner = session.batch.clone().filter(|_| session.control.is_some());
    let interactive = session
        .interactive_log
        .clone()
        .filter(|_| session.control.is_none());
    let command = request.command.trim().to_ascii_uppercase();
    let label = if !command.is_empty()
        && command.len() <= 32
        && command
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
    {
        command.as_str()
    } else if crate::cmd::application_command(&command).is_some() {
        "USERCMD"
    } else {
        "INVALID"
    };
    let intent = match owner
        .as_ref()
        .map(|owner| owner.command_event(session, label, None, None))
        .or_else(|| {
            interactive
                .as_ref()
                .map(|owner| owner.command_event(session, label, None, None))
        })
        .transpose()
    {
        Ok(intent) => intent,
        Err(error) => {
            session.interactive_history_failed = interactive.is_some();
            return Response::status(
                "CPF9898",
                format!("Job history unavailable before execution: {error}"),
            );
        }
    };
    let response = execute_request_inner(
        session,
        request,
        catalog_lock,
        kernel_guard,
        resources,
        channel,
    );
    if let Some(owner) = owner
        && let Err(error) = owner.command_event(session, label, intent, Some(&response))
    {
        return Response::status(
            "CPF9898",
            format!("Job result history uncertain; inspect effects before recovery: {error}"),
        );
    }
    if let Some(owner) = interactive
        && let Err(error) = owner.command_event(session, label, intent, Some(&response))
    {
        session.interactive_history_failed = true;
        return Response::status(
            "CPF9898",
            format!(
                "Interactive result history uncertain; inspect effects before recovery: {error}"
            ),
        );
    }
    response
}

fn execute_request_inner(
    session: &mut Session,
    mut request: Request,
    catalog_lock: &std::sync::RwLock<()>,
    kernel_guard: Option<&KernelGuard>,
    resources: &mut own_services::Job,
    channel: Option<&mut dyn crate::display_transport::channel::Duplex>,
) -> Response {
    if let Err(error) = session.lifetime.check_root(&session.context.root) {
        return Response::status("CPF9898", error);
    }
    if request.version != PROTOCOL_VERSION {
        return Response::status("CPF9898", "Unsupported protocol version");
    }
    if crate::cancellation::requested() {
        return Response::status("CPF9898", "Execution cancelled");
    }
    let command = request.command.trim().to_ascii_uppercase();
    // Apply the same admission to aliases, SQL and nested or queued requests.
    // History already holds the intent. Do this before parking resources,
    // selecting a handler, or interpreting any command arguments.
    if session.lifetime.requires_command_catalog()
        && crate::cmd::command_metadata(&command).is_some()
        && let Err(error) = command_catalog::authorize_compiled(session, &command)
    {
        return Response::status("CPF2204", format!("QSYS/{command}: {error}"));
    }
    if let Err(error) = crate::cl::normalize_selection(&command, &mut request.arguments) {
        return Response::status("CPF0006", error.message);
    }
    // SQL through an explicit statement or the structured client adapter
    // requires the same underlying authority even on a retained job.
    if command == "RUNSQL" {
        if session.lifetime.requires_command_catalog()
            && let Err(error) = command_catalog::authorize_compiled(session, "STRSQL")
        {
            return Response::status("CPF2204", format!("QSYS/STRSQL: {error}"));
        }
        if request.arguments.len() != 1
            || !matches!(
             crate::cl::named_argument(&request.arguments[0]), Ok(Some((ref keyword, _)))
                if keyword == "SQL" || (keyword == "BIND" && request.structured))
        {
            return Response::status("CPF0006", "RUNSQL requires a single SQL(statement)");
        }
    }
    if matches!(command.as_str(), "STRCMTCTL" | "COMMIT" | "ROLLBACK")
        && !request.arguments.is_empty()
    {
        return Response::status("CPF0006", "Commitment commands accept no parameters");
    }
    if command == "STRSQL" && !request.arguments.is_empty() {
        match crate::cl::sql_statement(&request.arguments.join(" ")) {
            Ok(statement) => request.arguments = vec![statement],
            Err(error) => return Response::status("CPF0006", error),
        }
    }
    if command == "CHKOBJAUT" {
        for arg in &mut request.arguments {
            if let Ok(Some((key, value))) = crate::cl::named_argument(arg)
                && key == "USER"
                && crate::cl::decode_value(&value).eq_ignore_ascii_case("*CURRENT")
            {
                *arg = crate::cl::encode_field("USER", &session.context.identity.profile);
            }
        }
    }
    // ADDPFM has two implementations. A catalog SRC member must use the
    // existing source-command policy and journal, never the SQL PF facade.
    let is_source_addpfm = |session: &Session, request: &Request| {
        let raw = request.arguments.join(" ");
        // The PG PF form accepts LIB explicitly and can resolve an
        // unqualified file from the data library list. Do not reinterpret it
        // as a separately resolved source object with the same basename.
        let explicit_source_candidate = session.database.is_none()
            || crate::cl::parse_fields(&raw).is_ok_and(|fields| {
                !fields.contains_key("LIB")
                    && fields
                        .get("FILE")
                        .and_then(|file| file.split_once('/'))
                        .is_some_and(|(library, file)| {
                            crate::object::validate_object_name(library).is_ok()
                                && crate::object::validate_object_name(file).is_ok()
                        })
            });
        explicit_source_candidate
            && crate::context::with_context(&session.context, || source::manages(&raw))
    };
    if command == "SIGNOFF" {
        if !request.arguments.is_empty()
            || channel.is_none()
            || session.terminal_namespace.is_none()
            || session.call_depth != 0
            || session.control.is_some()
            || !session.owns_directory
        {
            return Response::status(
                "CPF0001",
                "SIGNOFF requires the interactive job channel and no parameters",
            );
        }
        if let Err(error) = command_catalog::authorize_compiled(session, "SIGNOFF") {
            return Response::status("CPF2204", error);
        }
        return Response::status("CPF0000", "Interactive sign-off requested");
    }
    let source_addpfm = command == "ADDPFM" && is_source_addpfm(session, &request);
    if command == "CPYSPLF" {
        let result = spool::export::copy(
            resources,
            session,
            &request.arguments.join(" "),
            catalog_lock,
            kernel_guard,
        );
        return Response {
            session: Some(session.info()),
            ..result.unwrap_or_else(|e| Response::status("CPF0001", e))
        };
    }
    let bound = resources.bound() || session.resource_job.is_some();
    let extra = if bound {
        parked::classify(&command, &request.arguments, source_addpfm)
    } else {
        None
    };
    if let Some(access) = extra
        && let Err(error) = access.admit(session, resources)
    {
        return Response::status("CPF0001", error);
    }
    // Spool has its own durable store. It cannot take part in an unfinished
    // PostgreSQL transaction or borrow a second database connection.
    let parked_spool = bound
        && matches!(
            command.as_str(),
            "DSPOUTQ"
                | "DSPSPLF"
                | "WRKSPLF"
                | "HLDSPOOL"
                | "RLSSPOOL"
                | "CHGSPLFA"
                | "DLTSPLF"
                | "L400SPOOL"
                | "CRTDSPF"
                | "CRTPRTF"
                | "L400DSPDSP"
                | "L400DSPPRT"
                | "L400PRTF"
        );
    if parked_spool {
        if let Err(error) = resources.check_parked_job(session) {
            return Response::status("CPF0001", error);
        }
        // A display snapshot can start an interactive wait. Require an idle
        // caller too, without ending any existing unit of work on its behalf.
        if matches!(
            command.as_str(),
            "L400SPOOL"
                | "CRTDSPF"
                | "CRTPRTF"
                | "L400DSPDSP"
                | "L400DSPPRT"
                | "L400PRTF"
                | "HLDSPOOL"
                | "RLSSPOOL"
                | "CHGSPLFA"
                | "DLTSPLF"
        ) && !matches!(
            resources.with_sql(session, |s| Ok(
                s.is_usable() && s.transaction_state() == l400_sql_session::TransactionState::Idle
            )),
            Ok(true)
        ) {
            return Response::status(
                "CPF0001",
                if command == "L400DSPDSP" {
                    "Display admission requires an idle SQL job"
                } else if matches!(command.as_str(), "CRTDSPF" | "CRTPRTF") {
                    "Format creation requires an idle SQL job"
                } else {
                    "Spool admission requires an idle SQL job"
                },
            );
        }
    }
    // Parked SQL owns its cursor/generation context. Do not allow other command
    // paths to mutate that physical session outside its single resource facade.
    if bound
        && extra.is_none()
        && !parked_spool
        && (source_addpfm || !own_services::allowed_while_bound(&request))
    {
        return Response::status(
            "CPF0001",
            "Active resource application accepts integrated CALL, data/context, metadata and admission routes; other publication paths are not integrated",
        );
    }
    if !source_addpfm
        && let Some(result) =
            own_services::data_route(resources, session, &request, catalog_lock, kernel_guard)
    {
        return Response {
            session: Some(session.info()),
            ..match result {
                Ok(r) => r,
                Err(e) => Response::status("CPF0001", e),
            }
        };
    }
    if let Some(result) =
        own_services::sql_route(resources, session, &request, catalog_lock, kernel_guard)
    {
        return Response {
            session: Some(session.info()),
            ..match result {
                Ok(r) => r,
                Err(e) => Response::status("CPF0001", e),
            }
        };
    }
    if data_queue_wait::handles(&request) {
        let response = data_queue_wait::execute(session, &request, catalog_lock, kernel_guard);
        if let Some(access) = extra
            && let Err(error) = resources.check_parked_job(session)
        {
            return access.after_failure(error);
        }
        return response;
    }
    if service_program::handles(&command) {
        let borrowed = match own_services::prepare_admission_embedding(
            resources,
            session,
            &request,
            catalog_lock,
            kernel_guard,
        ) {
            Ok(provider) => provider,
            Err(e) => return Response::status("CPF0001", e),
        };
        let previous = borrowed.map(|provider| session.own_services.replace(provider));
        let result = service_program::execute(
            session,
            &command,
            &request.arguments.join(" "),
            catalog_lock,
            kernel_guard,
        );
        if let Some(previous) = previous {
            session.own_services = previous;
        }
        return Response {
            session: Some(session.info()),
            ..match result {
                Ok(r) => r,
                Err(e) => Response::status("CPF0001", e),
            }
        };
    }
    if command == "L400DSPSESSIONLOG" {
        let result = (|| {
            let _catalog = catalog_lock
                .try_read()
                .map_err(|_| invalid("Catalog busy; retry session log"))?;
            if let Some(guard) = kernel_guard {
                guard.check()?;
            }
            if filesystem::pending(&session.context.root)? {
                return Err(invalid(filesystem::RETAINED_CATALOG));
            }
            let raw = request.arguments.join(" ");
            session
                .interactive_log
                .as_ref()
                .ok_or_else(|| invalid("Interactive session log not configured"))?
                .query(session, &raw)
        })();
        return Response {
            session: Some(session.info()),
            ..match result {
                Ok(r) => r,
                Err(e) => Response::status("CPF9898", e),
            }
        };
    }
    if messages::Manager::handles(&command)
        || spool::Manager::handles_request(&command, &request.arguments.join(" "))
    {
        let result = session
            .messages
            .as_ref()
            .ok_or_else(|| io::Error::other("Message manager unavailable"))
            .and_then(|manager| {
                manager.execute(
                    session,
                    &command,
                    &request.arguments.join(" "),
                    catalog_lock,
                    kernel_guard,
                )
            });
        if let Some(access) = extra
            && let Err(error) = resources.check_parked_job(session)
        {
            return access.after_failure(error);
        }
        if parked_spool && let Err(error) = resources.check_parked_job(session) {
            return Response::status(
                "CPF9898",
                format!(
                    "Job validation failed after spool request. Check its receipt before retrying. {error}"
                ),
            );
        }
        let mut response = match result {
            Ok(response) => response,
            Err(error) => Response::status("CPF0001", error),
        };
        response.session = Some(session.info());
        if serde_json::to_vec(&response).map_or(true, |bytes| bytes.len() > MAX_FRAME) {
            return Response {
                session: Some(session.info()),
                ..Response::status(
                    "CPF9898",
                    "Command result exceeds transport limit; narrow the query",
                )
            };
        }
        return response;
    }
    if batch::objects::handles(&request.command.trim().to_ascii_uppercase()) {
        let result = (|| {
            let _locked = catalog_lock
                .try_write()
                .map_err(|_| invalid("Catalog busy; retry batch lifecycle phase"))?;
            if let Some(guard) = kernel_guard {
                guard.check()?;
            }
            if filesystem::pending(&session.context.root)? || crate::cancellation::requested() {
                return Err(invalid("Catalog recovery/cancellation required"));
            }
            let manager = session
                .batch
                .as_ref()
                .ok_or_else(|| invalid("Scheduler not configured"))?;
            batch::objects::command(manager, session, &request)
        })();
        return Response {
            session: Some(session.info()),
            ..match result {
                Ok(r) => r,
                Err(e) => Response::status("CPF9898", e.to_string()),
            }
        };
    }
    if batch::definitions::handles(&request.command.trim().to_ascii_uppercase()) {
        let result = (|| {
            let _locked = catalog_lock
                .try_write()
                .map_err(|_| invalid("Catalog busy; retry definition command"))?;
            if let Some(guard) = kernel_guard {
                guard.check()?;
            }
            if filesystem::pending(&session.context.root)? || crate::cancellation::requested() {
                return Err(invalid("Catalog recovery/cancellation required"));
            }
            batch::definitions::command(session, &request)
        })();
        if let Some(access) = extra
            && let Err(error) = resources.check_parked_job(session)
        {
            return access.after_failure(error);
        }
        return Response {
            session: Some(session.info()),
            ..match result {
                Ok(r) => r,
                Err(e) => Response::status("CPF9898", e.to_string()),
            }
        };
    }
    if batch::Manager::handles(&request.command.trim().to_ascii_uppercase()) {
        let result = (|| {
            let _locked = catalog_lock
                .try_read()
                .map_err(|_| io::Error::other("Catalog is in use; retry batch command"))?;
            if let Some(guard) = kernel_guard {
                guard.check()?;
            }
            if filesystem::pending(&session.context.root)? {
                return Err(io::Error::other(filesystem::RETAINED_CATALOG));
            }
            session
                .batch
                .as_ref()
                .ok_or_else(|| io::Error::other("Scheduler is not configured"))
                .and_then(|owner| owner.command(session, &request))
        })();
        if let Some(access) = extra
            && let Err(error) = resources.check_parked_job(session)
        {
            return access.after_failure(error);
        }
        let response = Response {
            session: Some(session.info()),
            ..match result {
                Ok(response) => response,
                Err(error) => Response::status("CPF0001", error),
            }
        };
        return if serde_json::to_vec(&response).map_or(true, |bytes| bytes.len() > MAX_FRAME) {
            Response::status(
                "CPF9898",
                "Scheduler result exceeds transport limit; select one JOB",
            )
        } else {
            response
        };
    }
    if crate::cmd::application_command(&command).is_some() {
        let result = call::execute_program(
            session,
            &request.arguments,
            catalog_lock,
            kernel_guard,
            resources,
            Some(&command),
        );
        return Response {
            session: Some(session.info()),
            ..call::completion(result)
        };
    }
    if request.command.trim().eq_ignore_ascii_case("CALL") {
        if call::inspection::requested(&request.arguments) {
            let result = call::inspection::execute(
                session,
                &request.arguments,
                catalog_lock,
                kernel_guard,
                resources,
                channel,
            );
            return Response {
                session: Some(session.info()),
                ..call::completion(result)
            };
        }
        if let Some(response) = own_services::cl_job::candidate(
            resources,
            session,
            &request,
            catalog_lock,
            kernel_guard,
        ) {
            return response;
        }
        let result = own_services::execute_call(
            resources,
            session,
            &request.arguments,
            catalog_lock,
            kernel_guard,
            channel,
        )
        .unwrap_or_else(|| {
            call::execute_with_resources(
                session,
                &request.arguments,
                catalog_lock,
                kernel_guard,
                resources,
            )
        });
        return Response {
            session: Some(session.info()),
            ..call::completion(result)
        };
    }
    let root = session.context.root.clone();
    let command = request.command.trim().to_ascii_uppercase();
    let saving = data_area::backup::commands::handles(&command);
    let exclusive = saving
        || (command == "L400JRNRCV"
            && parked::classify(&command, &request.arguments, false)
                == Some(parked::Access::Catalog))
        || matches!(
            command.as_str(),
            "CRTLIB"
                | "DLTLIB"
                | "CHGUSRPRF"
                | "DLTUSRPRF"
                | "CHGSYSVAL"
                | "CRTPGM"
                | "CRTCMOD"
                | "CRTCLMOD"
                | "CRTCBLMOD"
                | "CRTCLPGM"
                | "CRTCBLPGM"
                | "CRTRPGPGM"
                | "CRTSRCPF"
                | "ADDPFM"
                | "L400SRC"
                | "CPYMBR"
                | "CPYSRCF"
                | "CHGMBRD"
                | "CHGPFM"
                | "DLTMBR"
                | "RMVM"
                | "CRTPF"
                | "CRTLF"
                | "CRTDTAQ"
                | "CRTDTAARA"
                | "CRTCMD"
                | "CRTMNU"
                | "CRTMSGF"
                | "CRTMSGQ"
                | "DLTMSGQ"
                | "ADDMSGD"
                | "CHGDTAARA"
                | "CHGOBJD"
                | "RNMOBJ"
                | "DLTOBJ"
                | "CPYOBJ"
                | "CRTAUTL"
                | "ADDAUTLE"
                | "CHGAUTLE"
                | "RMVAUTLE"
                | "DLTAUTL"
                | "GRTOBJAUT"
                | "RVKOBJAUT"
        );
    let catalog_error = || match filesystem::pending(&root) {
        Ok(false) => None,
        Ok(true) => Some(filesystem::RETAINED_CATALOG),
        Err(_) => Some("Cannot inspect catalog intents"),
    };
    let execute = |session: &mut Session,
                   request: Request,
                   guard: Option<&std::sync::RwLockWriteGuard<'_, ()>>| {
        if crate::cancellation::requested() {
            return Response::status("CPF9898", "Service is stopping");
        }
        if let Some(guard) = &kernel_guard
            && let Err(error) = guard.check()
        {
            return Response::status("CPF9898", error);
        }
        if let Some(message) = catalog_error() {
            return Response::status("CPF9898", message);
        }
        if source_addpfm && !is_source_addpfm(session, &request) {
            return Response::status("CPF0001", "Source ADDPFM target changed; not sent");
        }
        if extra.is_some()
            && let Err(error) = resources.check_parked_job(session)
        {
            return Response::status("CPF0001", error);
        }
        let response = if saving {
            let Some(guard) = guard else {
                return Response::status("CPF9898", "Save requires exclusive catalog access.");
            };
            let result = crate::context::with_context(&session.context, || {
                data_area::backup::commands::execute(session, &command, &request, guard)
            });
            Response {
                session: Some(session.info()),
                ..result.unwrap_or_else(|e| Response::status("CPF0001", e))
            }
        } else {
            session.execute(request)
        };
        if let Some(access) = extra
            && let Err(error) = resources.check_parked_job(session)
        {
            return access.after_failure(error);
        }
        response
    };
    let mut response = if exclusive {
        // Existing one-second authority arbitration also applies to source/object
        // mutations. Execute exactly once only after the exclusive guard exists.
        match catalog_write_before_effect(catalog_lock, Duration::from_secs(1)) {
            Ok(guard) => execute(session, request, Some(&guard)),
            Err((code, message)) => Response::status(code, message),
        }
    } else if session.database.is_some() && matches!(command.as_str(), "STRSQL" | "RUNSQL") {
        // PostgreSQL owns SQL locks and can cancel jobs during revocation.
        let error = match catalog_lock.try_read() {
            Ok(_guard) => catalog_error(),
            Err(std::sync::TryLockError::WouldBlock) => None,
            Err(_) => Some("Catalog lock unavailable"),
        };
        if let Some(message) = error {
            Response::status("CPF9898", message)
        } else if let Some(guard) = &kernel_guard
            && let Err(error) = guard.check()
        {
            Response::status("CPF9898", error)
        } else {
            session.execute(request)
        }
    } else {
        loop {
            if crate::cancellation::requested() {
                break Response::status("CPF9898", "Execution cancelled while waiting for catalog");
            }
            match catalog_lock.try_read() {
                Ok(_guard) => break execute(session, request, None),
                Err(std::sync::TryLockError::WouldBlock) => {
                    std::thread::sleep(Duration::from_millis(2))
                }
                Err(_) => break Response::status("CPF9898", "Catalog lock unavailable"),
            }
        }
    };
    if serde_json::to_vec(&response).map_or(true, |bytes| bytes.len() > MAX_FRAME) {
        response = Response {
            session: Some(session.info()),
            ..Response::status(
                "CPF9898",
                "Result exceeds transport limit; check committed effects before retrying",
            )
        };
    }
    response
}

#[cfg(test)]
mod connection_worker_tests {
    use super::*;
    #[test]
    fn panic_is_joined_capacity_released_and_live_connections_preserved() {
        let active = Arc::new(AtomicUsize::new(3));
        let mut workers = Vec::new();
        for panic in [false, true] {
            let counter = active.clone();
            let handle = std::thread::spawn(move || {
                let _capacity = ActiveConnection(counter);
                assert!(!panic, "synthetic connection panic");
            });
            workers.push((handle, UnixStream::pair().unwrap().0));
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let counter = active.clone();
        workers.push((
            std::thread::spawn(move || {
                let _capacity = ActiveConnection(counter);
                rx.recv().unwrap();
            }),
            UnixStream::pair().unwrap().0,
        ));
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while !workers[..2].iter().all(|(handle, _)| handle.is_finished()) {
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(reap_connections(&mut workers).is_err());
        assert_eq!(workers.len(), 1);
        assert_eq!(active.load(Ordering::Relaxed), 1);
        tx.send(()).unwrap();
        workers.pop().unwrap().0.join().unwrap();
        assert_eq!(active.load(Ordering::Relaxed), 0);
        reap_connections(&mut workers).unwrap();
    }
}

#[cfg(test)]
mod catalog_contention_tests {
    use super::*;
    pub(super) fn fixture() -> (tempfile::TempDir, Session) {
        let root = tempfile::tempdir().unwrap();
        crate::bootstrap_l400_root(root.path()).unwrap();
        private_directory(&root.path().join(".jobs")).unwrap();
        filesystem::recover(root.path()).unwrap();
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
        (root, session)
    }
    pub(super) fn hold_writer(
        lock: Arc<std::sync::RwLock<()>>,
        duration: Duration,
    ) -> std::thread::JoinHandle<()> {
        let (tx, rx) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            let _write = lock.write().unwrap();
            tx.send(()).unwrap();
            std::thread::sleep(duration);
        });
        rx.recv().unwrap();
        worker
    }
    fn create_request() -> Request {
        Request {
            version: PROTOCOL_VERSION,
            command: "CRTDTAQ".into(),
            arguments: vec!["DTAQ(QGPL/ONCE)".into()],
            structured: true,
        }
    }
    #[test]
    fn catalog_contention_writer_parent_deadline_and_poison_prevent_effect() {
        let (root, mut session) = fixture();
        let catalog = std::sync::RwLock::new(());
        let start = std::time::Instant::now();
        {
            let _read = catalog.read().unwrap();
            let response = crate::cancellation::deadline(Duration::from_millis(20), || {
                execute_request(&mut session, create_request(), &catalog, None)
            });
            assert_eq!(response.code, "CPF9898");
        }
        assert!(start.elapsed() < Duration::from_millis(500));
        assert!(!root.path().join("QGPL/ONCE").exists());
        assert!(
            std::panic::catch_unwind(|| {
                let _write = catalog.write().unwrap();
                panic!("synthetic catalog poison");
            })
            .is_err()
        );
        assert_eq!(
            execute_request(&mut session, create_request(), &catalog, None).code,
            "CPF9898"
        );
        assert!(!root.path().join("QGPL/ONCE").exists());
    }
    #[test]
    fn catalog_contention_writer_persistent_reader_times_out_without_partial_object() {
        let (root, mut session) = fixture();
        let catalog = std::sync::RwLock::new(());
        let start = std::time::Instant::now();
        {
            let _read = catalog.read().unwrap();
            assert_eq!(
                execute_request(&mut session, create_request(), &catalog, None).code,
                "CPF3202"
            );
        }
        assert!(start.elapsed() >= Duration::from_millis(800));
        assert!(start.elapsed() < Duration::from_secs(3));
        assert!(!root.path().join("QGPL/ONCE").exists());
        assert_eq!(
            execute_request(&mut session, create_request(), &catalog, None).code,
            "CPF0000"
        );
        assert!(root.path().join("QGPL/ONCE").is_dir());
        assert_eq!(
            xattr::get(root.path().join("QGPL/ONCE"), crate::zfs::L400_OBJTYPE_ATTR)
                .unwrap()
                .as_deref(),
            Some(b"*DTAQ".as_slice())
        );
    }
    #[test]
    fn catalog_contention_exclusive_writer_waits_for_transient_reader_before_one_effect() {
        let (root, mut session) = fixture();
        let catalog = Arc::new(std::sync::RwLock::new(()));
        let copy = catalog.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let holder = std::thread::spawn(move || {
            let _read = copy.read().unwrap();
            tx.send(()).unwrap();
            std::thread::sleep(Duration::from_millis(30));
        });
        rx.recv().unwrap();
        let response = execute_request(
            &mut session,
            Request {
                version: PROTOCOL_VERSION,
                command: "CRTDTAQ".into(),
                arguments: vec!["DTAQ(QGPL/CONTEND)".into()],
                structured: true,
            },
            &catalog,
            None,
        );
        holder.join().unwrap();
        assert_eq!(response.code, "CPF0000", "{}", response.message);
        assert!(root.path().join("QGPL/CONTEND").is_dir());
        assert_eq!(
            xattr::get(
                root.path().join("QGPL/CONTEND"),
                crate::zfs::L400_OBJTYPE_ATTR
            )
            .unwrap()
            .as_deref(),
            Some(b"*DTAQ".as_slice())
        );
    }
}

#[cfg(test)]
mod controlled_cleanup_startup_review_tests {
    use super::*;
    #[test]
    fn name_and_root_lock_are_not_authority_to_prune_retained_namespace() {
        let (_root, session) = super::catalog_contention_tests::fixture();
        let sentinel = session.directory.join("unique-marker");
        fs::write(&sentinel, b"retained").unwrap();
        inspect_retained_job_storage(&session.context.root).unwrap();
        assert_eq!(fs::read(&sentinel).unwrap(), b"retained");
    }
    #[test]
    fn missing_scheduler_beside_job_storage_fails_before_empty_bootstrap() {
        let root = tempfile::tempdir().unwrap();
        private_directory(&root.path().join(".jobs")).unwrap();
        let directory = root.path().join(".jobs/1234567890abcdef1234567890abcdef");
        fs::create_dir(&directory).unwrap();
        let sentinel = directory.join("unique-marker");
        fs::write(&sentinel, b"retained").unwrap();
        let result = Service::bind(root.path(), &root.path().join("unused.sock"));
        assert!(result.is_err());
        assert!(
            result
                .err()
                .unwrap()
                .to_string()
                .contains("Missing scheduler metadata")
        );
        assert_eq!(fs::read(&sentinel).unwrap(), b"retained");
        assert!(!root.path().join(".scheduler/state.json").exists());
    }
}

#[cfg(test)]
mod retention_reimplementation_tests;

#[cfg(test)]
mod session_lifetime_tests;

pub(crate) mod data_authority;
pub(crate) mod sql_close;
pub(crate) use sql_close::SqlCloseObservation;
#[cfg(test)]
mod postgres_lifetime_tests;
pub(crate) use data_authority::DataAuthority;
#[cfg(test)]
mod storage_lifetime_tests;

#[cfg(test)]
mod pf_lifetime_tests;

#[cfg(test)]
mod lf_lifetime_tests;

#[cfg(test)]
mod dtaq_lifetime_tests;

#[cfg(test)]
mod pf_metadata_lifetime_tests;

#[cfg(test)]
mod catalog_attribute_lifetime_tests;

#[cfg(test)]
mod catalog_intent_inspection_tests;
