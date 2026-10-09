//! Authenticated admission and executor ownership for the durable scheduler.
mod calendar;
mod cursors;
pub(super) mod definitions;
mod legacy;
pub(super) mod objects;
mod registry;
mod resources;
mod series;
use super::{
    KernelGuard, PROTOCOL_VERSION, PeerCredentials, Request, Response, ResultTable, Session,
    compile, execute_request,
};
use crate::scheduler::{
    JobContext, JobQueue, JobResult, JobState, ProcessIdentity, Scheduler, Subsystem,
};
use std::os::unix::{fs::MetadataExt, process::ExitStatusExt};
use std::{
    collections::BTreeMap,
    fs, io,
    path::Path,
    process::ExitStatus,
    sync::{
        Arc, Mutex, RwLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread::JoinHandle,
};

fn invalid(message: impl ToString) -> io::Error {
    io::Error::other(message.to_string())
}
fn locked<T>(mutex: &Mutex<T>) -> io::Result<std::sync::MutexGuard<'_, T>> {
    mutex
        .lock()
        .map_err(|_| invalid("Batch owner lock poisoned"))
}

pub(super) struct Control {
    pub(super) state: Mutex<Processes>,
    store: Arc<Mutex<Scheduler>>,
    number: u64,
    launched: AtomicBool,
}
#[derive(Default)]
pub(super) struct Processes {
    pub(super) groups: BTreeMap<u32, ProcessIdentity>,
    primary: Option<u32>,
    outcome: Option<JobResult>,
    held: bool,
}
impl Control {
    pub(super) fn new(store: Arc<Mutex<Scheduler>>, number: u64) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(Processes::default()),
            store,
            number,
            launched: AtomicBool::new(false),
        })
    }
    pub(super) fn current_binding(
        &self,
        session: &Session,
    ) -> io::Result<crate::scheduler::SessionBinding> {
        let store = locked(&self.store)?;
        let job = &store.snapshot()?.jobs[&self.number];
        let binding = store
            .session_binding(self.number)?
            .ok_or_else(|| invalid("Worker session is not durably bound"))?;
        if binding.session.as_str() != session.job_id
            || binding.context.uid != session.peer.uid
            || binding.context.profile != session.context.identity.profile
            || !matches!(job.state, JobState::Running | JobState::RunningHeld)
        {
            return Err(invalid("Worker wait association changed"));
        }
        Ok(binding.clone())
    }
    pub(super) fn spawned(&self, pid: u32) -> io::Result<()> {
        self.launched.store(true, Ordering::Release);
        let identity = ProcessIdentity::read(pid)?;
        let mut processes = locked(&self.state)?;
        if locked(&self.store)?.snapshot()?.jobs[&self.number].state == JobState::Ending {
            return Err(invalid("Batch is ending"));
        }
        if processes.primary.is_none() {
            locked(&self.store)?.mark_started(self.number, identity.clone())?;
            processes.primary = Some(pid);
        }
        processes.groups.insert(pid, identity);
        if processes.held {
            signal(pid, libc::SIGSTOP)?;
        }
        Ok(())
    }
    pub(super) fn exited(processes: &mut Processes, pid: u32, status: ExitStatus) {
        processes.groups.remove(&pid);
        if processes.primary == Some(pid) {
            processes.outcome = Some(match status.code() {
                Some(code) => JobResult::Exit(code),
                None => JobResult::Signal(status.signal().unwrap_or(libc::SIGKILL)),
            });
        }
    }
    fn set_hold(&self, held: bool) -> io::Result<()> {
        let mut processes = locked(&self.state)?;
        if processes.groups.is_empty() {
            return Err(invalid("Worker is completing; refresh job"));
        }
        if !matches!(
            locked(&self.store)?.snapshot()?.jobs[&self.number].state,
            JobState::Running | JobState::RunningHeld
        ) {
            return Err(invalid("Job is not running"));
        }
        for identity in processes.groups.values() {
            if !identity.is_current()? {
                return Err(invalid("Worker identity changed"));
            }
        }
        let previous = processes.held;
        let change = (|| -> io::Result<()> {
            for identity in processes.groups.values() {
                signal(
                    identity.pid,
                    if held { libc::SIGSTOP } else { libc::SIGCONT },
                )?;
            }
            if held {
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(1);
                loop {
                    let stopped = processes.groups.keys().all(|pid| {
                        fs::read_to_string(format!("/proc/{pid}/status")).is_ok_and(|text| {
                            text.lines().any(|line| {
                                line.starts_with("State:")
                                    && (line.contains("T (") || line.contains("t ("))
                            })
                        })
                    });
                    if stopped {
                        break;
                    }
                    if std::time::Instant::now() >= deadline {
                        return Err(invalid("Process suspension was not acknowledged"));
                    }
                    std::thread::sleep(std::time::Duration::from_millis(2));
                }
            }
            locked(&self.store)?.acknowledge_hold(self.number, held)?;
            Ok(())
        })();
        if let Err(error) = change {
            // Child owners cannot reap while this lock is held. Restore the prior
            // process state; if that is uncertain, block dispatch for reconciliation.
            let restored = processes
                .groups
                .keys()
                .map(|pid| {
                    signal(
                        *pid,
                        if previous {
                            libc::SIGSTOP
                        } else {
                            libc::SIGCONT
                        },
                    )
                    .is_ok()
                })
                .fold(true, |restored, current| restored & current);
            if !restored {
                locked(&self.store)?.interrupt(self.number)?;
            }
            return Err(error);
        }
        processes.held = held;
        Ok(())
    }
    fn end(&self, immediate: bool) -> io::Result<()> {
        let mut processes = locked(&self.state)?;
        if processes.groups.is_empty() {
            return Err(invalid("Worker is completing; refresh job"));
        }
        for identity in processes.groups.values() {
            if !identity.is_current()? {
                return Err(invalid("Worker identity changed"));
            }
        }
        // Persist intent first. A failed signal leaves ENDING, never a false Ended.
        locked(&self.store)?.mark_ending(self.number)?;
        for identity in processes.groups.values() {
            signal(identity.pid, libc::SIGCONT)?;
            signal(
                identity.pid,
                if immediate {
                    libc::SIGKILL
                } else {
                    libc::SIGTERM
                },
            )?;
        }
        processes.held = false;
        Ok(())
    }
}
fn signal(pid: u32, signal: i32) -> io::Result<()> {
    if pid == 0 || pid > i32::MAX as u32 {
        return Err(invalid("Invalid worker process group"));
    }
    // Caller holds Control.state. The owning Child cannot reap/release this PID
    // until that lock is released, preventing PID/group reuse during control.
    if unsafe { libc::kill(-(pid as i32), signal) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub(super) fn verify_binding(
    session: &Session,
    binding: &crate::scheduler::QueueBinding,
) -> io::Result<()> {
    if crate::identity::account_identity(session.peer.uid, session.peer.gid)?
        != session.context.identity
    {
        return Err(invalid("Batch catalog peer identity changed"));
    }
    for (name, kind, id) in [
        (&binding.queue, "*JOBQ", &binding.queue_id),
        (&binding.subsystem, "*SBSD", &binding.subsystem_id),
    ] {
        Manager::authority(session, name, kind, crate::auth::L400Authority::Use)?;
        if catalog_identity(&session.context.root, name, kind)? != *id {
            return Err(invalid(
                "Batch catalog identity changed; no replacement adoption",
            ));
        }
    }
    Ok(())
}
fn catalog_identity(root: &Path, name: &str, kind: &str) -> io::Result<String> {
    crate::object::validate_object_name(name).map_err(invalid)?;
    if !fs::symlink_metadata(root.join("QSYS"))?.is_dir() {
        return Err(invalid("Batch catalog library cannot be an alias"));
    }
    let path = root.join("QSYS").join(name);
    let metadata = fs::symlink_metadata(&path)?;
    if !metadata.is_file()
        || metadata.nlink() != 1
        || crate::object::describe_object(&path)
            .map_err(invalid)?
            .objtype
            != kind
    {
        return Err(invalid("Invalid batch catalog object type/alias"));
    }
    // Require the persistent catalog xattr, never adopt an inode-only fallback.
    let id = xattr::get(&path, crate::object::L400_ID_ATTR)?
        .ok_or_else(|| invalid("Persistent batch catalog ID required"))?;
    String::from_utf8(id).map_err(invalid)
}

pub(super) struct Manager {
    store: Arc<Mutex<Scheduler>>,
    controls: Mutex<BTreeMap<u64, Arc<Control>>>,
    workers: Mutex<Vec<JoinHandle<()>>>,
    cursor_turn: AtomicU64,
    root: std::path::PathBuf,
}
impl Manager {
    pub(super) fn open(root: &Path) -> io::Result<Arc<Self>> {
        let mut store = Scheduler::open(&root.join(".scheduler"))?;
        if !store.snapshot()?.subsystems.contains_key("QBATCHSBS") {
            store.configure_subsystem(
                "QBATCHSBS",
                Subsystem {
                    active: true,
                    max_active: 1,
                },
            )?;
        }
        if !store.snapshot()?.queues.contains_key("QBATCH") {
            let queue_path = root.join("QSYS/QBATCH");
            let held = if queue_path.exists() {
                crate::read_string_attr(&queue_path, crate::storage::L400_JOBQ_STATUS_ATTR)
                    .map_err(invalid)?
                    .as_deref()
                    == Some("*HLD")
            } else {
                false
            };
            let max_active = if queue_path.exists() {
                crate::read_string_attr(&queue_path, crate::storage::L400_JOBQ_MAX_ACTIVE_ATTR)
                    .map_err(invalid)?
                    .map(|text| text.parse::<u32>().map_err(invalid))
                    .transpose()?
                    .unwrap_or(1)
            } else {
                1
            };
            store.configure_queue(
                "QBATCH",
                JobQueue {
                    subsystem: "QBATCHSBS".into(),
                    held,
                    max_active,
                },
            )?;
        }
        // Register bootstrap objects only once. Old jobs retain absent bindings;
        // re-opening never refreshes a recorded ID from the current namespace.
        if root.join("QSYS").try_exists()? {
            if !store
                .snapshot()?
                .catalog_subsystems
                .contains_key("QBATCHSBS")
                && root.join("QSYS/QBATCHSBS").try_exists()?
            {
                store.bind_catalog_subsystem(
                    "QBATCHSBS",
                    &catalog_identity(root, "QBATCHSBS", "*SBSD")?,
                )?;
            }
            if !store.snapshot()?.catalog_queues.contains_key("QBATCH")
                && store
                    .snapshot()?
                    .catalog_subsystems
                    .contains_key("QBATCHSBS")
                && root.join("QSYS/QBATCH").try_exists()?
            {
                store.bind_catalog_queue(
                    "QBATCH",
                    crate::scheduler::QueueBinding {
                        queue: "QBATCH".into(),
                        queue_id: catalog_identity(root, "QBATCH", "*JOBQ")?,
                        subsystem: "QBATCHSBS".into(),
                        subsystem_id: store.snapshot()?.catalog_subsystems["QBATCHSBS"].clone(),
                    },
                )?;
            }
        }
        super::private_directory(&root.join(".scheduler/logs"))?;
        Ok(Arc::new(Self {
            store: Arc::new(Mutex::new(store)),
            controls: Mutex::new(BTreeMap::new()),
            workers: Mutex::new(Vec::new()),
            cursor_turn: AtomicU64::new(0),
            root: root.into(),
        }))
    }
    fn authority(
        session: &Session,
        name: &str,
        kind: &str,
        authority: crate::auth::L400Authority,
    ) -> io::Result<()> {
        crate::object::validate_object_name(name).map_err(invalid)?;
        crate::context::with_context(&session.context, || {
            super::catalog::library_authority("QSYS", crate::auth::L400Authority::Use)
        })
        .map_err(invalid)?;
        let path = session.context.root.join("QSYS").join(name);
        if crate::object::describe_object(&path)
            .map_err(invalid)?
            .objtype
            != kind
            || !crate::auth::check_authority_for_identity(
                &path,
                &session.context.identity,
                authority,
            )
            .map_err(invalid)?
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Batch authority insufficient",
            ));
        }
        Ok(())
    }
    fn queue_binding<'a>(
        snapshot: &'a crate::scheduler::Snapshot,
        queue: &str,
    ) -> io::Result<&'a crate::scheduler::QueueBinding> {
        snapshot
            .catalog_queues
            .get(queue)
            .ok_or_else(|| invalid("Queue catalog association not pinned"))
    }
    fn job_binding(
        job: &crate::scheduler::ScheduledJob,
    ) -> io::Result<&crate::scheduler::QueueBinding> {
        job.binding.as_ref().ok_or_else(|| {
            invalid("Legacy job has no admitted catalog identity; no adoption/replay")
        })
    }
    pub(super) fn handles(command: &str) -> bool {
        matches!(
            command,
            "L400DSPCUR"
                | "L400CTLCUR"
                | "L400DSPSER"
                | "L400CTLSER"
                | "L400CHGBUD"
                | "L400DSPBUD"
                | "SBMJOB"
                | "WRKACTJOB"
                | "WRKUSRJOB"
                | "WRKJOB"
                | "WRKJOBQ"
                | "L400WRKSBS"
                | "L400DSPSBS"
                | "L400DSPLEG"
                | "L400RCVLEG"
                | "HLDJOBQ"
                | "RLSJOBQ"
                | "CHGJOBQ"
                | "STRSBS"
                | "ENDSBS"
                | "CHGSBSD"
                | "HLDJOB"
                | "RLSJOB"
                | "ENDJOB"
                | "RCVJOB"
                | "DSPJOBLOG"
        )
    }
    pub(super) fn command(&self, session: &Session, request: &Request) -> io::Result<Response> {
        let identity = crate::identity::account_identity(session.peer.uid, session.peer.gid)?;
        if identity.uid != session.context.identity.uid
            || identity.profile != session.context.identity.profile
            || identity.group_ids != session.context.identity.group_ids
            || identity.groups != session.context.identity.groups
        {
            return Err(invalid(
                "Authenticated batch identity changed; open a fresh session",
            ));
        }
        crate::cl::validate_arguments(&request.arguments).map_err(invalid)?;
        let command = request.command.trim().to_ascii_uppercase();
        let fields = crate::cl::parse_fields(&request.arguments.join(" ")).map_err(invalid)?;
        let allowed: &[&str] = match command.as_str() {
            "L400DSPCUR" => &["CURSOR"],
            "L400CTLCUR" => &["CURSOR", "ACTION", "REVIEW", "CONFIRM"],
            "L400DSPSER" => &["SERIES"],
            "L400CTLSER" => &["SERIES", "ACTION", "REVIEW", "CONFIRM"],
            "L400CHGBUD" => &["SCOPE", "OBJ", "OBJID", "ASMB", "CONFIRM"],
            "L400DSPBUD" => &["SCOPE", "OBJ", "OBJID"],
            "L400DSPLEG" => &["JOB"],
            "L400RCVLEG" => &["JOB", "LIBID", "REVIEW", "CONFIRM"],
            "L400WRKSBS" => &[],
            "L400DSPSBS" => &["SBS", "OBJID"],
            "SBMJOB" => &[
                "CMD", "JOB", "JOBQ", "JOBPTY", "JOBD", "RTGDTA", "AT", "TIMEZONE", "FOLD",
                "MISSED", "GRACE", "REPEAT", "COUNT", "WINDOW",
            ],
            "WRKJOBQ" | "HLDJOBQ" | "RLSJOBQ" => &["JOBQ"],
            "CHGJOBQ" => &["JOBQ", "MAXACT"],
            "STRSBS" | "ENDSBS" => &["SBS"],
            "CHGSBSD" => &["SBS", "MAXACT"],
            "WRKACTJOB" => &[],
            "WRKUSRJOB" => &["USER"],
            "ENDJOB" => &["JOB", "OPTION"],
            "RCVJOB" => &["JOB", "CONFIRM"],
            _ => &["JOB"],
        };
        if fields.keys().any(|key| !allowed.contains(&key.as_str())) {
            return Err(invalid("Unsupported scheduler parameter"));
        }
        let option = fields.get("OPTION").map_or("*CNTRLD", String::as_str);
        if command == "ENDJOB" && !["*CNTRLD", "*IMMED"].contains(&option) {
            return Err(invalid("Invalid ENDJOB OPTION"));
        }
        let user = fields.get("USER").map_or("*CURRENT", String::as_str);
        if command == "WRKUSRJOB" && !["*CURRENT", "*ALL"].contains(&user) {
            return Err(invalid("WRKUSRJOB currently supports USER(*CURRENT|*ALL)"));
        }
        let mut store = locked(&self.store)?;
        if matches!(command.as_str(), "L400DSPCUR" | "L400CTLCUR") {
            return cursors::command(session, &mut store, &command, &fields);
        }
        if matches!(command.as_str(), "L400DSPSER" | "L400CTLSER") {
            return series::command(session, &mut store, &command, &fields);
        }
        if matches!(command.as_str(), "L400CHGBUD" | "L400DSPBUD") {
            return resources::command(session, &mut store, &command, &fields);
        }
        if matches!(command.as_str(), "L400DSPLEG" | "L400RCVLEG") {
            return legacy::command(session, &mut store, &command, &fields);
        }
        if matches!(command.as_str(), "L400WRKSBS" | "L400DSPSBS") {
            return registry::command(session, store.snapshot()?, &command, &fields);
        }
        if command == "SBMJOB" {
            let (effective, mut definition) =
                definitions::admission(session, fields.get("JOBD").map(String::as_str))?;
            let queue_name = fields
                .get("JOBQ")
                .map_or(
                    definition
                        .as_ref()
                        .map_or("QBATCH", |(d, _)| d.queue.as_str()),
                    String::as_str,
                )
                .to_ascii_uppercase();
            let queue = queue_name.as_str();
            Self::authority(session, queue, "*JOBQ", crate::auth::L400Authority::Use)?;
            let subsystem = &store
                .snapshot()?
                .queues
                .get(queue)
                .ok_or_else(|| invalid("Queue not associated with scheduler"))?
                .subsystem;
            Self::authority(session, subsystem, "*SBSD", crate::auth::L400Authority::Use)?;
            let binding = Self::queue_binding(store.snapshot()?, queue)?;
            verify_binding(session, binding)?;
            if let Some(data) = fields.get("RTGDTA") {
                let (_, policy) = definition
                    .as_mut()
                    .ok_or_else(|| invalid("RTGDTA requires an immutable JOBD"))?;
                *policy =
                    definitions::routing::admit(session, policy, binding, data, store.snapshot()?)?;
            }
            let text = fields
                .get("CMD")
                .ok_or_else(|| invalid("CMD is required"))?;
            let tokens = crate::cl::tokenize(text).map_err(invalid)?;
            if tokens
                .first()
                .is_none_or(|word| !word.eq_ignore_ascii_case("CALL"))
            {
                return Err(invalid(
                    "This scheduler executor currently requires CMD(CALL PGM(...)); other command executors remain pending",
                ));
            }
            let (program, library, _) = super::call::parameters(&tokens[1..])?;
            let path = crate::context::with_context(&effective, || {
                crate::object::resolve_object_path(&self.root, &program, library.as_deref())
            })
            .map_err(invalid)?;
            if path.starts_with(&session.context.qtemp) {
                return Err(invalid("Pending batch cannot reference submitting QTEMP"));
            }
            // Resolve now, and check again at dispatch. No untrusted executable path.
            crate::context::with_context(&effective, || {
                super::call::admit(&self.root, &program, library.as_deref())
            })?;
            let identity = &session.context.identity;
            let context = JobContext {
                uid: identity.uid,
                gid: session.peer.gid,
                supplementary_gids: identity.group_ids.clone(),
                profile: identity.profile.clone(),
                current_library: effective.current_library.clone(),
                library_list: effective.library_list.clone(),
            };
            let priority = fields.get("JOBPTY").map_or(
                Ok(definition.as_ref().map_or(50, |(d, _)| d.priority)),
                |text| text.parse::<u8>().map_err(invalid),
            )?;
            let plan = calendar::plan(&fields)?;
            let admission = crate::scheduler::calendar::Admission {
                name: fields.get("JOB").map_or("QBATCH", String::as_str).into(),
                queue: queue.into(),
                command: text.into(),
                context,
                priority,
                policy: definition.map(|(_, p)| p),
            };
            let number = match plan {
                calendar::Plan::Cursor(c) => {
                    let template = crate::scheduler::cursors::Template {
                        admission,
                        start_local: c.start_local,
                        zone: c.zone,
                        cadence: c.cadence,
                        fold: c.fold,
                        grace: c.grace,
                        missed: c.missed,
                        window: c.window,
                    };
                    cursors::authorize(session, binding)?;
                    store.submit_cursor(template)?
                }
                calendar::Plan::Single(o) => store.submit_occurrence(admission, o)?,
                calendar::Plan::Recurring(cadence, v) => {
                    store.submit_recurring_series(admission, v, cadence)?
                }
            };
            return Ok(Response::status(
                "CPF0000",
                format!("Job {number} submitted durably"),
            ));
        }
        if matches!(
            command.as_str(),
            "WRKJOBQ" | "HLDJOBQ" | "RLSJOBQ" | "CHGJOBQ"
        ) {
            let queue_name = fields
                .get("JOBQ")
                .map_or("QBATCH", String::as_str)
                .to_ascii_uppercase();
            let queue = queue_name.as_str();
            Self::authority(
                session,
                queue,
                "*JOBQ",
                if command == "WRKJOBQ" {
                    crate::auth::L400Authority::Use
                } else {
                    crate::auth::L400Authority::All
                },
            )?;
            verify_binding(session, Self::queue_binding(store.snapshot()?, queue)?)?;
            let mut settings = store
                .snapshot()?
                .queues
                .get(queue)
                .cloned()
                .ok_or_else(|| invalid("Queue not associated with scheduler"))?;
            if command != "WRKJOBQ" {
                if command == "CHGJOBQ" {
                    settings.max_active = fields
                        .get("MAXACT")
                        .ok_or_else(|| invalid("MAXACT is required"))?
                        .parse()
                        .map_err(invalid)?;
                } else {
                    settings.held = command == "HLDJOBQ";
                }
                store.configure_queue(queue, settings.clone())?;
            }
            return Ok(Response::status(
                "CPF0000",
                format!(
                    "{queue} subsystem={} held={} max_active={}",
                    settings.subsystem, settings.held, settings.max_active
                ),
            ));
        }
        if matches!(command.as_str(), "STRSBS" | "ENDSBS" | "CHGSBSD") {
            let subsystem_name = fields
                .get("SBS")
                .ok_or_else(|| invalid("SBS is required"))?
                .to_ascii_uppercase();
            let subsystem = subsystem_name.as_str();
            Self::authority(session, subsystem, "*SBSD", crate::auth::L400Authority::All)?;
            let expected = store
                .snapshot()?
                .catalog_subsystems
                .get(subsystem)
                .ok_or_else(|| invalid("Subsystem catalog identity not pinned"))?;
            if catalog_identity(&self.root, subsystem, "*SBSD")? != *expected {
                return Err(invalid("Subsystem catalog identity changed"));
            }
            let mut settings = store
                .snapshot()?
                .subsystems
                .get(subsystem)
                .cloned()
                .ok_or_else(|| invalid("Subsystem not configured"))?;
            if command == "CHGSBSD" {
                settings.max_active = fields
                    .get("MAXACT")
                    .ok_or_else(|| invalid("MAXACT is required"))?
                    .parse()
                    .map_err(invalid)?;
            } else {
                settings.active = command == "STRSBS";
            }
            store.configure_subsystem(subsystem, settings)?;
            return Ok(Response::status(
                "CPF0000",
                "Subsystem dispatch updated; existing jobs retain their lifecycle",
            ));
        }
        let admin = |job: &crate::scheduler::ScheduledJob| {
            session.context.identity.uid == job.context.uid
                || (Self::job_binding(job)
                    .and_then(|b| verify_binding(session, b))
                    .is_ok()
                    && Self::authority(
                        session,
                        &job.queue,
                        "*JOBQ",
                        crate::auth::L400Authority::All,
                    )
                    .is_ok())
        };
        if matches!(command.as_str(), "WRKACTJOB" | "WRKUSRJOB" | "WRKJOB") {
            let number = fields
                .get("JOB")
                .map(|text| text.parse::<u64>().map_err(invalid))
                .transpose()?;
            let snapshot = store.snapshot()?;
            let jobs: Vec<_> = snapshot
                .jobs
                .values()
                .filter(|job| {
                    number.is_none_or(|number| number == job.number)
                        && admin(job)
                        && (command != "WRKUSRJOB"
                            || user == "*ALL"
                            || job.context.uid == session.context.identity.uid)
                        && (command != "WRKACTJOB"
                            || matches!(
                                job.state,
                                JobState::Starting
                                    | JobState::Running
                                    | JobState::RunningHeld
                                    | JobState::Ending
                            ))
                })
                .collect();
            if number.is_some() && jobs.is_empty() {
                return Err(invalid("Job unavailable or unauthorized"));
            }
            // Job visibility grants no message read/reply authority. Historical
            // correlation requires current admission rights as well; revocation
            // hides it without altering/rebinding the durable association.
            let bindings = jobs
                .iter()
                .map(|job| {
                    if Self::job_binding(job)
                        .and_then(|b| verify_binding(session, b))
                        .is_err()
                        || Self::authority(
                            session,
                            &job.queue,
                            "*JOBQ",
                            crate::auth::L400Authority::Use,
                        )
                        .is_err()
                        || Self::authority(
                            session,
                            &snapshot.queues[&job.queue].subsystem,
                            "*SBSD",
                            crate::auth::L400Authority::Use,
                        )
                        .is_err()
                    {
                        return Ok(None);
                    }
                    Ok(store
                        .session_binding(job.number)?
                        .map(|b| b.session.as_str().to_string()))
                })
                .collect::<io::Result<Vec<_>>>()?;
            return Ok(Response {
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
                        "SESSION_ID",
                        "DUE_UTC",
                        "LOCAL_AT",
                        "TIMEZONE",
                        "TZ_DIGEST",
                        "OFFSET_SECONDS",
                        "MISSED",
                        "GRACE",
                        "SERIES_ID",
                        "ORDINAL",
                        "COUNT",
                        "CADENCE",
                        "CURSOR_ID",
                        "CURSOR_ORDINAL",
                    ]
                    .into_iter()
                    .map(str::to_string)
                    .collect(),
                    rows: jobs
                        .iter()
                        .zip(bindings)
                        .map(|(job, binding)| {
                            vec![
                                Some(job.number.to_string()),
                                Some(job.name.clone()),
                                Some(job.context.profile.clone()),
                                Some(job.context.uid.to_string()),
                                Some(job.state.to_string()),
                                Some(job.queue.clone()),
                                job.process.as_ref().map(|p| p.pid.to_string()),
                                job.result.as_ref().map(|r| format!("{r:?}")),
                                Some(snapshot.queues[&job.queue].subsystem.clone()),
                                Some(job.command.clone()),
                                Some(format!("{:?}", job.state)),
                                binding,
                                job.occurrence.as_ref().map(|o| o.due_utc.to_string()),
                                job.occurrence.as_ref().map(|o| o.local.clone()),
                                job.occurrence.as_ref().map(|o| o.timezone.clone()),
                                job.occurrence.as_ref().map(|o| o.timezone_digest.clone()),
                                job.occurrence
                                    .as_ref()
                                    .map(|o| o.offset_seconds.to_string()),
                                job.occurrence.as_ref().map(|o| format!("{:?}", o.missed)),
                                job.occurrence.as_ref().map(|o| o.grace_seconds.to_string()),
                                job.series.as_ref().map(|s| s.first_number.to_string()),
                                job.series.as_ref().map(|s| s.ordinal.to_string()),
                                job.series.as_ref().map(|s| s.count.to_string()),
                                job.series
                                    .as_ref()
                                    .and_then(|s| s.cadence)
                                    .map(|c| c.keyword().into()),
                                job.cursor.as_ref().map(|c| c.cursor.to_string()),
                                job.cursor.as_ref().map(|c| c.ordinal.to_string()),
                            ]
                        })
                        .collect(),
                }],
                ..Response::status(
                    "CPF0000",
                    format!(
                        "{} durable jobs\n{}",
                        jobs.len(),
                        jobs.iter()
                            .map(|job| format!(
                                "{} {} {} {:?} {} {:?}",
                                job.number,
                                job.name,
                                job.context.profile,
                                job.state,
                                job.queue,
                                job.result
                            ))
                            .collect::<Vec<_>>()
                            .join("\n")
                    ),
                )
            });
        }
        let number = fields
            .get("JOB")
            .ok_or_else(|| invalid("Persistent JOB number is required; PID is not a job identity"))?
            .parse::<u64>()
            .map_err(invalid)?;
        let job = store
            .snapshot()?
            .jobs
            .get(&number)
            .cloned()
            .ok_or_else(|| invalid("Unknown job"))?;
        if !admin(&job) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Job authority insufficient",
            ));
        }
        if command == "DSPJOBLOG" {
            use std::io::Read;
            use std::os::unix::fs::OpenOptionsExt;
            let file = fs::OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
                .open(self.root.join(format!(".scheduler/logs/{number}.log")))?;
            if !file.metadata()?.is_file() {
                return Err(invalid("Invalid job log"));
            }
            let mut bytes = Vec::new();
            file.take(256 * 1024 + 1).read_to_end(&mut bytes)?;
            if bytes.len() > 256 * 1024 {
                return Err(invalid("Job log exceeds response limit"));
            }
            return Ok(Response::status("CPF0000", String::from_utf8_lossy(&bytes)));
        }
        verify_binding(session, Self::job_binding(&job)?)?;
        if command == "RCVJOB" {
            Self::authority(
                session,
                &job.queue,
                "*JOBQ",
                crate::auth::L400Authority::All,
            )?;
            if fields.get("CONFIRM").map(String::as_str) != Some("*YES") {
                return Err(invalid(
                    "Reconciliation requires CONFIRM(*YES); inspect effects before acknowledging",
                ));
            }
            store.acknowledge_interrupted(number)?;
        } else if matches!(job.state, JobState::Queued | JobState::Held) {
            match command.as_str() {
                "HLDJOB" => store.hold_pending(number, true)?,
                "RLSJOB" => store.hold_pending(number, false)?,
                "ENDJOB" => store.cancel_pending(number)?,
                _ => return Err(invalid("Unsupported pending control")),
            }
        } else {
            drop(store);
            let control = locked(&self.controls)?
                .get(&number)
                .cloned()
                .ok_or_else(|| invalid("No owned executor; inspect recovery state"))?;
            match command.as_str() {
                "HLDJOB" => control.set_hold(true)?,
                "RLSJOB" => control.set_hold(false)?,
                "ENDJOB" => control.end(option == "*IMMED")?,
                _ => return Err(invalid("Unsupported executor control")),
            }
        }
        Ok(Response::status(
            "CPF0000",
            "Job control acknowledged; query WRKJOB for observed final result",
        ))
    }

    pub(super) fn wait_target(
        &self,
        session: &Session,
        number: u64,
    ) -> io::Result<(
        crate::scheduler::ScheduledJob,
        Option<crate::scheduler::SessionBinding>,
    )> {
        let identity = crate::identity::account_identity(session.peer.uid, session.peer.gid)?;
        if identity.uid != session.context.identity.uid
            || identity.profile != session.context.identity.profile
            || identity.group_ids != session.context.identity.group_ids
            || identity.groups != session.context.identity.groups
        {
            return Err(invalid("Authenticated job identity changed"));
        }
        let store = locked(&self.store)?;
        let job = store
            .snapshot()?
            .jobs
            .get(&number)
            .ok_or_else(|| invalid("Job unavailable"))?;
        if identity.uid != job.context.uid || identity.profile != job.context.profile {
            Self::authority(
                session,
                &job.queue,
                "*JOBQ",
                crate::auth::L400Authority::All,
            )?;
        }
        Self::authority(
            session,
            &job.queue,
            "*JOBQ",
            crate::auth::L400Authority::Use,
        )?;
        Self::authority(
            session,
            &store.snapshot()?.queues[&job.queue].subsystem,
            "*SBSD",
            crate::auth::L400Authority::Use,
        )?;
        verify_binding(session, Self::job_binding(job)?)?;
        Ok((job.clone(), store.session_binding(number)?.cloned()))
    }
    fn bind_worker(
        &self,
        session: &Session,
        job: &crate::scheduler::ScheduledJob,
        catalog: &RwLock<()>,
        guard: Option<&KernelGuard>,
    ) -> io::Result<()> {
        let _read = catalog
            .try_read()
            .map_err(|_| invalid("Catalog is in use; worker association not committed"))?;
        if let Some(guard) = guard {
            guard.check()?;
        }
        if crate::cancellation::requested() || super::filesystem::pending(&self.root)? {
            return Err(invalid(
                "Worker association cancelled or catalog recovery required",
            ));
        }
        let identity = crate::identity::account_identity(session.peer.uid, session.peer.gid)?;
        if session.context.root != self.root
            || session.peer.uid != job.context.uid
            || session.peer.gid != job.context.gid
            || identity.profile != job.context.profile
            || identity.group_ids != job.context.supplementary_gids
            || identity.profile != session.context.identity.profile
            || identity.groups != session.context.identity.groups
            || session.context.current_library != job.context.current_library
            || session.context.library_list != job.context.library_list
        {
            return Err(invalid(
                "Worker association requires current authenticated submitted context",
            ));
        }
        Self::authority(
            session,
            &job.queue,
            "*JOBQ",
            crate::auth::L400Authority::Use,
        )?;
        let subsystem = locked(&self.store)?.snapshot()?.queues[&job.queue]
            .subsystem
            .clone();
        Self::authority(
            session,
            &subsystem,
            "*SBSD",
            crate::auth::L400Authority::Use,
        )?;
        verify_binding(session, Self::job_binding(job)?)?;
        if let Some(policy) = &job.policy {
            let initial = definitions::admitted_context(session, &policy.jobd.spec)?;
            if initial.current_library != job.context.current_library
                || initial.library_list != job.context.library_list
            {
                return Err(invalid("Admitted JOBD initial context inconsistent"));
            }
        }
        definitions::verify(session)?;
        // Persist before any CALL effect, under the same authority/catalog read.
        // Recovery never regenerates/rebinds this association from PID/name.
        locked(&self.store)?.bind_session(
            job.number,
            crate::scheduler::SessionId::try_from(session.job_id.clone())?,
            &job.context,
        )
    }

    pub(super) fn tick(
        self: &Arc<Self>,
        database: Option<Arc<crate::postgres::Database>>,
        toolchain: Option<Arc<compile::Toolchain>>,
        catalog: Arc<RwLock<()>>,
        guard: Option<KernelGuard>,
        stop: Arc<AtomicBool>,
        messages: Option<Arc<super::messages::Manager>>,
    ) -> io::Result<()> {
        let mut workers = locked(&self.workers)?;
        let mut index = 0;
        while index < workers.len() {
            if workers[index].is_finished() {
                if workers.swap_remove(index).join().is_err() {
                    // Stop the owner; reopening classifies in-flight work as
                    // Interrupted instead of silently losing a worker panic.
                    return Err(invalid("Batch worker panicked; restart and reconcile jobs"));
                }
            } else {
                index += 1;
            }
        }
        drop(workers);
        self.materialize_cursors(&catalog, guard.as_ref(), &stop)?;
        let job = match locked(&self.store)?.claim_next() {
            Ok(job) => job,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => None,
            Err(error) => return Err(error),
        };
        let Some(job) = job else {
            return Ok(());
        };
        let control = Control::new(self.store.clone(), job.number);
        locked(&self.controls)?.insert(job.number, control.clone());
        let owner = self.clone();
        let worker = std::thread::spawn(move || {
            let result = crate::cancellation::scope(stop.clone(), || -> io::Result<Response> {
                let peer = PeerCredentials {
                    pid: std::process::id() as i32,
                    uid: job.context.uid,
                    gid: job.context.gid,
                };
                let mut session = Session::create(&owner.root, peer, database)?;
                if session.context.identity.profile != job.context.profile
                    || session.context.identity.group_ids != job.context.supplementary_gids
                {
                    return Err(invalid(
                        "Submitted account identity changed before dispatch",
                    ));
                }
                session.context.current_library = job.context.current_library.clone();
                session.context.library_list = job.context.library_list.clone();
                session.batch_policy = job.policy.clone();
                session.batch_binding = job.binding.clone();
                session.toolchain = toolchain;
                session.batch = Some(owner.clone());
                session.messages = messages;
                session.control = Some(control.clone());
                owner.bind_worker(&session, &job, &catalog, guard.as_ref())?;
                let tokens = crate::cl::tokenize(&job.command).map_err(invalid)?;
                Ok(execute_request(
                    &mut session,
                    Request {
                        version: PROTOCOL_VERSION,
                        command: tokens[0].clone(),
                        arguments: tokens[1..].to_vec(),
                        structured: false,
                    },
                    &catalog,
                    guard.as_ref(),
                ))
            });
            let message = match &result {
                Ok(response) => format!("{} {}", response.code, response.message),
                Err(error) => error.to_string(),
            };
            let log = crate::persistence::atomic_write(
                &owner
                    .root
                    .join(format!(".scheduler/logs/{}.log", job.number)),
                message.as_bytes(),
                0o600,
            );
            let outcome = locked(&control.state).map(|processes| processes.outcome.clone());
            let _ = locked(&owner.store).and_then(|mut store| {
                let current = store.snapshot()?.jobs[&job.number].state;
                if log.is_err() || stop.load(Ordering::Acquire) {
                    store.interrupt(job.number)
                } else if let Some(outcome) = outcome? {
                    store.finish(job.number, outcome)
                } else if current == JobState::Starting && !control.launched.load(Ordering::Acquire)
                {
                    store.finish(job.number, JobResult::LaunchError(message))
                } else {
                    store.interrupt(job.number)
                }
            });
            if let Ok(mut controls) = owner.controls.lock() {
                controls.remove(&job.number);
            }
        });
        locked(&self.workers)?.push(worker);
        Ok(())
    }
    pub(super) fn join(&self) {
        if let Ok(mut workers) = self.workers.lock() {
            for worker in workers.drain(..) {
                let _ = worker.join();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};
    pub(super) fn fixture() -> (tempfile::TempDir, Arc<Manager>, Session) {
        let root = tempfile::tempdir().unwrap();
        crate::bootstrap_l400_root(root.path()).unwrap();
        super::super::private_directory(&root.path().join(".jobs")).unwrap();
        for (name, binary) in [
            ("SLEEP", "/bin/sleep"),
            ("TRUE", "/bin/true"),
            ("FALSE", "/bin/false"),
        ] {
            let path = root.path().join("QGPL").join(name);
            fs::copy(binary, &path).unwrap();
            crate::catalog_object(&path, "*PGM", Some("C"), None).unwrap();
            crate::storage::write_toolchain_manifest(
                &path,
                "c400c",
                env!("CARGO_PKG_VERSION"),
                None,
            )
            .unwrap();
        }
        super::super::filesystem::recover(root.path()).unwrap();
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
    fn request(
        manager: &Manager,
        session: &Session,
        command: &str,
        arguments: &str,
    ) -> io::Result<Response> {
        manager.command(
            session,
            &Request {
                version: PROTOCOL_VERSION,
                command: command.into(),
                arguments: crate::cl::tokenize(arguments).unwrap(),
                structured: true,
            },
        )
    }
    fn submit(manager: &Manager, session: &Session, program: &str) -> u64 {
        let response = request(
            manager,
            session,
            "SBMJOB",
            &format!("CMD(CALL PGM(QGPL/{program})) JOB(TEST)"),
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
    fn state(manager: &Manager, number: u64) -> JobState {
        manager.store.lock().unwrap().snapshot().unwrap().jobs[&number].state
    }
    fn wait(manager: &Manager, number: u64, expected: JobState) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while state(manager, number) != expected {
            assert!(
                Instant::now() < deadline,
                "expected {expected:?}, got {:?}; job={:?}; log={:?}",
                state(manager, number),
                manager.store.lock().unwrap().snapshot().unwrap().jobs[&number],
                fs::read_to_string(manager.root.join(format!(".scheduler/logs/{number}.log")))
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    fn tick(manager: &Arc<Manager>, stop: Arc<AtomicBool>) {
        manager
            .tick(None, None, Arc::new(RwLock::new(())), None, stop, None)
            .unwrap();
    }

    #[test]
    fn replaced_queue_or_subsystem_never_adopts_pending_job_after_restart() {
        if crate::isolated_process_test(
            "service::batch::tests::replaced_queue_or_subsystem_never_adopts_pending_job_after_restart",
        ) {
            return;
        }
        for target in ["QBATCH", "QBATCHSBS"] {
            let (root, manager, session) = fixture();
            let n = submit(&manager, &session, "TRUE");
            let saved = manager.store.lock().unwrap().snapshot().unwrap().clone();
            assert!(saved.jobs[&n].binding.is_some());
            xattr::set(
                root.path().join("QSYS").join(target),
                crate::object::L400_ID_ATTR,
                b"replacement-id",
            )
            .unwrap();
            assert!(request(&manager, &session, "SBMJOB", "CMD(CALL PGM(QGPL/TRUE))").is_err());
            assert!(request(&manager, &session, "HLDJOB", &format!("JOB({n})")).is_err());
            assert!(request(&manager, &session, "HLDJOBQ", "").is_err());
            if target == "QBATCHSBS" {
                assert!(request(&manager, &session, "STRSBS", "SBS(QBATCHSBS)").is_err());
            }
            assert_eq!(manager.store.lock().unwrap().snapshot().unwrap(), &saved);
            let history = request(&manager, &session, "WRKJOB", &format!("JOB({n})")).unwrap();
            assert_eq!(history.tables[0].rows[0][11], None);
            assert!(manager.wait_target(&session, n).is_err());
            drop(manager);
            let manager = Manager::open(root.path()).unwrap();
            assert_eq!(
                manager.store.lock().unwrap().snapshot().unwrap().jobs[&n].binding,
                saved.jobs[&n].binding
            );
            tick(&manager, Arc::new(AtomicBool::new(false)));
            wait(&manager, n, JobState::Failed);
            manager.join();
            let store = manager.store.lock().unwrap();
            let job = &store.snapshot().unwrap().jobs[&n];
            assert!(
                matches!(&job.result, Some(JobResult::LaunchError(message)) if message.contains("identity changed"))
            );
            assert!(job.process.is_none());
            assert!(store.session_binding(n).unwrap().is_none());
        }
    }
    #[test]
    fn changed_catalog_id_cannot_grant_old_job_administration_or_call_admission() {
        let (root, manager, mut session) = fixture();
        let n = submit(&manager, &session, "TRUE");
        let b = manager.store.lock().unwrap().snapshot().unwrap().jobs[&n]
            .binding
            .clone()
            .unwrap();
        session.batch_binding = Some(b.clone());
        verify_binding(&session, &b).unwrap();
        let queue = root.path().join("QSYS/QBATCH");
        xattr::set(&queue, crate::object::L400_ID_ATTR, b"replacement-id").unwrap();
        assert!(
            super::super::call::execute(
                &mut session,
                &crate::cl::tokenize("PGM(QGPL/TRUE)").unwrap(),
                &RwLock::new(()),
                None
            )
            .is_err()
        );
        let other = Session::create(
            root.path(),
            PeerCredentials {
                pid: std::process::id() as i32,
                uid: 65534,
                gid: 65534,
            },
            None,
        )
        .unwrap();
        crate::auth::grant_object_authority(&queue, "NOBODY", crate::auth::L400Authority::All)
            .unwrap();
        assert!(request(&manager, &other, "WRKJOB", &format!("JOB({n})")).is_err());
        assert!(request(&manager, &other, "ENDJOB", &format!("JOB({n})")).is_err());
    }
    #[test]
    fn pinned_catalog_requires_current_authority_nss_and_unaliased_persistent_id() {
        let (root, manager, session) = fixture();
        let n = submit(&manager, &session, "TRUE");
        let b = manager.store.lock().unwrap().snapshot().unwrap().jobs[&n]
            .binding
            .clone()
            .unwrap();
        let mut other = Session::create(
            root.path(),
            PeerCredentials {
                pid: std::process::id() as i32,
                uid: 65534,
                gid: 65534,
            },
            None,
        )
        .unwrap();
        verify_binding(&other, &b).unwrap();
        let q = root.path().join("QSYS/QBATCH");
        crate::auth::grant_object_authority(&q, "NOBODY", crate::auth::L400Authority::Exclude)
            .unwrap();
        assert!(verify_binding(&other, &b).is_err());
        crate::auth::grant_object_authority(&q, "NOBODY", crate::auth::L400Authority::Use).unwrap();
        verify_binding(&other, &b).unwrap();
        other.context.identity.profile = "FORGED".into();
        assert!(verify_binding(&other, &b).is_err());
        fs::hard_link(&q, root.path().join("QSYS/ALIAS")).unwrap();
        assert!(verify_binding(&session, &b).is_err());
        fs::remove_file(root.path().join("QSYS/ALIAS")).unwrap();
        xattr::remove(&q, crate::object::L400_ID_ATTR).unwrap();
        assert!(verify_binding(&session, &b).is_err());
        assert_eq!(
            manager.store.lock().unwrap().snapshot().unwrap().jobs[&n]
                .binding
                .as_ref(),
            Some(&b)
        );
    }
    #[test]
    fn legacy_service_job_is_retained_but_not_adopted_from_bootstrap_names() {
        if crate::isolated_process_test(
            "service::batch::tests::legacy_service_job_is_retained_but_not_adopted_from_bootstrap_names",
        ) {
            return;
        }
        let (root, manager, session) = fixture();
        let n = submit(&manager, &session, "TRUE");
        let mut old = manager.store.lock().unwrap().snapshot().unwrap().clone();
        old.version = 3;
        old.catalog_subsystems.clear();
        old.catalog_queues.clear();
        old.jobs.get_mut(&n).unwrap().binding = None;
        drop(manager);
        crate::persistence::atomic_write(
            &root.path().join(".scheduler/state.json"),
            &serde_json::to_vec(&old).unwrap(),
            0o600,
        )
        .unwrap();
        let manager = Manager::open(root.path()).unwrap();
        assert!(
            manager.store.lock().unwrap().snapshot().unwrap().jobs[&n]
                .binding
                .is_none()
        );
        tick(&manager, Arc::new(AtomicBool::new(false)));
        wait(&manager, n, JobState::Failed);
        manager.join();
        let store = manager.store.lock().unwrap();
        assert!(
            matches!(&store.snapshot().unwrap().jobs[&n].result, Some(JobResult::LaunchError(m)) if m.contains("Legacy job"))
        );
        assert!(store.snapshot().unwrap().jobs[&n].process.is_none());
        drop(store);
        let fresh = submit(&manager, &session, "TRUE");
        assert_eq!(fresh, n + 1);
        tick(&manager, Arc::new(AtomicBool::new(false)));
        wait(&manager, fresh, JobState::Completed);
        manager.join();
    }

    #[test]
    fn job_description_survives_recovery_and_class_limits_are_effective() {
        if crate::isolated_process_test(
            "service::batch::tests::job_description_survives_recovery_and_class_limits_are_effective",
        ) {
            return;
        }
        let (root, m, s) = fixture();
        let definition = |c: &str, args: &str| {
            definitions::command(
                &s,
                &Request {
                    version: PROTOCOL_VERSION,
                    command: c.into(),
                    arguments: crate::cl::tokenize(args).unwrap(),
                    structured: true,
                },
            )
            .unwrap()
        };
        definition(
            "L400CRTCLS",
            "CLS(QGPL/BOUND) CPUSEC(1) MEMMB(64) TIMEOUT(1)",
        );
        definition(
            "L400CRTJOBD",
            "JOBD(QGPL/DESC) CLS(QGPL/BOUND) JOBPTY(7) CURLIB(QGPL) INLLIBL(QGPL QSYS)",
        );
        let r = request(&m, &s, "SBMJOB", "CMD(CALL PGM(QGPL/TRUE)) JOBD(QGPL/DESC)").unwrap();
        let number: u64 = r
            .message
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(
            m.store.lock().unwrap().snapshot().unwrap().jobs[&number].priority,
            7
        );
        drop(s);
        drop(m);
        let m = Manager::open(root.path()).unwrap();
        let s = Session::create(
            root.path(),
            PeerCredentials {
                pid: std::process::id() as i32,
                uid: unsafe { libc::geteuid() },
                gid: unsafe { libc::getegid() },
            },
            None,
        )
        .unwrap();
        assert_eq!(
            m.store.lock().unwrap().snapshot().unwrap().jobs[&number]
                .policy
                .as_ref()
                .unwrap()
                .cpu_seconds,
            1
        );
        tick(&m, Arc::new(AtomicBool::new(false)));
        wait(&m, number, JobState::Completed);
        m.join();
        let p = root.path().join("QGPL/LIMITS");
        fs::copy("/usr/bin/prlimit", &p).unwrap();
        crate::catalog_object(&p, "*PGM", Some("C"), None).unwrap();
        crate::storage::write_toolchain_manifest(&p, "c400c", env!("CARGO_PKG_VERSION"), None)
            .unwrap();
        let r=request(&m,&s,"SBMJOB","CMD(CALL PGM(QGPL/LIMITS) PARM('--cpu' '--as' '--noheadings' '--output' 'RESOURCE,SOFT,HARD')) JOBD(QGPL/DESC)").unwrap();
        let n: u64 = r
            .message
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        tick(&m, Arc::new(AtomicBool::new(false)));
        wait(&m, n, JobState::Completed);
        m.join();
        let log = fs::read_to_string(root.path().join(format!(".scheduler/logs/{n}.log"))).unwrap();
        assert!(log.contains("67108864"), "{log}");
        assert!(
            log.lines()
                .any(|l| l.split_whitespace().collect::<Vec<_>>() == ["CPU", "1", "1"]),
            "{log}"
        );
        let r = request(
            &m,
            &s,
            "SBMJOB",
            "CMD(CALL PGM(QGPL/SLEEP) PARM('2')) JOBD(QGPL/DESC)",
        )
        .unwrap();
        let n: u64 = r
            .message
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        tick(&m, Arc::new(AtomicBool::new(false)));
        wait(&m, n, JobState::Failed);
        m.join();
    }
    #[test]
    fn authenticated_submission_rejects_identity_parameters_and_unsupported_executor() {
        let (_root, manager, session) = fixture();
        for input in [
            "CMD(WRKSYSSTS)",
            "CMD(CALL PGM(QGPL/TRUE)) USER(ROOT)",
            "CMD(CALL PGM(QGPL/TRUE)) JOBPTY(0)",
            "CMD(CALL PGM(QGPL/TRUE)) JOBQ(MISSING)",
        ] {
            assert!(request(&manager, &session, "SBMJOB", input).is_err());
        }
        assert!(
            manager
                .store
                .lock()
                .unwrap()
                .snapshot()
                .unwrap()
                .jobs
                .is_empty()
        );
        let number = submit(&manager, &session, "TRUE");
        let store = manager.store.lock().unwrap();
        let job = &store.snapshot().unwrap().jobs[&number];
        assert_eq!(job.context.uid, session.peer.uid);
        assert_eq!(job.context.profile, session.context.identity.profile);
        assert_eq!(job.context.library_list, session.context.library_list);
    }
    #[test]
    fn denied_queue_and_submitting_qtemp_are_not_admitted() {
        let (root, manager, session) = fixture();
        let path = session.context.qtemp.join("TRUE");
        fs::copy("/bin/true", &path).unwrap();
        crate::catalog_object(&path, "*PGM", Some("C"), None).unwrap();
        crate::storage::write_toolchain_manifest(&path, "fixture", env!("CARGO_PKG_VERSION"), None)
            .unwrap();
        assert!(request(&manager, &session, "SBMJOB", "CMD(CALL PGM(QTEMP/TRUE))").is_err());
        let peer = Session::create(
            root.path(),
            PeerCredentials {
                pid: std::process::id() as i32,
                uid: 65534,
                gid: 65534,
            },
            None,
        )
        .unwrap();
        crate::auth::grant_object_authority(
            &root.path().join("QSYS/QBATCH"),
            "NOBODY",
            crate::auth::L400Authority::Exclude,
        )
        .unwrap();
        assert!(request(&manager, &peer, "SBMJOB", "CMD(CALL PGM(QGPL/TRUE))").is_err());
        assert!(
            manager
                .store
                .lock()
                .unwrap()
                .snapshot()
                .unwrap()
                .jobs
                .is_empty()
        );
    }
    #[test]
    fn authenticated_job_lists_distinguish_current_user_active_and_history() {
        let (_root, manager, session) = fixture();
        let own = submit(&manager, &session, "TRUE");
        let other = {
            let mut store = manager.store.lock().unwrap();
            let mut context = store.snapshot().unwrap().jobs[&own].context.clone();
            context.uid = if context.uid == 65534 { 65533 } else { 65534 };
            context.gid = context.uid;
            context.profile = "OTHER".into();
            store
                .submit("OTHER", "QBATCH", "CALL PGM(QGPL/TRUE)", context, 50)
                .unwrap()
        };
        let rows = |command, args| {
            request(&manager, &session, command, args)
                .unwrap()
                .tables
                .remove(0)
                .rows
        };
        assert_eq!(rows("WRKUSRJOB", "").len(), 1);
        assert_eq!(rows("WRKUSRJOB", "")[0][0], Some(own.to_string()));
        assert_eq!(rows("WRKUSRJOB", "USER(*ALL)").len(), 2);
        assert!(rows("WRKACTJOB", "").is_empty());
        {
            let mut store = manager.store.lock().unwrap();
            assert_eq!(store.claim_next().unwrap().unwrap().number, own);
        }
        assert_eq!(rows("WRKACTJOB", "")[0][0], Some(own.to_string()));
        manager
            .store
            .lock()
            .unwrap()
            .finish(own, JobResult::LaunchError("controlled".into()))
            .unwrap();
        assert!(rows("WRKACTJOB", "").is_empty());
        assert_eq!(rows("WRKUSRJOB", "")[0][0], Some(own.to_string()));
        assert_eq!(rows("WRKJOB", &format!("JOB({other})")).len(), 1);
        assert!(request(&manager, &session, "WRKUSRJOB", "USER(OTHER)").is_err());
    }
    #[test]
    fn worker_panic_stops_dispatch_instead_of_silently_dropping_failure() {
        let (_root, manager, session) = fixture();
        let number = submit(&manager, &session, "TRUE");
        let worker = std::thread::spawn(|| panic!("controlled worker failure"));
        while !worker.is_finished() {
            std::thread::yield_now();
        }
        manager.workers.lock().unwrap().push(worker);
        let result = manager.tick(
            None,
            None,
            Arc::new(RwLock::new(())),
            None,
            Arc::new(AtomicBool::new(false)),
            None,
        );
        assert!(result.unwrap_err().to_string().contains("panicked"));
        assert_eq!(state(&manager, number), JobState::Queued);
    }
    #[test]
    fn held_queue_keeps_jobs_persistent_and_subsystem_stop_prevents_execution() {
        if crate::isolated_process_test(
            "service::batch::tests::held_queue_keeps_jobs_persistent_and_subsystem_stop_prevents_execution",
        ) {
            return;
        }
        let (root, manager, session) = fixture();
        request(&manager, &session, "HLDJOBQ", "").unwrap();
        let number = submit(&manager, &session, "TRUE");
        assert!(
            request(
                &manager,
                &session,
                "ENDJOB",
                &format!("JOB({number}) OPTION(*INVALID)")
            )
            .is_err()
        );
        tick(&manager, Arc::new(AtomicBool::new(false)));
        assert_eq!(state(&manager, number), JobState::Queued);
        drop(manager);
        let manager = Manager::open(root.path()).unwrap();
        assert_eq!(state(&manager, number), JobState::Queued);
        request(&manager, &session, "RLSJOBQ", "").unwrap();
        request(&manager, &session, "ENDSBS", "SBS(QBATCHSBS)").unwrap();
        tick(&manager, Arc::new(AtomicBool::new(false)));
        assert_eq!(state(&manager, number), JobState::Queued);
        request(&manager, &session, "STRSBS", "SBS(QBATCHSBS)").unwrap();
        tick(&manager, Arc::new(AtomicBool::new(false)));
        wait(&manager, number, JobState::Completed);
        manager.join();
    }
    #[test]
    fn real_executor_preserves_result_log_and_cleans_independent_qtemp() {
        if crate::isolated_process_test(
            "service::batch::tests::real_executor_preserves_result_log_and_cleans_independent_qtemp",
        ) {
            return;
        }
        let (root, manager, session) = fixture();
        let number = submit(&manager, &session, "TRUE");
        tick(&manager, Arc::new(AtomicBool::new(false)));
        wait(&manager, number, JobState::Completed);
        manager.join();
        assert_eq!(fs::read_dir(root.path().join(".jobs")).unwrap().count(), 1);
        assert!(
            fs::read_to_string(root.path().join(format!(".scheduler/logs/{number}.log")))
                .unwrap()
                .contains("CPF0000")
        );
        drop(manager);
        let manager = Manager::open(root.path()).unwrap();
        assert_eq!(state(&manager, number), JobState::Completed);
        let number = submit(&manager, &session, "FALSE");
        tick(&manager, Arc::new(AtomicBool::new(false)));
        wait(&manager, number, JobState::Failed);
        manager.join();
        assert_eq!(
            manager.store.lock().unwrap().snapshot().unwrap().jobs[&number].result,
            Some(JobResult::Exit(1))
        );
    }
    #[test]
    fn native_hold_release_and_immediate_end_have_observed_effects() {
        let (_root, manager, session) = fixture();
        let response = request(
            &manager,
            &session,
            "SBMJOB",
            "CMD(CALL PGM(QGPL/SLEEP) PARM('5'))",
        )
        .unwrap();
        let number: u64 = response
            .message
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        tick(&manager, stop.clone());
        wait(&manager, number, JobState::Running);
        request(&manager, &session, "HLDJOB", &format!("JOB({number})")).unwrap();
        assert_eq!(state(&manager, number), JobState::RunningHeld);
        std::thread::sleep(Duration::from_millis(20));
        assert_eq!(state(&manager, number), JobState::RunningHeld);
        request(&manager, &session, "RLSJOB", &format!("JOB({number})")).unwrap();
        assert_eq!(state(&manager, number), JobState::Running);
        request(
            &manager,
            &session,
            "ENDJOB",
            &format!("JOB({number}) OPTION(*IMMED)"),
        )
        .unwrap();
        wait(&manager, number, JobState::Ended);
        manager.join();
        assert_eq!(
            manager.store.lock().unwrap().snapshot().unwrap().jobs[&number].result,
            Some(JobResult::Signal(libc::SIGKILL))
        );
    }
    #[test]
    fn shutdown_interrupts_owned_worker_without_resubmission() {
        if crate::isolated_process_test(
            "service::batch::tests::shutdown_interrupts_owned_worker_without_resubmission",
        ) {
            return;
        }
        let (root, manager, session) = fixture();
        let response = request(
            &manager,
            &session,
            "SBMJOB",
            "CMD(CALL PGM(QGPL/SLEEP) PARM('5'))",
        )
        .unwrap();
        let number: u64 = response
            .message
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        tick(&manager, stop.clone());
        wait(&manager, number, JobState::Running);
        stop.store(true, Ordering::Release);
        manager.join();
        assert_eq!(state(&manager, number), JobState::Interrupted);
        drop(manager);
        let manager = Manager::open(root.path()).unwrap();
        assert_eq!(state(&manager, number), JobState::Interrupted);
        assert!(manager.store.lock().unwrap().claim_next().is_err());
        assert!(request(&manager, &session, "RCVJOB", &format!("JOB({number})")).is_err());
        request(
            &manager,
            &session,
            "RCVJOB",
            &format!("JOB({number}) CONFIRM(*YES)"),
        )
        .unwrap();
        assert!(
            manager
                .store
                .lock()
                .unwrap()
                .claim_next()
                .unwrap()
                .is_none()
        );
    }
    #[test]
    fn queue_authority_is_checked_again_after_durable_admission() {
        let (root, manager, session) = fixture();
        let number = submit(&manager, &session, "TRUE");
        // Removing the queue after admission must prevent launch, without requeue.
        crate::delete_object(&root.path().join("QSYS/QBATCH")).unwrap();
        tick(&manager, Arc::new(AtomicBool::new(false)));
        wait(&manager, number, JobState::Failed);
        manager.join();
        let store = manager.store.lock().unwrap();
        assert!(store.snapshot().unwrap().jobs[&number].process.is_none());
        assert!(store.session_binding(number).unwrap().is_none());
    }
    #[test]
    fn another_uid_cannot_inspect_control_or_read_an_owned_job_log() {
        let (root, manager, session) = fixture();
        let number = submit(&manager, &session, "TRUE");
        let peer = Session::create(
            root.path(),
            PeerCredentials {
                pid: std::process::id() as i32,
                uid: 65534,
                gid: 65534,
            },
            None,
        )
        .unwrap();
        for command in ["WRKJOB", "HLDJOB", "ENDJOB", "DSPJOBLOG"] {
            assert!(request(&manager, &peer, command, &format!("JOB({number})")).is_err());
        }
        assert_eq!(state(&manager, number), JobState::Queued);
        tick(&manager, Arc::new(AtomicBool::new(false)));
        wait(&manager, number, JobState::Completed);
        manager.join();
        assert!(request(&manager, &peer, "DSPJOBLOG", &format!("JOB({number})")).is_err());
        assert!(request(&manager, &peer, "WRKJOB", &format!("JOB({number})")).is_err());
        assert!(
            manager
                .store
                .lock()
                .unwrap()
                .session_binding(number)
                .unwrap()
                .is_some()
        );
        assert!(
            request(&manager, &session, "DSPJOBLOG", &format!("JOB({number})"))
                .unwrap()
                .message
                .contains("CPF0000")
        );
    }
    #[test]
    fn completed_jobs_keep_unique_worker_sessions_and_do_not_bind_submitter() {
        if crate::isolated_process_test(
            "service::batch::tests::completed_jobs_keep_unique_worker_sessions_and_do_not_bind_submitter",
        ) {
            return;
        }
        let (root, manager, session) = fixture();
        let first = submit(&manager, &session, "TRUE");
        let second = submit(&manager, &session, "TRUE");
        let stop = Arc::new(AtomicBool::new(false));
        tick(&manager, stop.clone());
        wait(&manager, first, JobState::Completed);
        tick(&manager, stop);
        wait(&manager, second, JobState::Completed);
        manager.join();
        let first_id = manager
            .store
            .lock()
            .unwrap()
            .session_binding(first)
            .unwrap()
            .unwrap()
            .session
            .clone();
        let second_id = manager
            .store
            .lock()
            .unwrap()
            .session_binding(second)
            .unwrap()
            .unwrap()
            .session
            .clone();
        assert_ne!(first_id, second_id);
        assert_ne!(first_id.as_str(), session.job_id);
        let response = request(&manager, &session, "WRKJOB", &format!("JOB({first})")).unwrap();
        assert_eq!(
            response.tables[0].rows[0][11].as_deref(),
            Some(first_id.as_str())
        );
        drop(manager);
        let manager = Manager::open(root.path()).unwrap();
        assert_eq!(
            manager
                .store
                .lock()
                .unwrap()
                .session_binding(first)
                .unwrap()
                .unwrap()
                .session,
            first_id
        );
        assert_eq!(state(&manager, first), JobState::Completed);
    }
    #[test]
    fn changed_authenticated_identity_cannot_inspect_session_association() {
        let (_root, manager, mut session) = fixture();
        let number = submit(&manager, &session, "TRUE");
        tick(&manager, Arc::new(AtomicBool::new(false)));
        wait(&manager, number, JobState::Completed);
        manager.join();
        session.context.identity.profile = "FORGED".into();
        assert!(request(&manager, &session, "WRKJOB", &format!("JOB({number})")).is_err());
    }
    #[test]
    fn catalog_conflict_or_forged_worker_does_not_commit_association() {
        let (_root, manager, mut session) = fixture();
        let number = submit(&manager, &session, "TRUE");
        let job = manager.store.lock().unwrap().claim_next().unwrap().unwrap();
        let catalog = RwLock::new(());
        {
            let _write = catalog.write().unwrap();
            assert!(manager.bind_worker(&session, &job, &catalog, None).is_err());
        }
        assert!(
            manager
                .store
                .lock()
                .unwrap()
                .session_binding(number)
                .unwrap()
                .is_none()
        );
        session.context.current_library = "QSYS".into();
        assert!(manager.bind_worker(&session, &job, &catalog, None).is_err());
        assert!(
            manager
                .store
                .lock()
                .unwrap()
                .session_binding(number)
                .unwrap()
                .is_none()
        );
    }
    #[test]
    fn actual_wait_query_isolated_and_revocation_aborts_without_resend() {
        if crate::isolated_process_test(
            "service::batch::tests::actual_wait_query_isolated_and_revocation_aborts_without_resend",
        ) {
            return;
        }
        let (root, manager, mut caller) = fixture();
        caller.batch = Some(manager.clone());
        let path = root.path().join("QSYS/WAITMSG");
        fs::write(&path, []).unwrap();
        crate::context::with_context(&caller.context, || {
            crate::catalog_object(&path, "*MSGQ", Some("MSGQ"), None).unwrap();
            xattr::set(&path, crate::object::L400_OWNER_ATTR, b"DAEMON").unwrap();
            xattr::set(&path, crate::object::L400_OWNER_UID_ATTR, b"1").unwrap();
            crate::auth::set_object_authorities(
                &path,
                &[
                    (
                        caller.context.identity.profile.clone(),
                        crate::auth::L400Authority::All,
                    ),
                    ("*PUBLIC".into(), crate::auth::L400Authority::Exclude),
                ]
                .into(),
            )
            .unwrap();
        });
        let messages = super::super::messages::Manager::open(root.path()).unwrap();
        let number = submit(&manager, &caller, "TRUE");
        let job = manager.store.lock().unwrap().claim_next().unwrap().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let owner = manager.clone();
        let message_owner = messages.clone();
        let peer = caller.peer;
        let worker_root = root.path().to_owned();
        let catalog = Arc::new(RwLock::new(()));
        let worker_catalog = catalog.clone();
        let worker = std::thread::spawn(move || {
            let mut session = Session::create(&worker_root, peer, None).unwrap();
            session.control = Some(Control::new(owner.store.clone(), number));
            {
                let mut store = owner.store.lock().unwrap();
                store
                    .bind_session(
                        number,
                        crate::scheduler::SessionId::try_from(session.job_id.clone()).unwrap(),
                        &job.context,
                    )
                    .unwrap();
                store
                    .mark_started(number, ProcessIdentity::read(std::process::id()).unwrap())
                    .unwrap();
            }
            let sent = message_owner
                .execute(
                    &session,
                    "SNDPGMMSG",
                    "TOMSGQ(QSYS/WAITMSG) MSGTYPE(*INQ) KEY(unit-wait) MSG('secret unit body')",
                    &worker_catalog,
                    None,
                )
                .unwrap();
            let key = sent.tables[0].rows[0][0].as_deref().unwrap();
            tx.send(()).unwrap();
            message_owner.execute(
                &session,
                "L400WAITMSG",
                &format!("MSGQ(QSYS/WAITMSG) MSGKEY({key}) WAIT(2)"),
                &worker_catalog,
                None,
            )
        });
        rx.recv_timeout(Duration::from_secs(2)).unwrap();
        let deadline = Instant::now() + Duration::from_secs(1);
        loop {
            let r = messages
                .execute(
                    &caller,
                    "L400DSPWAIT",
                    &format!("JOB({number})"),
                    &catalog,
                    None,
                )
                .unwrap();
            if super::super::JobWaitView::decode(&r, number)
                .unwrap()
                .active
            {
                assert!(!r.message.contains("secret unit body"));
                break;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
        }
        let mut other = Session::create(
            root.path(),
            PeerCredentials {
                uid: 65534,
                gid: 65534,
                ..peer
            },
            None,
        )
        .unwrap();
        other.batch = Some(manager.clone());
        assert!(
            messages
                .execute(
                    &other,
                    "L400DSPWAIT",
                    &format!("JOB({number})"),
                    &catalog,
                    None
                )
                .is_err()
        );
        crate::context::with_context(&caller.context, || {
            crate::auth::set_object_authorities(
                &path,
                &[
                    (
                        caller.context.identity.profile.clone(),
                        crate::auth::L400Authority::Exclude,
                    ),
                    ("*PUBLIC".into(), crate::auth::L400Authority::Exclude),
                ]
                .into(),
            )
            .unwrap()
        });
        assert!(
            messages
                .execute(
                    &caller,
                    "L400DSPWAIT",
                    &format!("JOB({number})"),
                    &catalog,
                    None
                )
                .is_err()
        );
        assert!(worker.join().unwrap().is_err());
        crate::context::with_context(&caller.context, || {
            crate::auth::set_object_authorities(
                &path,
                &[
                    (
                        caller.context.identity.profile.clone(),
                        crate::auth::L400Authority::All,
                    ),
                    ("*PUBLIC".into(), crate::auth::L400Authority::Exclude),
                ]
                .into(),
            )
            .unwrap()
        });
        let bytes = fs::read(root.path().join(".messages/waits.json")).unwrap();
        let r = messages
            .execute(
                &caller,
                "L400DSPWAIT",
                &format!("JOB({number})"),
                &catalog,
                None,
            )
            .unwrap();
        let view = super::super::JobWaitView::decode(&r, number).unwrap();
        assert!(!view.active);
        assert_eq!(view.state, "ABORTED");
        assert_eq!(
            fs::read(root.path().join(".messages/waits.json")).unwrap(),
            bytes
        );
        // Valid JSON alone cannot claim delivery absent an immutable inquiry reply.
        let mut forged: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        forged["attempts"][0]["state"] = "Answered".into();
        let forged_bytes = serde_json::to_vec(&forged).unwrap();
        fs::write(root.path().join(".messages/waits.json"), &forged_bytes).unwrap();
        drop(messages);
        let messages = super::super::messages::Manager::open(root.path()).unwrap();
        assert!(
            messages
                .execute(
                    &caller,
                    "L400DSPWAIT",
                    &format!("JOB({number})"),
                    &catalog,
                    None
                )
                .is_err()
        );
        assert_eq!(
            fs::read(root.path().join(".messages/waits.json")).unwrap(),
            forged_bytes
        );
    }
    #[test]
    fn pending_job_has_no_effective_wait_and_identity_parameters_are_rejected() {
        if crate::isolated_process_test(
            "service::batch::tests::pending_job_has_no_effective_wait_and_identity_parameters_are_rejected",
        ) {
            return;
        }
        let (root, manager, mut caller) = fixture();
        caller.batch = Some(manager.clone());
        let n = submit(&manager, &caller, "TRUE");
        let messages = super::super::messages::Manager::open(root.path()).unwrap();
        let catalog = RwLock::new(());
        let r = messages
            .execute(&caller, "L400DSPWAIT", &format!("JOB({n})"), &catalog, None)
            .unwrap();
        let v = super::super::JobWaitView::decode(&r, n).unwrap();
        assert_eq!(v.state, "NO_WAIT");
        assert!(v.session.is_none());
        assert!(!root.path().join(".messages/waits.json").exists());
        for arg in [
            format!("JOB({n}) USER(ROOT)"),
            "JOB(0)".into(),
            format!("JOB({n}) JOB({n})"),
        ] {
            assert!(
                messages
                    .execute(&caller, "L400DSPWAIT", &arg, &catalog, None)
                    .is_err()
            );
        }
    }
}
