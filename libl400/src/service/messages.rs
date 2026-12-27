//! Authenticated inquiry transport. Waits release catalog/store locks and revalidate.
use super::{KernelGuard, Response, ResultTable, Session};
use crate::{
    auth::L400Authority,
    auth_granular::Operation,
    messaging::{Actor, Inquiry, Kind, Store},
    object,
};
use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, RwLock},
    time::{Duration, Instant},
};
mod details;
mod escape;
mod lifecycle;
mod receive;
mod retention;
mod waits;

pub(super) fn inspect_wait_archive(
    bytes: &[u8],
    binding: (u64, u64),
) -> io::Result<crate::service::MessageWaitArchiveInfo> {
    waits::inspect_backup(bytes, binding)
}
pub(super) fn rebind_wait_archive(
    bytes: &[u8],
    source: (u64, u64),
    target: (u64, u64),
) -> io::Result<Vec<u8>> {
    waits::rebind_backup(bytes, source, target)
}

fn invalid(message: impl ToString) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_string())
}
fn denied() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "Message unavailable or unauthorized",
    )
}
fn required<'a>(fields: &'a BTreeMap<String, String>, name: &str) -> io::Result<&'a str> {
    fields
        .get(name)
        .map(String::as_str)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| invalid(format!("{name} is required")))
}
pub(super) struct Manager {
    store: Mutex<Store>,
    waits: Mutex<waits::Store>,
    spool: Arc<super::spool::Manager>,
    authority_operations: super::authority::Operations,
    deliveries: Mutex<BTreeMap<(String, u64), usize>>,
}
impl Manager {
    pub(super) fn open(root: &Path) -> io::Result<Arc<Self>> {
        let store = Store::open(&root.join(".messages"))?;
        let waits = waits::Store::open(&root.join(".messages"))?;
        Ok(Arc::new(Self {
            store: Mutex::new(store),
            deliveries: Mutex::new(BTreeMap::new()),
            waits: Mutex::new(waits),
            authority_operations: super::authority::Operations::new(root),
            spool: Arc::new(super::spool::Manager::new(root)),
        }))
    }
    pub(super) fn stop_spool(&self) -> io::Result<()> {
        self.spool.stop_workers(None)
    }
    pub(super) fn prepare_compilation_listing(
        &self,
        session: &Session,
        queue: &str,
    ) -> io::Result<super::spool::CompilationListing> {
        self.spool.prepare_compilation_listing(session, queue)
    }
    pub(super) fn stop_spool_session(&self, session: &str) {
        let _ = self.stop_spool_session_checked(session);
    }
    pub(super) fn has_session_writers(&self, session: &str) -> io::Result<bool> {
        self.spool.has_session_workers(session)
    }
    pub(super) fn stop_spool_session_checked(&self, session: &str) -> io::Result<()> {
        self.spool.stop_workers(Some(session))
    }
    pub(super) fn handles(command: &str) -> bool {
        matches!(
            command,
            "SNDPGMMSG"
                | "L400DSPMDE"
                | "RCVMSG"
                | "DSPMSG"
                | "SNDRPY"
                | "L400ACKMSG"
                | "L400DLTMSG"
                | "L400RTNMSG"
                | "L400WAITMSG"
                | "L400DSPWAIT"
        ) || super::authority::Operations::handles(command)
            || super::spool::Manager::handles(command)
    }
    fn protect_delivery(&self, queue: &str, number: u64) -> io::Result<Delivery<'_>> {
        let mut counts = self
            .deliveries
            .lock()
            .map_err(|_| invalid("Message delivery state unavailable"))?;
        let id = (queue.to_string(), number);
        let count = counts.entry(id.clone()).or_default();
        *count = count
            .checked_add(1)
            .ok_or_else(|| invalid("Message delivery capacity reached"))?;
        Ok(Delivery { manager: self, id })
    }
    fn store(&self) -> io::Result<std::sync::MutexGuard<'_, Store>> {
        self.store
            .lock()
            .map_err(|_| invalid("Message manager unavailable; restart for recovery"))
    }
    fn authorize(
        session: &Session,
        spec: &str,
        operation: Operation,
        expected: Option<&str>,
    ) -> io::Result<(PathBuf, String, Actor, crate::auth::L400Identity)> {
        // NSS membership and profile are refreshed, including retries and every wait poll.
        let identity = crate::identity::account_identity(session.peer.uid, session.peer.gid)?;
        if identity.uid != session.context.identity.uid
            || identity.profile != session.context.identity.profile
        {
            return Err(denied());
        }
        let mut context = session.context.clone();
        context.identity = identity.clone();
        crate::context::with_context(&context, || {
            let path = object::resolve_typed_object_path(&context.root, spec, None, "*MSGQ")
                .map_err(invalid)?;
            let library = path.parent().ok_or_else(denied)?;
            let meta = std::fs::symlink_metadata(&path)?;
            use std::os::unix::fs::MetadataExt;
            if !meta.is_file()
                || meta.nlink() != 1
                || object::describe_object(&path).map_err(invalid)?.objtype != "*MSGQ"
                || !crate::auth::check_authority_for_identity(
                    library,
                    &identity,
                    L400Authority::Use,
                )
                .map_err(invalid)?
                || !super::authority::permits(&path, &identity, operation).map_err(invalid)?
            {
                return Err(denied());
            }
            // A generated dev/inode fallback is not a durable queue identity.
            let id =
                String::from_utf8(xattr::get(&path, object::L400_ID_ATTR)?.ok_or_else(denied)?)
                    .map_err(invalid)?;
            if expected.is_some_and(|v| v != id) {
                return Err(denied());
            }
            Ok((
                path,
                id,
                Actor {
                    uid: identity.uid,
                    profile: identity.profile.clone(),
                    job: session.job_id.clone(),
                },
                identity,
            ))
        })
    }
    fn own_reply(message: &Inquiry, actor: &Actor, queue_id: &str) -> io::Result<Option<String>> {
        if message.queue_id != queue_id
            || message.kind != Kind::Inquiry
            || message.sender.uid != actor.uid
            || message.sender.profile != actor.profile
        {
            return Err(denied());
        }
        Ok(message.reply.as_ref().map(|reply| reply.text.clone()))
    }
    fn waits(&self) -> io::Result<std::sync::MutexGuard<'_, waits::Store>> {
        self.waits
            .lock()
            .map_err(|_| invalid("Wait manager unavailable"))
    }
    fn query_wait(
        &self,
        session: &Session,
        raw: &str,
        catalog: &RwLock<()>,
        kernel: Option<&KernelGuard>,
    ) -> io::Result<Response> {
        let fields = crate::cl::parse_fields(raw).map_err(invalid)?;
        if fields.len() != 1
            || !fields.contains_key("JOB")
            || crate::cl::tokenize(raw).map_err(invalid)?.len() != 1
        {
            return Err(invalid("Only JOB(number) is supported"));
        }
        let number = required(&fields, "JOB")?.parse::<u64>().map_err(invalid)?;
        if number == 0 {
            return Err(invalid("Positive job number required"));
        }
        let _read = catalog
            .try_read()
            .map_err(|_| invalid("Catalog busy; retry wait query"))?;
        if let Some(k) = kernel {
            k.check()?;
        }
        if crate::cancellation::requested() || super::filesystem::pending(&session.context.root)? {
            return Err(invalid("Wait query cancelled or catalog recovery required"));
        }
        let (job, binding) = session
            .batch
            .as_ref()
            .ok_or_else(denied)?
            .wait_target(session, number)?;
        let Some(binding) = binding else {
            return Ok(wait_table(number, None, None, None, "NO_WAIT", false));
        };
        let attempt = self.waits()?.latest(number, &binding.session)?;
        let Some((a, live)) = attempt else {
            return Ok(wait_table(
                number,
                Some(binding.session.as_str()),
                None,
                None,
                "NO_WAIT",
                false,
            ));
        };
        if a.uid != binding.context.uid || a.profile != binding.context.profile {
            return Err(denied());
        }
        let own = session.peer.uid == a.uid && session.context.identity.profile == a.profile;
        Self::authorize(
            session,
            &a.queue,
            if own {
                Operation::SendMessage
            } else {
                Operation::Read
            },
            Some(&a.queue_id),
        )?;
        let store = self.store()?;
        if let Some(retired) = store.retired(a.message)? {
            if retired.queue_id != a.queue_id
                || retired.sender.uid != a.uid
                || retired.sender.profile != a.profile
                || retired.kind != crate::messaging::Kind::Inquiry
                || retired.reply.is_none()
                || (live && a.state == waits::State::Waiting)
            {
                return Err(denied());
            }
            return Ok(wait_table(
                number,
                Some(a.session.as_str()),
                Some(&a.queue),
                Some(a.message),
                "HISTORY_REMOVED",
                false,
            ));
        }
        let message = store.get(a.message)?.ok_or_else(denied)?;
        if message.queue_id != a.queue_id
            || message.sender.uid != a.uid
            || message.sender.profile != a.profile
        {
            return Err(denied());
        }
        if a.state == waits::State::Answered && message.reply.is_none() {
            return Err(invalid(
                "Terminal wait record has no durable inquiry answer",
            ));
        }
        let active = live
            && a.state == waits::State::Waiting
            && message.reply.is_none()
            && matches!(
                job.state,
                crate::scheduler::JobState::Running | crate::scheduler::JobState::RunningHeld
            );
        let state = if a.state == waits::State::Waiting && message.reply.is_some() {
            "ANSWER_AVAILABLE"
        } else if active {
            "WAITING"
        } else {
            match a.state {
                waits::State::Waiting => "INTERRUPTED",
                waits::State::Answered => "ANSWERED",
                waits::State::Timeout => "TIMEOUT",
                waits::State::Aborted => "ABORTED",
                waits::State::Interrupted => "INTERRUPTED",
            }
        };
        Ok(wait_table(
            number,
            Some(a.session.as_str()),
            Some(&a.queue),
            Some(a.message),
            state,
            active,
        ))
    }
    pub(super) fn execute(
        &self,
        session: &Session,
        command: &str,
        raw: &str,
        catalog: &RwLock<()>,
        kernel: Option<&KernelGuard>,
    ) -> io::Result<Response> {
        if super::spool::Manager::handles_request(command, raw) {
            return self.spool.execute(session, command, raw, catalog, kernel);
        }
        if command == "L400DSPMDE" {
            return details::execute(self, session, raw, catalog, kernel);
        }
        if command == "RCVMSG" {
            return self.receive(session, raw, catalog, kernel);
        }
        if command == "L400DSPWAIT" {
            return self.query_wait(session, raw, catalog, kernel);
        }
        let mut lease = None;
        let result = self.execute_message(session, command, raw, catalog, kernel, &mut lease);
        if let Some(mut lease) = lease {
            let state = match result
                .as_ref()
                .ok()
                .and_then(|r| r.tables.first())
                .and_then(|t| t.rows.first())
                .and_then(|r| r.get(1))
                .and_then(|s| s.as_deref())
            {
                Some("ANSWERED") => waits::State::Answered,
                Some("TIMEOUT") => waits::State::Timeout,
                _ => waits::State::Aborted,
            };
            lease.finish(state)?;
        }
        result
    }
    fn execute_message<'a>(
        &'a self,
        session: &Session,
        command: &str,
        raw: &str,
        catalog: &RwLock<()>,
        kernel: Option<&KernelGuard>,
        lease: &mut Option<WaitLease<'a>>,
    ) -> io::Result<Response> {
        if super::authority::Operations::handles(command) {
            return self
                .authority_operations
                .execute(session, command, raw, catalog, kernel);
        }
        let fields = crate::cl::parse_fields(raw).map_err(invalid)?;
        let allowed: &[&str] = match command {
            "SNDPGMMSG" => &[
                "MSG", "MSGTYPE", "TOMSGQ", "KEY", "MSGF", "MSGID", "SEV", "ARG1", "ARG2", "ARG3",
                "ARG4", "ARG5", "ARG6", "ARG7", "ARG8",
            ],
            "DSPMSG" => &["MSGQ", "MSGKEY", "MSGTYPE", "ATTENDED", "SEV", "STATUS"],
            "SNDRPY" => &["MSGQ", "MSGKEY", "RPY", "KEY"],
            "L400ACKMSG" | "L400DLTMSG" => &["MSGQ", "MSGKEY", "KEY"],
            "L400RTNMSG" => &[
                "MSGQ", "OP", "KEEP", "BEFORE", "OBJID", "PLAN", "KEY", "CONFIRM",
            ],
            "L400WAITMSG" => &["MSGQ", "MSGKEY", "WAIT"],
            _ => return Err(invalid("Unsupported message command")),
        };
        if command == "SNDPGMMSG"
            && fields
                .get("MSGTYPE")
                .is_some_and(|v| v.eq_ignore_ascii_case("*ESCAPE"))
        {
            return escape::execute(session, &fields, catalog, kernel);
        }
        if fields.keys().any(|key| !allowed.contains(&key.as_str())) {
            return Err(invalid("Unsupported message parameter"));
        }
        let selection = if command == "DSPMSG" {
            crate::messaging::Selection::parse(
                fields.get("MSGTYPE").map_or("*ALL", String::as_str),
                fields.get("ATTENDED").map_or("*ALL", String::as_str),
                fields.get("SEV").map_or("0", String::as_str),
            )?
            .with_reply_status(fields.get("STATUS").map_or("*ALL", String::as_str))?
        } else {
            crate::messaging::Selection::default()
        };
        let spec = required(
            &fields,
            if command == "SNDPGMMSG" {
                "TOMSGQ"
            } else {
                "MSGQ"
            },
        )?;
        let number = fields
            .get("MSGKEY")
            .map(|v| v.parse::<u64>().map_err(invalid))
            .transpose()?;
        if number == Some(0) {
            return Err(invalid("MSGKEY must be a positive durable inquiry number"));
        }
        if matches!(
            command,
            "L400WAITMSG" | "SNDRPY" | "L400ACKMSG" | "L400DLTMSG"
        ) && number.is_none()
        {
            return Err(invalid("MSGKEY is required"));
        }
        let from_definition =
            command == "SNDPGMMSG" && (fields.contains_key("MSGF") || fields.contains_key("MSGID"));
        let mut arguments = Vec::new();
        let mut gap = false;
        for index in 1..=8 {
            if let Some(value) = fields.get(&format!("ARG{index}")) {
                if gap {
                    return Err(invalid(
                        "Supply message variables in order, starting at ARG1",
                    ));
                }
                arguments.push(value.clone());
            } else {
                gap = true;
            }
        }
        if !arguments.is_empty() && !from_definition {
            return Err(invalid("Message variables require MSGF and MSGID"));
        }
        if from_definition
            && (fields.contains_key("MSG")
                || fields.contains_key("MSGTYPE")
                || fields.contains_key("SEV"))
        {
            return Err(invalid("MSGF/MSGID cannot be mixed with MSG/MSGTYPE/SEV"));
        }
        if from_definition {
            required(&fields, "MSGF")?;
            required(&fields, "MSGID")?;
        }
        let kind = if command == "SNDPGMMSG" && !from_definition {
            match required(&fields, "MSGTYPE")? {
                "*INQ" => Kind::Inquiry,
                "*INFO" => Kind::Informational,
                "*DIAG" => Kind::Diagnostic,
                _ => return Err(invalid("Supported MSGTYPE values: *INQ, *INFO, *DIAG")),
            }
        } else {
            Kind::Inquiry
        };
        let inline_severity = fields
            .get("SEV")
            .map(|v| {
                v.parse::<u8>()
                    .map_err(|_| invalid("SEV requires an integer0..99"))
            })
            .transpose()?
            .unwrap_or(0);
        if inline_severity > 99 {
            return Err(invalid("SEV requires an integer0..99"));
        }
        let wait = fields
            .get("WAIT")
            .map(|v| v.parse::<u64>().map_err(invalid))
            .transpose()?
            .unwrap_or(0);
        if wait > 30 {
            return Err(invalid("WAIT must be 0..30 seconds"));
        }
        let end = Instant::now() + Duration::from_secs(wait);
        let operation = match command {
            "SNDPGMMSG" | "L400WAITMSG" => Operation::SendMessage,
            "SNDRPY" => Operation::ReplyMessage,
            "L400ACKMSG" => Operation::RemoveMessage,
            "L400DLTMSG" | "L400RTNMSG" => Operation::Admin,
            _ => Operation::Read,
        };
        let mut expected_id = None;
        let mut delivery = None;
        loop {
            if crate::cancellation::requested() {
                return Err(io::Error::new(
                    io::ErrorKind::Interrupted,
                    "Message wait cancelled; inquiry remains durable",
                ));
            }
            let result = {
                let _catalog = match catalog.try_read() {
                    Ok(guard) => guard,
                    Err(std::sync::TryLockError::WouldBlock)
                        if command == "L400WAITMSG" && Instant::now() < end =>
                    {
                        std::thread::sleep(Duration::from_millis(2));
                        continue;
                    }
                    Err(_) => return Err(invalid("Catalog is in use; retry message command")),
                };
                if let Some(guard) = kernel {
                    guard.check()?;
                }
                if super::filesystem::pending(&session.context.root)? {
                    return Err(invalid("Catalog recovery required"));
                }
                let (path, queue_id, actor, identity) =
                    Self::authorize(session, spec, operation, expected_id.as_deref())?;
                expected_id = Some(queue_id.clone());
                let mut store = self.store()?;
                match command {
                    "SNDPGMMSG" => {
                        let (kind, body, source, severity) = if from_definition {
                            let mut context = session.context.clone();
                            context.identity = identity;
                            let (file_id, kind, body, severity) =
                                crate::context::with_context(&context, || {
                                    super::message_file::resolve(
                                        required(&fields, "MSGF")?,
                                        required(&fields, "MSGID")?,
                                        &arguments,
                                    )
                                    .map_err(invalid)
                                })?;
                            (
                                kind,
                                body,
                                if arguments.is_empty() {
                                    crate::messaging::Source::Definition {
                                        file_id,
                                        message_id: required(&fields, "MSGID")?.into(),
                                    }
                                } else {
                                    crate::messaging::Source::DefinitionArguments {
                                        file_id,
                                        message_id: required(&fields, "MSGID")?.into(),
                                        arguments: arguments.clone(),
                                    }
                                },
                                severity,
                            )
                        } else {
                            (
                                kind,
                                required(&fields, "MSG")?.into(),
                                crate::messaging::Source::Inline,
                                inline_severity,
                            )
                        };
                        let data = crate::messaging::MessageData {
                            kind,
                            source,
                            severity,
                        };
                        if let Some(retired) = store.retired_classified_submission(
                            &queue_id,
                            &actor,
                            required(&fields, "KEY")?,
                            &body,
                            &data,
                        )? {
                            return Ok(table(
                                &["NUMBER", "STATE"],
                                vec![vec![retired.number.to_string(), "REMOVED".into()]],
                            ));
                        }
                        let inquiry = store.send_classified(
                            &queue_id,
                            actor,
                            required(&fields, "KEY")?,
                            &body,
                            data,
                        )?;
                        return Ok(table(
                            &["NUMBER", "STATE"],
                            vec![vec![inquiry.number.to_string(), inquiry.state().into()]],
                        ));
                    }
                    "SNDRPY" => {
                        if let Some(retired) = store.retired(number.unwrap())? {
                            if retired.queue_id != queue_id {
                                return Err(denied());
                            }
                            if !retired.replies(
                                &actor,
                                required(&fields, "KEY")?,
                                required(&fields, "RPY")?,
                            )? {
                                return Err(invalid(
                                    "Removed message reply conflicts with its recorded decision",
                                ));
                            }
                            return Ok(table(
                                &["NUMBER", "STATE"],
                                vec![vec![retired.number.to_string(), "ANSWERED".into()]],
                            ));
                        }
                        let message = store.get(number.unwrap())?.ok_or_else(denied)?;
                        if message.queue_id != queue_id {
                            return Err(denied());
                        }
                        let inquiry = store.answer(
                            number.unwrap(),
                            actor,
                            required(&fields, "KEY")?,
                            required(&fields, "RPY")?,
                        )?;
                        return Ok(table(
                            &["NUMBER", "STATE"],
                            vec![vec![inquiry.number.to_string(), "ANSWERED".into()]],
                        ));
                    }
                    "L400RTNMSG" => {
                        return self.retention(&mut store, &queue_id, actor, &fields);
                    }
                    "L400DLTMSG" => {
                        if self
                            .deliveries
                            .lock()
                            .map_err(|_| invalid("Message delivery state unavailable"))?
                            .get(&(queue_id.clone(), number.unwrap()))
                            .is_some_and(|n| *n > 0)
                        {
                            return Err(invalid(
                                "A live wait is delivering this message; retry after it finishes",
                            ));
                        }
                        let retired = store.retire(
                            &queue_id,
                            number.unwrap(),
                            actor,
                            required(&fields, "KEY")?,
                        )?;
                        return Ok(table(
                            &["NUMBER", "STATE"],
                            vec![vec![retired.number.to_string(), "REMOVED".into()]],
                        ));
                    }
                    "L400ACKMSG" => {
                        if let Some(retired) = store.retired(number.unwrap())? {
                            if retired.queue_id != queue_id {
                                return Err(denied());
                            }
                            if !retired.acknowledges(&actor, required(&fields, "KEY")?)? {
                                return Err(invalid("Original receipt confirmation is preserved"));
                            }
                            return Ok(table(
                                &["NUMBER", "STATE"],
                                vec![vec![retired.number.to_string(), "ATTENDED".into()]],
                            ));
                        }
                        let message = store.acknowledge(
                            &queue_id,
                            number.unwrap(),
                            actor,
                            required(&fields, "KEY")?,
                        )?;
                        return Ok(table(
                            &["NUMBER", "STATE"],
                            vec![vec![message.number.to_string(), "ATTENDED".into()]],
                        ));
                    }
                    "DSPMSG" => {
                        let rows: Vec<Vec<String>> = store
                            .queue(&queue_id)?
                            .into_iter()
                            .filter(|m| number.is_none_or(|n| m.number == n))
                            .filter(|m| selection.matches(m))
                            .map(|m| {
                                vec![
                                    m.number.to_string(),
                                    m.state().into(),
                                    m.sender.uid.to_string(),
                                    m.sender.profile.clone(),
                                    m.sender.job.clone(),
                                    m.text.clone(),
                                    m.reply.as_ref().map(|r| r.text.clone()).unwrap_or_default(),
                                    if m.acknowledgement.is_some() {
                                        "YES"
                                    } else {
                                        "NO"
                                    }
                                    .into(),
                                    m.severity.to_string(),
                                ]
                            })
                            .collect();
                        if number.is_some() && rows.is_empty() {
                            return Err(denied());
                        }
                        return Ok(table(
                            &[
                                "NUMBER",
                                "STATE",
                                "FROM_UID",
                                "FROM_PROFILE",
                                "FROM_JOB",
                                "TEXT",
                                "REPLY",
                                "ATTENDED",
                                "SEV",
                            ],
                            rows,
                        ));
                    }
                    "L400WAITMSG" => {
                        if let Some(retired) = store.retired(number.unwrap())? {
                            if retired.queue_id != queue_id
                                || retired.kind != Kind::Inquiry
                                || retired.sender.uid != actor.uid
                                || retired.sender.profile != actor.profile
                            {
                                return Err(denied());
                            }
                            return Err(invalid(
                                "Message history was administratively removed; its reply is no longer available",
                            ));
                        }
                        let result = Self::own_reply(
                            store.get(number.unwrap())?.ok_or_else(denied)?,
                            &actor,
                            &queue_id,
                        )?;
                        if result.is_none()
                            && wait > 0
                            && Instant::now() < end
                            && delivery.is_none()
                        {
                            delivery = Some(self.protect_delivery(&queue_id, number.unwrap())?);
                        }
                        if result.is_none()
                            && wait > 0
                            && Instant::now() < end
                            && lease.is_none()
                            && let Some(control) = &session.control
                        {
                            let binding = control.current_binding(session)?;
                            let queue = path
                                .strip_prefix(&session.context.root)
                                .map_err(invalid)?
                                .to_str()
                                .ok_or_else(denied)?
                                .to_string();
                            let id = self.waits()?.begin(waits::Attempt {
                                id: 0,
                                job: binding.number,
                                session: binding.session,
                                uid: actor.uid,
                                profile: actor.profile.clone(),
                                queue,
                                queue_id: queue_id.clone(),
                                message: number.unwrap(),
                                state: waits::State::Waiting,
                            })?;
                            *lease = Some(WaitLease {
                                manager: self,
                                id,
                                finished: false,
                            });
                        }
                        result
                    }
                    _ => unreachable!(),
                }
            }; // Release both locks before waiting or returning to the application.
            if let Some(reply) = result {
                return Ok(table(
                    &["NUMBER", "STATE", "REPLY"],
                    vec![vec![number.unwrap().to_string(), "ANSWERED".into(), reply]],
                ));
            }
            if Instant::now() >= end {
                return Ok(table(
                    &["NUMBER", "STATE", "REPLY"],
                    vec![vec![
                        number.unwrap().to_string(),
                        if wait == 0 { "PENDING" } else { "TIMEOUT" }.into(),
                        String::new(),
                    ]],
                ));
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}
struct WaitLease<'a> {
    manager: &'a Manager,
    id: u64,
    finished: bool,
}
impl WaitLease<'_> {
    fn finish(&mut self, state: waits::State) -> io::Result<()> {
        self.finished = true;
        self.manager.waits()?.finish(self.id, state)
    }
}
struct Delivery<'a> {
    manager: &'a Manager,
    id: (String, u64),
}
impl Drop for Delivery<'_> {
    fn drop(&mut self) {
        if let Ok(mut counts) = self.manager.deliveries.lock()
            && let Some(count) = counts.get_mut(&self.id)
        {
            *count = count.saturating_sub(1);
            if *count == 0 {
                counts.remove(&self.id);
            }
        }
    }
}
impl Drop for WaitLease<'_> {
    fn drop(&mut self) {
        if !self.finished
            && let Ok(mut waits) = self.manager.waits()
        {
            let _ = waits.finish(self.id, waits::State::Aborted);
        }
    }
}
pub(super) fn wait_table(
    job: u64,
    session: Option<&str>,
    queue: Option<&str>,
    message: Option<u64>,
    state: &str,
    active: bool,
) -> Response {
    Response {
        tables: vec![ResultTable {
            columns: ["JOB", "SESSION_ID", "MSGQ", "MSGKEY", "STATE", "ACTIVE"]
                .into_iter()
                .map(String::from)
                .collect(),
            rows: vec![vec![
                Some(job.to_string()),
                session.map(String::from),
                queue.map(String::from),
                message.map(|n| n.to_string()),
                Some(state.into()),
                Some(if active { "YES" } else { "NO" }.into()),
            ]],
        }],
        ..Response::status(
            "CPF0000",
            "Revalidated wait observation; no inquiry payload or application action",
        )
    }
}

fn table(columns: &[&str], rows: Vec<Vec<String>>) -> Response {
    let table = ResultTable {
        columns: columns.iter().map(|v| v.to_string()).collect(),
        rows: rows
            .into_iter()
            .map(|r| r.into_iter().map(Some).collect())
            .collect(),
    };
    Response {
        session: None,
        tables: vec![table.clone()],
        ..Response::status("CPF0000", table.display())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth_granular::Grant;
    #[test]
    fn administrative_removal_reauthorizes_and_retired_transport_preserves_prior_decisions() {
        let (root, path, manager, sender, operator, catalog) = fixture();
        crate::context::with_context(&sender.context, || {
            let number = send(&manager, &sender, &catalog);
            let reply =
                format!("MSGQ(QSYS/FIXTURE) MSGKEY({number}) KEY(reply) RPY('private-reply')");
            let receipt = format!("MSGQ(QSYS/FIXTURE) MSGKEY({number}) KEY(ack)");
            let removal = format!("MSGQ(QSYS/FIXTURE) MSGKEY({number}) KEY(remove)");
            manager
                .execute(&operator, "SNDRPY", &reply, &catalog, None)
                .unwrap();
            manager
                .execute(&operator, "L400ACKMSG", &receipt, &catalog, None)
                .unwrap();
            let state = root.path().join(".messages/state.json");
            let before = std::fs::read(&state).unwrap();
            assert!(
                manager
                    .execute(&operator, "L400DLTMSG", &removal, &catalog, None)
                    .is_err()
            );
            assert_eq!(std::fs::read(&state).unwrap(), before);
            super::super::authority::fixture_grant(
                root.path(),
                &path,
                operator.peer.uid,
                &operator.context.identity.profile,
                Grant::legacy(L400Authority::All),
            )
            .unwrap();
            let removed = manager
                .execute(&operator, "L400DLTMSG", &removal, &catalog, None)
                .unwrap();
            assert_eq!(removed.tables[0].rows[0][1].as_deref(), Some("REMOVED"));
            assert!(manager.store().unwrap().get(number).unwrap().is_none());
            assert_eq!(
                manager
                    .execute(&operator, "L400ACKMSG", &receipt, &catalog, None)
                    .unwrap()
                    .tables[0]
                    .rows[0][1]
                    .as_deref(),
                Some("ATTENDED")
            );
            assert_eq!(
                manager
                    .execute(&operator, "SNDRPY", &reply, &catalog, None)
                    .unwrap()
                    .tables[0]
                    .rows[0][1]
                    .as_deref(),
                Some("ANSWERED")
            );
            let retry = manager
                .execute(
                    &sender,
                    "SNDPGMMSG",
                    "TOMSGQ(QSYS/FIXTURE) MSGTYPE(*INQ) KEY(request-one) MSG('Continue?')",
                    &catalog,
                    None,
                )
                .unwrap();
            assert_eq!(
                retry.tables[0].rows[0][0].as_deref(),
                Some(number.to_string().as_str())
            );
            assert_eq!(retry.tables[0].rows[0][1].as_deref(), Some("REMOVED"));
            assert!(
                manager
                    .execute(
                        &sender,
                        "L400WAITMSG",
                        &format!("MSGQ(QSYS/FIXTURE) MSGKEY({number})"),
                        &catalog,
                        None
                    )
                    .unwrap_err()
                    .to_string()
                    .contains("no longer available")
            );
            let before = std::fs::read(&state).unwrap();
            super::super::authority::fixture_grant(
                root.path(),
                &path,
                operator.peer.uid,
                &operator.context.identity.profile,
                Grant::legacy(L400Authority::Change),
            )
            .unwrap();
            assert!(
                manager
                    .execute(&operator, "L400DLTMSG", &removal, &catalog, None)
                    .is_err()
            );
            assert_eq!(std::fs::read(&state).unwrap(), before);
            super::super::authority::fixture_grant(
                root.path(),
                &path,
                operator.peer.uid,
                &operator.context.identity.profile,
                Grant::legacy(L400Authority::All),
            )
            .unwrap();
            assert_eq!(
                manager
                    .execute(&operator, "L400DLTMSG", &removal, &catalog, None)
                    .unwrap()
                    .tables[0]
                    .rows,
                removed.tables[0].rows
            );
            xattr::set(&path, object::L400_ID_ATTR, b"replacement").unwrap();
            assert!(
                manager
                    .execute(&operator, "L400DLTMSG", &removal, &catalog, None)
                    .is_err()
            );
            assert_eq!(std::fs::read(&state).unwrap(), before);
        });
    }
    #[test]
    fn all_live_delivery_guards_block_removal_until_last_guard_closes() {
        let (root, path, manager, sender, operator, catalog) = fixture();
        crate::context::with_context(&sender.context, || {
            let number = send(&manager, &sender, &catalog);
            manager
                .execute(
                    &operator,
                    "SNDRPY",
                    &format!("MSGQ(QSYS/FIXTURE) MSGKEY({number}) KEY(reply) RPY(Yes)"),
                    &catalog,
                    None,
                )
                .unwrap();
            manager
                .execute(
                    &operator,
                    "L400ACKMSG",
                    &format!("MSGQ(QSYS/FIXTURE) MSGKEY({number}) KEY(ack)"),
                    &catalog,
                    None,
                )
                .unwrap();
            super::super::authority::fixture_grant(
                root.path(),
                &path,
                operator.peer.uid,
                &operator.context.identity.profile,
                Grant::legacy(L400Authority::All),
            )
            .unwrap();
            let first = manager
                .protect_delivery("synthetic-inquiry-queue", number)
                .unwrap();
            let second = manager
                .protect_delivery("synthetic-inquiry-queue", number)
                .unwrap();
            let removal = format!("MSGQ(QSYS/FIXTURE) MSGKEY({number}) KEY(remove)");
            let before = std::fs::read(root.path().join(".messages/state.json")).unwrap();
            assert!(
                manager
                    .execute(&operator, "L400DLTMSG", &removal, &catalog, None)
                    .unwrap_err()
                    .to_string()
                    .contains("live wait")
            );
            drop(first);
            assert!(
                manager
                    .execute(&operator, "L400DLTMSG", &removal, &catalog, None)
                    .is_err()
            );
            assert_eq!(
                std::fs::read(root.path().join(".messages/state.json")).unwrap(),
                before
            );
            drop(second);
            assert!(
                manager
                    .execute(&operator, "L400DLTMSG", &removal, &catalog, None)
                    .is_ok()
            );
            assert!(manager.deliveries.lock().unwrap().is_empty());
        });
    }
    #[test]
    fn interactive_wait_without_scheduler_tracks_and_releases_live_delivery_reference() {
        let (_root, _path, manager, sender, operator, catalog) = fixture();
        assert!(sender.control.is_none());
        let number = send(&manager, &sender, &catalog);
        std::thread::scope(|scope| {
            let waiting_manager = &manager;
            let waiting_catalog = &catalog;
            let waiter = scope.spawn(move || {
                waiting_manager.execute(
                    &sender,
                    "L400WAITMSG",
                    &format!("MSGQ(QSYS/FIXTURE) MSGKEY({number}) WAIT(10)"),
                    waiting_catalog,
                    None,
                )
            });
            let deadline = Instant::now() + Duration::from_secs(5);
            while !manager
                .deliveries
                .lock()
                .unwrap()
                .contains_key(&("synthetic-inquiry-queue".into(), number))
            {
                assert!(
                    Instant::now() < deadline,
                    "Interactive wait did not register delivery guard"
                );
                std::thread::sleep(Duration::from_millis(1));
            }
            manager
                .execute(
                    &operator,
                    "SNDRPY",
                    &format!("MSGQ(QSYS/FIXTURE) MSGKEY({number}) KEY(reply) RPY(Yes)"),
                    &catalog,
                    None,
                )
                .unwrap();
            assert_eq!(
                waiter.join().unwrap().unwrap().tables[0].rows[0][2].as_deref(),
                Some("Yes")
            );
        });
        assert!(manager.deliveries.lock().unwrap().is_empty());
    }
    #[test]
    fn confirmation_requires_current_delete_authority_and_preserves_reply_and_audit() {
        let (root, path, manager, sender, operator, catalog) = fixture();
        crate::context::with_context(&sender.context, || {
            let number = send(&manager, &sender, &catalog);
            let raw = format!("MSGQ(QSYS/FIXTURE) MSGKEY({number}) KEY(receipt)");
            let state = root.path().join(".messages/state.json");
            let before = std::fs::read(&state).unwrap();
            assert!(
                manager
                    .execute(&sender, "L400ACKMSG", &raw, &catalog, None)
                    .is_err()
            );
            assert!(
                manager
                    .execute(&operator, "L400ACKMSG", &raw, &catalog, None)
                    .is_err()
            );
            assert_eq!(std::fs::read(&state).unwrap(), before);
            manager
                .execute(
                    &operator,
                    "SNDRPY",
                    &format!("MSGQ(QSYS/FIXTURE) MSGKEY({number}) KEY(reply) RPY('Proceed ✓')"),
                    &catalog,
                    None,
                )
                .unwrap();
            let ack = manager
                .execute(&operator, "L400ACKMSG", &raw, &catalog, None)
                .unwrap();
            assert_eq!(ack.tables[0].rows[0][1].as_deref(), Some("ATTENDED"));
            let message = manager
                .store()
                .unwrap()
                .get(number)
                .unwrap()
                .unwrap()
                .clone();
            assert_eq!(message.reply.unwrap().text, "Proceed ✓");
            assert_eq!(message.acknowledgement.unwrap().actor.job, operator.job_id);
            let history = manager
                .execute(
                    &operator,
                    "DSPMSG",
                    &format!("MSGQ(QSYS/FIXTURE) MSGKEY({number})"),
                    &catalog,
                    None,
                )
                .unwrap();
            assert_eq!(history.tables[0].columns[7], "ATTENDED");
            assert_eq!(history.tables[0].rows[0][7].as_deref(), Some("YES"));
            assert_eq!(history.tables[0].columns.last().unwrap(), "SEV");
            assert_eq!(
                history.tables[0].rows[0].last().unwrap().as_deref(),
                Some("0")
            );
            let reply = manager
                .execute(
                    &sender,
                    "L400WAITMSG",
                    &format!("MSGQ(QSYS/FIXTURE) MSGKEY({number})"),
                    &catalog,
                    None,
                )
                .unwrap();
            assert_eq!(reply.tables[0].rows[0][2].as_deref(), Some("Proceed ✓"));
            let before = std::fs::read(&state).unwrap();
            super::super::authority::fixture_grant(
                root.path(),
                &path,
                operator.peer.uid,
                &operator.context.identity.profile,
                serde_json::from_str::<Grant>(r#"{"version":1,"rights":3}"#).unwrap(),
            )
            .unwrap();
            assert!(
                manager
                    .execute(&operator, "L400ACKMSG", &raw, &catalog, None)
                    .is_err()
            );
            assert!(
                manager
                    .execute(&operator, "DSPMSG", "MSGQ(QSYS/FIXTURE)", &catalog, None)
                    .is_ok()
            );
            assert_eq!(std::fs::read(&state).unwrap(), before);
            super::super::authority::fixture_grant(
                root.path(),
                &path,
                operator.peer.uid,
                &operator.context.identity.profile,
                Grant::legacy(L400Authority::Change),
            )
            .unwrap();
            assert_eq!(
                manager
                    .execute(&operator, "L400ACKMSG", &raw, &catalog, None)
                    .unwrap()
                    .tables[0]
                    .rows,
                ack.tables[0].rows
            );
            xattr::set(&path, object::L400_ID_ATTR, b"replacement-queue").unwrap();
            assert!(
                manager
                    .execute(&operator, "L400ACKMSG", &raw, &catalog, None)
                    .is_err()
            );
            assert_eq!(std::fs::read(&state).unwrap(), before);
        });
    }
    pub(super) fn fixture() -> (
        tempfile::TempDir,
        PathBuf,
        Arc<Manager>,
        Session,
        Session,
        Arc<RwLock<()>>,
    ) {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir(root.path().join("QSYS")).unwrap();
        std::fs::create_dir(root.path().join(".jobs")).unwrap();
        super::super::filesystem::recover(root.path()).unwrap();
        let peer = super::super::PeerCredentials {
            pid: std::process::id() as i32,
            uid: unsafe { libc::geteuid() },
            gid: unsafe { libc::getegid() },
        };
        let sender = Session::create(root.path(), peer, None).unwrap();
        let operator_uid = if peer.uid == 65534 { 0 } else { 65534 };
        let (operator_uid, operator_gid) =
            crate::identity::named_account(if operator_uid == 0 { "ROOT" } else { "NOBODY" })
                .unwrap()
                .unwrap();
        let operator = Session::create(
            root.path(),
            super::super::PeerCredentials {
                uid: operator_uid,
                gid: operator_gid,
                ..peer
            },
            None,
        )
        .unwrap();
        let library = root.path().join("QSYS");
        crate::context::with_context(&sender.context, || {
            object::catalog_object(
                &library,
                "*LIB",
                Some("LIB"),
                Some("Synthetic inquiry fixture"),
            )
            .unwrap();
            crate::auth::set_object_authorities(
                &library,
                &[("*PUBLIC".into(), L400Authority::Use)].into(),
            )
            .unwrap();
        });
        let path = library.join("FIXTURE");
        std::fs::write(&path, []).unwrap();
        xattr::set(&path, "user.l400.objtype", b"*MSGQ").unwrap();
        let (owner_uid, _) = crate::identity::named_account("DAEMON").unwrap().unwrap();
        assert_ne!(owner_uid, peer.uid);
        assert_ne!(owner_uid, operator_uid);
        xattr::set(&path, object::L400_OWNER_ATTR, b"DAEMON").unwrap();
        xattr::set(
            &path,
            object::L400_OWNER_UID_ATTR,
            owner_uid.to_string().as_bytes(),
        )
        .unwrap();
        xattr::set(&path, object::L400_ID_ATTR, b"synthetic-inquiry-queue").unwrap();
        crate::auth::set_object_authorities(
            &path,
            &[
                (sender.context.identity.profile.clone(), L400Authority::All),
                ("*PUBLIC".into(), L400Authority::Exclude),
            ]
            .into(),
        )
        .unwrap();
        let catalog = Arc::new(RwLock::new(()));
        let plan =
            super::super::authority::Migration::prepare(&path, &sender.context.identity).unwrap();
        crate::context::with_context(&sender.context, || {
            plan.apply(root.path(), &sender.context.identity, &catalog)
                .unwrap();
            super::super::authority::fixture_grant(
                root.path(),
                &path,
                peer.uid,
                &sender.context.identity.profile,
                Grant::message_sender(),
            )
            .unwrap();
            super::super::authority::fixture_grant(
                root.path(),
                &path,
                operator_uid,
                &operator.context.identity.profile,
                Grant::legacy(L400Authority::Change),
            )
            .unwrap();
        });
        let manager = Manager::open(root.path()).unwrap();
        (root, path, manager, sender, operator, catalog)
    }
    pub(super) fn send(manager: &Manager, sender: &Session, catalog: &RwLock<()>) -> u64 {
        let result = manager
            .execute(
                sender,
                "SNDPGMMSG",
                "TOMSGQ(QSYS/FIXTURE) MSGTYPE(*INQ) KEY(request-one) MSG('Continue?')",
                catalog,
                None,
            )
            .unwrap();
        assert_eq!(result.tables[0].columns, vec!["NUMBER", "STATE"]);
        result.tables[0].rows[0][0]
            .as_ref()
            .unwrap()
            .parse()
            .unwrap()
    }
    #[test]
    fn utf8_variables_expand_under_authority_and_errors_never_change_queue() {
        let (root, _queue, manager, sender, _operator, catalog) = fixture();
        crate::context::with_context(&sender.context, || {
            super::super::message_file::execute(None, "CRTMSGF", "MSGF(QSYS/VARIABLES)").unwrap();
            super::super::message_file::execute(
                None,
                "ADDMSGD",
                "MSGF(QSYS/VARIABLES) MSGID(APP0001) MSGTYPE(*INFO) PARMS(2) MSG('Order {1}: {2}')",
            )
            .unwrap();
        });
        let raw = "TOMSGQ(QSYS/FIXTURE) KEY(utf8-service) MSGF(QSYS/VARIABLES) MSGID(APP0001) ARG1('José') ARG2('東京 {1}')";
        let first = manager
            .execute(&sender, "SNDPGMMSG", raw, &catalog, None)
            .unwrap();
        let number = first.tables[0].rows[0][0]
            .as_ref()
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(
            manager.store().unwrap().get(number).unwrap().unwrap().text,
            "Order José: 東京 {1}"
        );
        assert_eq!(
            manager
                .execute(&sender, "SNDPGMMSG", raw, &catalog, None)
                .unwrap()
                .tables[0]
                .rows,
            first.tables[0].rows
        );
        let state = root.path().join(".messages/state.json");
        let before = std::fs::read(&state).unwrap();
        for invalid in [
            raw.replace(" ARG1('José')", ""),
            raw.replace(" ARG2('東京 {1}')", ""),
            format!("{raw} ARG3(extra)"),
            raw.replace("ARG1('José')", "ARG1('Other')"),
            format!("{raw} MSG(override)"),
        ] {
            assert!(
                manager
                    .execute(&sender, "SNDPGMMSG", &invalid, &catalog, None)
                    .is_err()
            );
            assert_eq!(std::fs::read(&state).unwrap(), before);
        }
    }
    #[test]
    fn definition_send_revalidates_authority_and_rejects_replaced_catalog_retry() {
        let (root, _queue, manager, sender, _operator, catalog) = fixture();
        let path = root.path().join("QSYS/DEFINITIONS");
        crate::context::with_context(&sender.context, || {
            super::super::message_file::execute(None, "CRTMSGF", "MSGF(QSYS/DEFINITIONS)").unwrap();
            super::super::message_file::execute(
                None,
                "ADDMSGD",
                "MSGF(QSYS/DEFINITIONS) MSGID(APP0001) MSGTYPE(*INFO) MSG('Same text')",
            )
            .unwrap();
        });
        let raw = "TOMSGQ(QSYS/FIXTURE) KEY(definition) MSGF(QSYS/DEFINITIONS) MSGID(APP0001)";
        let sent = manager
            .execute(&sender, "SNDPGMMSG", raw, &catalog, None)
            .unwrap();
        assert_eq!(sent.tables[0].rows[0][1].as_deref(), Some("INFO"));
        let number = sent.tables[0].rows[0][0].as_ref().unwrap().parse().unwrap();
        let original = manager
            .store()
            .unwrap()
            .get(number)
            .unwrap()
            .unwrap()
            .clone();
        assert!(
            matches!(&original.source, crate::messaging::Source::Definition { file_id, message_id } if file_id.len()==32 && message_id=="APP0001")
        );
        assert_eq!(
            manager
                .execute(&sender, "SNDPGMMSG", raw, &catalog, None)
                .unwrap()
                .tables[0]
                .rows,
            sent.tables[0].rows
        );
        for invalid_raw in [
            format!("{raw} MSG(override)"),
            format!("{raw} MSGTYPE(*INQ)"),
            raw.replace(" MSGID(APP0001)", ""),
            raw.replace("APP0001", "APP9999"),
        ] {
            assert!(
                manager
                    .execute(&sender, "SNDPGMMSG", &invalid_raw, &catalog, None)
                    .is_err()
            );
        }
        xattr::set(&path, object::L400_OWNER_ATTR, b"DAEMON").unwrap();
        let uid = crate::identity::named_account("DAEMON").unwrap().unwrap().0;
        xattr::set(
            &path,
            object::L400_OWNER_UID_ATTR,
            uid.to_string().as_bytes(),
        )
        .unwrap();
        crate::auth::set_object_authorities(
            &path,
            &[("*PUBLIC".into(), L400Authority::Exclude)].into(),
        )
        .unwrap();
        assert!(
            manager
                .execute(&sender, "SNDPGMMSG", raw, &catalog, None)
                .is_err()
        );
        crate::auth::set_object_authorities(
            &path,
            &[
                (sender.context.identity.profile.clone(), L400Authority::Use),
                ("*PUBLIC".into(), L400Authority::Exclude),
            ]
            .into(),
        )
        .unwrap();
        assert_eq!(
            manager
                .execute(&sender, "SNDPGMMSG", raw, &catalog, None)
                .unwrap()
                .tables[0]
                .rows,
            sent.tables[0].rows
        );
        let manager_store = manager
            .store()
            .unwrap()
            .get(number)
            .unwrap()
            .unwrap()
            .clone();
        assert_eq!(manager_store, original);
        xattr::set(&path, object::L400_ID_ATTR, "b".repeat(32).as_bytes()).unwrap();
        assert!(
            manager
                .execute(&sender, "SNDPGMMSG", raw, &catalog, None)
                .is_err()
        );
        assert_eq!(
            manager
                .store()
                .unwrap()
                .queue("synthetic-inquiry-queue")
                .unwrap(),
            vec![&original]
        );
        drop(manager);
        let manager = Manager::open(root.path()).unwrap();
        assert_eq!(
            manager.store().unwrap().get(number).unwrap(),
            Some(&original)
        );
    }
    #[test]
    fn append_only_typed_messages_are_visible_but_never_answered_or_waited() {
        let (_root, _path, manager, sender, operator, catalog) = fixture();
        for (kind, state) in [("*INFO", "INFO"), ("*DIAG", "DIAGNOSTIC")] {
            let raw = format!(
                "TOMSGQ(QSYS/FIXTURE) MSGTYPE({kind}) KEY({state}) MSG('Synthetic notice')"
            );
            let sent = manager
                .execute(&sender, "SNDPGMMSG", &raw, &catalog, None)
                .unwrap();
            assert_eq!(sent.tables[0].columns, ["NUMBER", "STATE"]);
            assert_eq!(sent.tables[0].rows[0][1].as_deref(), Some(state));
            let number = sent.tables[0].rows[0][0].as_ref().unwrap();
            assert!(
                manager
                    .execute(&sender, "DSPMSG", "MSGQ(QSYS/FIXTURE)", &catalog, None)
                    .is_err()
            );
            assert!(
                manager
                    .execute(
                        &operator,
                        "SNDRPY",
                        &format!("MSGQ(QSYS/FIXTURE) MSGKEY({number}) KEY(reply) RPY('Yes')"),
                        &catalog,
                        None
                    )
                    .is_err()
            );
            assert!(
                manager
                    .execute(
                        &sender,
                        "L400WAITMSG",
                        &format!("MSGQ(QSYS/FIXTURE) MSGKEY({number}) WAIT(0)"),
                        &catalog,
                        None
                    )
                    .is_err()
            );
            let seen = manager
                .execute(
                    &operator,
                    "DSPMSG",
                    &format!("MSGQ(QSYS/FIXTURE) MSGKEY({number})"),
                    &catalog,
                    None,
                )
                .unwrap();
            assert_eq!(seen.tables[0].rows[0][1].as_deref(), Some(state));
            assert_eq!(seen.tables[0].rows[0][6].as_deref(), Some(""));
            assert_eq!(
                manager
                    .execute(&sender, "SNDPGMMSG", &raw, &catalog, None)
                    .unwrap()
                    .tables[0]
                    .rows,
                sent.tables[0].rows
            );
        }
    }
    #[test]
    fn append_only_sender_cannot_read_reply_or_receive_another_senders_decision() {
        let (_root, _path, manager, sender, operator, catalog) = fixture();
        let number = send(&manager, &sender, &catalog);
        assert!(
            manager
                .execute(&sender, "DSPMSG", "MSGQ(QSYS/FIXTURE)", &catalog, None)
                .is_err()
        );
        assert!(
            manager
                .execute(
                    &sender,
                    "SNDRPY",
                    &format!("MSGQ(QSYS/FIXTURE) MSGKEY({number}) KEY(reply) RPY('Yes')"),
                    &catalog,
                    None
                )
                .is_err()
        );
        let pending = manager
            .execute(
                &sender,
                "L400WAITMSG",
                &format!("MSGQ(QSYS/FIXTURE) MSGKEY({number}) WAIT(0)"),
                &catalog,
                None,
            )
            .unwrap();
        assert_eq!(pending.tables[0].rows[0][1].as_deref(), Some("PENDING"));
        assert!(
            manager
                .execute(
                    &operator,
                    "L400WAITMSG",
                    &format!("MSGQ(QSYS/FIXTURE) MSGKEY({number})"),
                    &catalog,
                    None
                )
                .is_err()
        );
        let seen = manager
            .execute(&operator, "DSPMSG", "MSGQ(QSYS/FIXTURE)", &catalog, None)
            .unwrap();
        assert_eq!(seen.tables[0].rows[0][5].as_deref(), Some("Continue?"));
    }
    #[test]
    fn operator_reply_retry_and_sender_retry_revalidate_current_authority() {
        let (root, path, manager, sender, operator, catalog) = fixture();
        let number = send(&manager, &sender, &catalog);
        let reply = format!("MSGQ(QSYS/FIXTURE) MSGKEY({number}) KEY(reply-one) RPY('Proceed')");
        manager
            .execute(&operator, "SNDRPY", &reply, &catalog, None)
            .unwrap();
        manager
            .execute(&operator, "SNDRPY", &reply, &catalog, None)
            .unwrap();
        assert!(
            manager
                .execute(
                    &operator,
                    "SNDRPY",
                    &reply.replace("Proceed", "Changed"),
                    &catalog,
                    None
                )
                .is_err()
        );
        let received = manager
            .execute(
                &sender,
                "L400WAITMSG",
                &format!("MSGQ(QSYS/FIXTURE) MSGKEY({number})"),
                &catalog,
                None,
            )
            .unwrap();
        assert_eq!(received.tables[0].rows[0][2].as_deref(), Some("Proceed"));
        let retry = send(&manager, &sender, &catalog);
        assert_eq!(retry, number);
        crate::context::with_context(&sender.context, || {
            let _write = catalog.write().unwrap();
            super::super::authority::fixture_grant(
                root.path(),
                &path,
                operator.peer.uid,
                &operator.context.identity.profile,
                Grant::legacy(L400Authority::Exclude),
            )
            .unwrap();
            super::super::authority::fixture_grant(
                root.path(),
                &path,
                sender.peer.uid,
                &sender.context.identity.profile,
                Grant::legacy(L400Authority::Exclude),
            )
            .unwrap();
        });
        assert!(
            manager
                .execute(&operator, "SNDRPY", &reply, &catalog, None)
                .is_err()
        );
        assert!(
            manager
                .execute(
                    &sender,
                    "SNDPGMMSG",
                    "TOMSGQ(QSYS/FIXTURE) MSGTYPE(*INQ) KEY(request-one) MSG('Continue?')",
                    &catalog,
                    None
                )
                .is_err()
        );
        assert!(
            manager
                .execute(
                    &sender,
                    "L400WAITMSG",
                    &format!("MSGQ(QSYS/FIXTURE) MSGKEY({number})"),
                    &catalog,
                    None
                )
                .is_err()
        );
        assert_eq!(
            manager
                .store()
                .unwrap()
                .queue("synthetic-inquiry-queue")
                .unwrap()
                .len(),
            1
        );
    }
    #[test]
    fn waiting_releases_both_locks_for_operator_and_preserves_inquiry_on_timeout() {
        let (_root, _path, manager, sender, operator, catalog) = fixture();
        let number = send(&manager, &sender, &catalog);
        std::thread::scope(|scope| {
            let waiting_manager = manager.clone();
            let waiting_catalog = catalog.clone();
            let waiting_root = sender.context.root.clone();
            let peer = sender.peer;
            let waiter = scope.spawn(move || {
                let waiting_session = Session::create(&waiting_root, peer, None)?;
                waiting_manager.execute(
                    &waiting_session,
                    "L400WAITMSG",
                    &format!("MSGQ(QSYS/FIXTURE) MSGKEY({number}) WAIT(2)"),
                    &waiting_catalog,
                    None,
                )
            });
            std::thread::sleep(Duration::from_millis(60));
            // A catalog write and store lock can both complete while the waiter is active.
            let write = catalog.write().unwrap();
            let store = manager.store().unwrap();
            assert!(!waiter.is_finished());
            drop(store);
            drop(write);
            manager
                .execute(
                    &operator,
                    "SNDRPY",
                    &format!("MSGQ(QSYS/FIXTURE) MSGKEY({number}) KEY(reply) RPY('Yes')"),
                    &catalog,
                    None,
                )
                .unwrap();
            let response = waiter.join().unwrap().unwrap();
            assert_eq!(response.tables[0].rows[0][2].as_deref(), Some("Yes"));
        });
        let second = manager
            .execute(
                &sender,
                "SNDPGMMSG",
                "TOMSGQ(QSYS/FIXTURE) MSGTYPE(*INQ) KEY(request-two) MSG('Again?')",
                &catalog,
                None,
            )
            .unwrap();
        let second = second.tables[0].rows[0][0].as_ref().unwrap();
        let timeout = manager
            .execute(
                &sender,
                "L400WAITMSG",
                &format!("MSGQ(QSYS/FIXTURE) MSGKEY({second}) WAIT(1)"),
                &catalog,
                None,
            )
            .unwrap();
        assert_eq!(timeout.tables[0].rows[0][1].as_deref(), Some("TIMEOUT"));
        assert_eq!(
            manager
                .store()
                .unwrap()
                .queue("synthetic-inquiry-queue")
                .unwrap()
                .len(),
            2
        );
    }
    #[test]
    fn revocation_during_wait_fails_without_deleting_the_pending_inquiry() {
        let (root, path, manager, sender, _operator, catalog) = fixture();
        let number = send(&manager, &sender, &catalog);
        std::thread::scope(|scope| {
            let waiting_manager = manager.clone();
            let waiting_catalog = catalog.clone();
            let waiting_root = sender.context.root.clone();
            let peer = sender.peer;
            let waiter = scope.spawn(move || {
                let waiting_session = Session::create(&waiting_root, peer, None)?;
                waiting_manager.execute(
                    &waiting_session,
                    "L400WAITMSG",
                    &format!("MSGQ(QSYS/FIXTURE) MSGKEY({number}) WAIT(2)"),
                    &waiting_catalog,
                    None,
                )
            });
            std::thread::sleep(Duration::from_millis(60));
            crate::context::with_context(&sender.context, || {
                let _write = catalog.write().unwrap();
                super::super::authority::fixture_grant(
                    root.path(),
                    &path,
                    sender.peer.uid,
                    &sender.context.identity.profile,
                    Grant::legacy(L400Authority::Exclude),
                )
                .unwrap();
            });
            assert!(waiter.join().unwrap().is_err());
        });
        assert!(
            manager
                .store()
                .unwrap()
                .get(number)
                .unwrap()
                .unwrap()
                .reply
                .is_none()
        );
    }
    #[test]
    fn malformed_parameters_and_cancellation_never_admit_messages() {
        let (_root, _path, manager, sender, _operator, catalog) = fixture();
        assert_eq!(
            manager
                .execute(
                    &sender,
                    "SNDPGMMSG",
                    "TOMSGQ(QSYS/FIXTURE) MSGTYPE(*ESCAPE) KEY(a) MSG('No')",
                    &catalog,
                    None
                )
                .unwrap()
                .code,
            "CPF0006"
        );
        for raw in [
            "TOMSGQ(QSYS/FIXTURE) MSGTYPE(*INQ) KEY(a) MSG('No') USER(ROOT)",
            "TOMSGQ(QSYS/FIXTURE) MSGTYPE(*INQ) KEY(a) KEY(b) MSG('No')",
        ] {
            assert!(
                manager
                    .execute(&sender, "SNDPGMMSG", raw, &catalog, None)
                    .is_err()
            );
        }
        for raw in [
            "MSGQ(QSYS/FIXTURE) MSGKEY(0)",
            "MSGQ(QSYS/FIXTURE) MSGKEY(1) WAIT(31)",
            "MSGQ(QSYS/FIXTURE) MSGKEY(1) WAIT(-1)",
        ] {
            assert!(
                manager
                    .execute(&sender, "L400WAITMSG", raw, &catalog, None)
                    .is_err()
            );
        }
        crate::cancellation::scope(Arc::new(std::sync::atomic::AtomicBool::new(true)), || {
            assert!(
                manager
                    .execute(
                        &sender,
                        "SNDPGMMSG",
                        "TOMSGQ(QSYS/FIXTURE) MSGTYPE(*INQ) KEY(a) MSG('No')",
                        &catalog,
                        None
                    )
                    .is_err()
            )
        });
        assert!(
            manager
                .store()
                .unwrap()
                .queue("synthetic-inquiry-queue")
                .unwrap()
                .is_empty()
        );
    }
}
