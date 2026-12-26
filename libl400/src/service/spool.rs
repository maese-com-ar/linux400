//! Authenticated spool subset. Writers are trusted-core/synthetic only; no
//! remote activation, real printer destination or automatic deletion.
mod continuous;
pub(super) mod export;
mod inventory;
mod lifecycle;
mod ownership;
pub(in crate::service) mod printer;
mod writers;
use super::{KernelGuard, Response, ResultTable, Session};
use crate::{
    auth::{self, L400Authority, L400Identity},
    object,
    spool::{self, Actor, QueueRef, State},
};
use std::{
    io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{Mutex, RwLock},
};
fn invalid(s: impl ToString) -> io::Error {
    io::Error::other(s.to_string())
}
fn denied() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "Spool/output queue unavailable or unauthorized",
    )
}
#[derive(Clone)]
pub(super) struct Manager {
    root: PathBuf,
    store: std::sync::Arc<Mutex<Option<spool::Store>>>,
    workers: std::sync::Arc<Mutex<std::collections::BTreeMap<String, continuous::Worker>>>,
    joining: std::sync::Arc<Mutex<std::collections::BTreeMap<String, String>>>,
}
// Prepared only inside the caller's catalog write guard. Content stays immutable
// and held; this is a compiler result, never a publication receipt or writer job.
pub(super) struct CompilationListing {
    manager: Manager,
    queue: QueueRef,
    actor: Actor,
    key: String,
}
impl CompilationListing {
    pub(super) fn admit(&self, session: &Session, content: &str) -> io::Result<String> {
        self.manager.authorize(
            session,
            &self.queue.spec(),
            L400Authority::Change,
            Some(&self.queue),
        )?;
        let mut storage = self
            .manager
            .store
            .lock()
            .map_err(|_| invalid("Spool storage unavailable"))?;
        let store = storage
            .as_mut()
            .ok_or_else(|| invalid("Spool storage unavailable"))?;
        let file = store.admit(
            self.queue.clone(),
            self.actor.clone(),
            &self.key,
            "L4COMPILE",
            content,
            true,
        )?;
        Ok(format!(
            "Compiler listing: SPLF({}) OUTQ({}) [held; program publication not certified]",
            file.number,
            self.queue.spec()
        ))
    }
}
impl Manager {
    pub(super) fn new(root: &Path) -> Self {
        Self {
            root: root.into(),
            store: std::sync::Arc::new(Mutex::new(None)),
            workers: std::sync::Arc::new(Mutex::new(std::collections::BTreeMap::new())),
            joining: std::sync::Arc::new(Mutex::new(std::collections::BTreeMap::new())),
        }
    }
    pub(super) fn prepare_compilation_listing(
        &self,
        session: &Session,
        spec: &str,
    ) -> io::Result<CompilationListing> {
        use std::io::Read;
        if session.context.root != self.root {
            return Err(denied());
        }
        let (queue, _) = self.authorize(session, spec, L400Authority::Change, None)?;
        let actor = self.actor(session, &session.context.identity)?;
        let mut random = [0u8; 16];
        std::fs::File::open("/dev/urandom")?.read_exact(&mut random)?;
        let key = random.iter().map(|b| format!("{b:02x}")).collect();
        let mut storage = self
            .store
            .lock()
            .map_err(|_| invalid("Spool storage unavailable"))?;
        if storage.is_none() {
            *storage = Some(spool::Store::open(&self.root.join(".spool"))?);
        }
        storage.as_ref().unwrap().files()?;
        Ok(CompilationListing {
            manager: self.clone(),
            queue,
            actor,
            key,
        })
    }
    pub(super) fn handles(c: &str) -> bool {
        matches!(
            c,
            "CHGOBJOWN"
                | "CRTOUTQ"
                | "L400RNMOUTQ"
                | "DLTOUTQ"
                | "WRKWTR"
                | "L400CRTWTR"
                | "L400RUNWTR"
                | "L400STARTWTR"
                | "L400ENDWTR"
                | "L400DSPWTR"
                | "L400RECONWTR"
                | "CRTPRTF"
                | "CRTDSPF"
                | "L400DSPDSP"
                | "L400DSPPRT"
                | "L400PRTF"
                | "L400SPOOL"
                | "WRKSPLF"
                | "DSPSPLF"
                | "HLDSPOOL"
                | "RLSSPOOL"
                | "CHGSPLFA"
                | "DLTSPLF"
                | "WRKOUTQ"
                | "DSPOUTQ"
                | "HLDOUTQ"
                | "RLSOUTQ"
        )
    }
    pub(super) fn handles_request(c: &str, raw: &str) -> bool {
        Self::handles(c)
            || (c == "RNMOBJ"
                && crate::cl::parse_fields(raw)
                    .ok()
                    .is_some_and(|f| f.get("OBJTYPE").is_some_and(|v| v == "*OUTQ")))
    }
    fn authorize(
        &self,
        session: &Session,
        spec: &str,
        right: L400Authority,
        expected: Option<&QueueRef>,
    ) -> io::Result<(QueueRef, bool)> {
        let identity = crate::identity::account_identity(session.peer.uid, session.peer.gid)?;
        if identity.uid != session.context.identity.uid
            || identity.profile != session.context.identity.profile
        {
            return Err(denied());
        }
        let mut ctx = session.context.clone();
        ctx.identity = identity.clone();
        crate::context::with_context(&ctx, || {
            let path = object::resolve_typed_object_path(&self.root, spec, None, "*OUTQ")
                .map_err(invalid)?;
            let relative = path.strip_prefix(&self.root).map_err(invalid)?;
            if relative.components().count()!=2||relative.components().any(|c|!matches!(c,std::path::Component::Normal(n) if n.to_str().is_some_and(|n|object::validate_object_name(n).is_ok()))){return Err(denied());}
            let m = std::fs::symlink_metadata(&path)?;
            let library = path.parent().ok_or_else(denied)?;
            if !m.is_file()
                || m.nlink() != 1
                || !std::fs::symlink_metadata(library)?.is_dir()
                || object::describe_object(library).map_err(invalid)?.objtype != "*LIB"
                || object::describe_object(&path).map_err(invalid)?.objtype != "*OUTQ"
                || !auth::check_authority_for_identity(
                    path.parent().ok_or_else(denied)?,
                    &identity,
                    L400Authority::Use,
                )
                .map_err(invalid)?
                || !auth::check_authority_for_identity(&path, &identity, right).map_err(invalid)?
            {
                return Err(denied());
            }
            let q = QueueRef {
                object_id: String::from_utf8(
                    xattr::get(&path, object::L400_ID_ATTR)?.ok_or_else(denied)?,
                )
                .map_err(invalid)?,
                library: path
                    .parent()
                    .and_then(Path::file_name)
                    .and_then(|n| n.to_str())
                    .ok_or_else(denied)?
                    .into(),
                name: path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .ok_or_else(denied)?
                    .into(),
            };
            if expected.is_some_and(|e| e != &q) {
                return Err(denied());
            }
            let held = match crate::storage::read_string_attr(
                &path,
                crate::storage::L400_OUTQ_DEFAULT_STATUS_ATTR,
            )
            .map_err(invalid)?
            .as_deref()
            {
                None | Some("READY" | "*READY") => false,
                Some("HELD" | "*HELD") => true,
                _ => {
                    return Err(invalid(
                        "Unsupported output queue default status; no implicit conversion",
                    ));
                }
            };
            Ok((q, held))
        })
    }
    fn actor(&self, session: &Session, identity: &L400Identity) -> io::Result<Actor> {
        let job = if let Some(c) = &session.control {
            Some(c.current_binding(session)?.number)
        } else {
            None
        };
        Ok(Actor {
            uid: identity.uid,
            profile: identity.profile.clone(),
            session: crate::scheduler::SessionId::try_from(session.job_id.clone())?,
            job,
        })
    }
    fn right(session: &Session, f: &spool::Spool, own: L400Authority) -> L400Authority {
        if f.source.uid == session.peer.uid && f.source.profile == session.context.identity.profile
        {
            own
        } else {
            L400Authority::All
        }
    }
    pub(super) fn execute(
        &self,
        session: &Session,
        command: &str,
        raw: &str,
        catalog: &RwLock<()>,
        guard: Option<&KernelGuard>,
    ) -> io::Result<Response> {
        if matches!(
            command,
            "CRTPRTF" | "CRTDSPF" | "L400DSPDSP" | "L400DSPPRT" | "L400PRTF"
        ) {
            return printer::execute(self, session, command, raw, catalog, guard);
        }
        if command == "CHGOBJOWN" {
            return self.change_owner(session, raw, catalog, guard);
        }
        if matches!(command, "CRTOUTQ" | "DLTOUTQ" | "L400RNMOUTQ" | "RNMOBJ") {
            return self.queue_lifecycle(session, command, raw, catalog, guard);
        }
        let command = if command == "WRKWTR" {
            "L400DSPWTR"
        } else {
            command
        };
        if matches!(
            command,
            "L400CRTWTR"
                | "L400RUNWTR"
                | "L400STARTWTR"
                | "L400ENDWTR"
                | "L400DSPWTR"
                | "L400RECONWTR"
        ) {
            return self.writer_command(session, command, raw, catalog, guard);
        }
        if session.context.root != self.root {
            return Err(denied());
        }
        let tokens = crate::cl::tokenize(raw).map_err(invalid)?;
        if tokens
            .iter()
            .any(|t| crate::cl::named_argument(t).ok().flatten().is_none())
        {
            return Err(invalid("Spool commands require keyword parameters"));
        }
        let fields = crate::cl::parse_fields(raw).map_err(invalid)?;
        let allowed: &[&str] = match command {
            "L400SPOOL" => &["OUTQ", "OUTQID", "KEY", "NAME", "TEXT"],
            "DSPSPLF" => &["SPLF", "OUTQID", "KEY", "DETAIL"],
            "WRKSPLF" => &["OUTQ", "SPLF", "JOB", "OUTQID"],
            "WRKOUTQ" | "DSPOUTQ" | "HLDOUTQ" | "RLSOUTQ" => &["OUTQ", "OUTQID"],
            "CHGSPLFA" => &["SPLF", "STATUS", "OUTQ", "RTNDAYS"],
            "DLTSPLF" => &["SPLF", "CONFIRM"],
            _ => &["SPLF"],
        };
        if fields.keys().any(|k| !allowed.contains(&k.as_str())) {
            return Err(invalid(
                "Unsupported spool parameter; no identity/path/destination override",
            ));
        }
        let required = |k: &str| {
            fields
                .get(k)
                .filter(|v| !v.is_empty())
                .ok_or_else(|| invalid(format!("{k} is required")))
        };
        let n = fields
            .get("SPLF")
            .map(|v| v.parse::<u64>().map_err(invalid))
            .transpose()?;
        if n == Some(0) {
            return Err(invalid("Positive durable SPLF number required"));
        }
        let change = matches!(command, "HLDSPOOL" | "RLSSPOOL" | "CHGSPLFA" | "DLTSPLF");
        if !matches!(
            command,
            "L400SPOOL" | "WRKSPLF" | "WRKOUTQ" | "DSPOUTQ" | "HLDOUTQ" | "RLSOUTQ"
        ) && n.is_none()
        {
            return Err(invalid("SPLF is required"));
        }
        if command == "DLTSPLF" && required("CONFIRM")? != "*YES" {
            return Err(invalid("DLTSPLF requires CONFIRM(*YES)"));
        }
        let retention = if let Some(value) = fields.get("RTNDAYS") {
            let days = value.parse::<u16>().map_err(invalid)?;
            if !(1..=3650).contains(&days) || days.to_string() != *value || fields.len() != 2 {
                return Err(invalid("Specify only SPLF and RTNDAYS(1..3650)"));
            }
            Some(days)
        } else {
            None
        };
        let status = if command == "CHGSPLFA" && retention.is_none() {
            match (fields.get("STATUS"), fields.get("OUTQ")) {
                (Some(s), None) => match s.as_str() {
                    "READY" | "*READY" => Some(false),
                    "HELD" | "*HELD" => Some(true),
                    _ => return Err(invalid("Only READY/HELD status supported")),
                },
                (None, Some(q)) => {
                    let parts = q.split('/').collect::<Vec<_>>();
                    if parts.len() != 2
                        || parts
                            .iter()
                            .any(|name| object::validate_object_name(name).is_err())
                    {
                        return Err(invalid("Routing requires explicit OUTQ(LIB/OUTQ)"));
                    }
                    None
                }
                _ => {
                    return Err(invalid(
                        "CHGSPLFA requires exactly one of STATUS, RTNDAYS or explicit OUTQ",
                    ));
                }
            }
        } else {
            None
        };
        let identity = crate::identity::account_identity(session.peer.uid, session.peer.gid)?;
        if identity.uid != session.context.identity.uid
            || identity.profile != session.context.identity.profile
        {
            return Err(denied());
        }
        let _read = catalog
            .try_read()
            .map_err(|_| invalid("Catalog busy; retry spool command"))?;
        if let Some(g) = guard {
            g.check()?;
        }
        if crate::cancellation::requested() || super::filesystem::pending(&self.root)? {
            return Err(invalid(
                "Spool command cancelled or catalog recovery required",
            ));
        }
        if matches!(
            command,
            "WRKOUTQ" | "DSPOUTQ" | "HLDOUTQ" | "RLSOUTQ" | "WRKSPLF"
        ) {
            super::command_catalog::authorize_compiled(session, command)?;
        }
        let queues = if command == "WRKOUTQ" {
            inventory::scope(fields.get("OUTQ").map(String::as_str))?
                .map(|library| self.visible_queues(session, library.as_deref()))
                .transpose()?
        } else {
            None
        };
        if matches!(command, "WRKOUTQ" | "WRKSPLF")
            && fields.contains_key("OUTQID")
            && (queues.is_some() || !fields.contains_key("OUTQ"))
        {
            return Err(invalid("OUTQID requires a specific output queue"));
        }
        let query_queue = if queues.is_none()
            && (command == "L400SPOOL"
                || matches!(command, "WRKOUTQ" | "DSPOUTQ" | "HLDOUTQ" | "RLSOUTQ")
                || fields.contains_key("OUTQ"))
        {
            let r = if matches!(command, "L400SPOOL" | "CHGSPLFA") {
                L400Authority::Change
            } else if matches!(command, "HLDOUTQ" | "RLSOUTQ") {
                if super::operations::special::permits(
                    session,
                    super::operations::special::Role::SplCtl,
                ) {
                    L400Authority::Change
                } else {
                    L400Authority::All
                }
            } else {
                L400Authority::Use
            };
            let queue = self.authorize(session, required("OUTQ")?, r, None)?;
            if fields
                .get("OUTQID")
                .is_some_and(|id| *id != queue.0.object_id)
            {
                return Err(invalid("Output queue identity changed before admission"));
            }
            Some(queue)
        } else {
            None
        };
        let selected_job = fields
            .get("JOB")
            .map(|value| -> io::Result<_> {
                let selected = value.parse::<super::JobSelector>()?;
                let (job, binding) = session
                    .batch
                    .as_ref()
                    .ok_or_else(|| invalid("Persistent scheduler required for JOB selector"))?
                    .wait_target(session, selected.number())?;
                if !selected.matches(job.number, &job.context.profile, &job.name) {
                    return Err(denied());
                }
                Ok((job, binding))
            })
            .transpose()?;
        let mut storage = self
            .store
            .lock()
            .map_err(|_| invalid("Spool storage busy/unavailable; no automatic reopen"))?;
        if storage.is_none() {
            let dir = self.root.join(".spool");
            let exists = match std::fs::symlink_metadata(&dir) {
                Ok(_) => true,
                Err(e) if e.kind() == io::ErrorKind::NotFound => false,
                Err(e) => return Err(e),
            };
            if command == "L400SPOOL" || matches!(command, "HLDOUTQ" | "RLSOUTQ") || exists {
                *storage = Some(spool::Store::open(&dir)?);
            } else if command == "WRKSPLF" {
                return Ok(list_table(vec![]));
            } else if let Some(queues) = queues {
                return self.inventory(session, queues, None);
            } else if matches!(command, "WRKOUTQ" | "DSPOUTQ") {
                return Ok(queue_table(&query_queue.as_ref().unwrap().0, false, 0));
            } else {
                return Err(denied());
            }
        }
        let store = storage.as_mut().unwrap();
        if let Some(queues) = queues {
            return self.inventory(session, queues, Some(store));
        }
        if command == "L400SPOOL" {
            let (q, held) = query_queue.unwrap();
            let f = store.admit(
                q,
                self.actor(session, &identity)?,
                required("KEY")?,
                fields.get("NAME").map_or("QPRINT", String::as_str),
                required("TEXT")?,
                held,
            )?;
            // A repeated original admission key may now refer to another OUTQ.
            // Do not disclose its current queue/receipt after destination revocation.
            if f.queue != f.admission_queue {
                let current = &store.queue(&f.queue)?.ok_or_else(denied)?.identity;
                self.authorize(session, &current.spec(), L400Authority::Use, Some(current))?;
            }
            return Ok(list_table(vec![row(store, &f)?]));
        }
        if matches!(command, "WRKOUTQ" | "DSPOUTQ" | "HLDOUTQ" | "RLSOUTQ") {
            let (q, _) = query_queue.unwrap();
            if matches!(command, "HLDOUTQ" | "RLSOUTQ") {
                store.hold_queue(q.clone(), command == "HLDOUTQ")?;
            }
            let (held, count) = self.queue_status(session, Some(store), &q)?;
            return Ok(queue_table(&q, held, count));
        }
        if command == "WRKSPLF" {
            let mut rows = vec![];
            for f in store.files()?.iter().filter(|f| {
                f.state != State::Cancelled
                    && selected_job.as_ref().is_none_or(|(job, binding)| {
                        binding.as_ref().is_some_and(|binding| {
                            f.source.job == Some(job.number)
                                && f.source.session == binding.session
                                && f.source.uid == job.context.uid
                                && f.source.profile == job.context.profile
                        })
                    })
                    && n.is_none_or(|n| n == f.number)
                    && query_queue
                        .as_ref()
                        .is_none_or(|(q, _)| q.object_id == f.queue)
            }) {
                let q = &store.queue(&f.queue)?.ok_or_else(denied)?.identity;
                if self
                    .authorize(
                        session,
                        &q.spec(),
                        Self::right(session, f, L400Authority::Use),
                        Some(q),
                    )
                    .is_ok()
                {
                    rows.push(row(store, f)?);
                }
            }
            if rows.len() > 64 {
                return Err(invalid("Spool result limit; select OUTQ and/or SPLF"));
            }
            if n.is_some() && rows.is_empty() {
                return Err(denied());
            }
            return Ok(list_table(rows));
        }
        let f = store.file(n.unwrap())?.clone();
        let q = &store.queue(&f.queue)?.ok_or_else(denied)?.identity;
        self.authorize(
            session,
            &q.spec(),
            Self::right(
                session,
                &f,
                if change {
                    L400Authority::Change
                } else {
                    L400Authority::Use
                },
            ),
            Some(q),
        )?;
        if command == "DSPSPLF" {
            if f.state == State::Cancelled {
                return Err(denied());
            }
            // A business receipt must not match a moved file or a second
            // producer with identical text. Ordinary authorized reads retain
            // their existing semantics, including operator *ALL access.
            if (fields.contains_key("OUTQID") || fields.contains_key("KEY"))
                && (required("OUTQID")? != &f.admission_queue
                    || f.queue != f.admission_queue
                    || required("KEY")? != &f.key
                    || f.source.uid != identity.uid
                    || f.source.profile != identity.profile)
            {
                return Err(denied());
            }
            if let Some(detail) = fields.get("DETAIL") {
                if detail != "*RETENTION" || fields.len() != 2 {
                    return Err(invalid("Specify only SPLF and DETAIL(*RETENTION)"));
                }
                return retention_table(&f);
            }
            return Ok(Response {
                tables: vec![ResultTable {
                    columns: ["NUMBER", "CONTENT", "SHA256", "STATE"]
                        .into_iter()
                        .map(String::from)
                        .collect(),
                    rows: vec![vec![
                        Some(f.number.to_string()),
                        Some(f.content),
                        Some(f.digest),
                        Some(format!("{:?}", f.state)),
                    ]],
                }],
                ..Response::status("CPF0000", "Authenticated spool content; no local fallback")
            });
        }
        match command {
            "HLDSPOOL" => store.hold(f.number, true)?,
            "RLSSPOOL" => store.hold(f.number, false)?,
            "CHGSPLFA" => {
                if let Some(days) = retention {
                    store.retain(f.number, days)?;
                    return retention_table(store.file(f.number)?);
                } else if let Some((destination, _)) = query_queue {
                    store.route(f.number, destination)?;
                } else {
                    store.hold(f.number, status.unwrap())?;
                }
            }
            "DLTSPLF" => store.cancel(f.number)?,
            _ => return Err(invalid("Unsupported spool command")),
        }
        Ok(list_table(vec![row(store, store.file(f.number)?)?]))
    }
}
fn retention_table(file: &spool::Spool) -> io::Result<Response> {
    let until = file.retain_until_utc.map(|n| n.to_string());
    let protected = if file.protected()? { "*YES" } else { "*NO" };
    let message = if let Some(timestamp) = file.retain_until_utc {
        let mut tm = std::mem::MaybeUninit::<libc::tm>::uninit();
        let seconds = u64::try_from(timestamp)
            .map_err(invalid)?
            .try_into()
            .map_err(invalid)?;
        // gmtime_r only writes the caller's buffer, without changing local TZ.
        if unsafe { libc::gmtime_r(&seconds, tm.as_mut_ptr()) }.is_null() {
            return Err(invalid("Invalid retention timestamp"));
        }
        let tm = unsafe { tm.assume_init() };
        format!(
            "SPLF {} protected {}. Deadline {:04}-{:02}-{:02} {:02}:{:02}:{:02} UTC",
            file.number,
            protected,
            tm.tm_year + 1900,
            tm.tm_mon + 1,
            tm.tm_mday,
            tm.tm_hour,
            tm.tm_min,
            tm.tm_sec
        )
    } else {
        format!("SPLF {} has no retention deadline.", file.number)
    };
    Ok(Response {
        tables: vec![ResultTable {
            columns: ["NUMBER", "RETAIN_UNTIL_UTC", "PROTECTED"]
                .map(String::from)
                .to_vec(),
            rows: vec![vec![
                Some(file.number.to_string()),
                until,
                Some(protected.into()),
            ]],
        }],
        ..Response::status("CPF0000", message)
    })
}
fn row(store: &spool::Store, f: &spool::Spool) -> io::Result<Vec<Option<String>>> {
    let q = &store.queue(&f.queue)?.ok_or_else(denied)?.identity;
    Ok(vec![
        Some(f.number.to_string()),
        Some(f.name.clone()),
        Some(f.source.uid.to_string()),
        Some(f.source.profile.clone()),
        f.source.job.map(|j| j.to_string()),
        Some(f.source.session.as_str().into()),
        Some(q.spec()),
        Some(q.object_id.clone()),
        Some(format!("{:?}", f.state)),
        Some(f.content.len().to_string()),
        Some(f.digest.clone()),
    ])
}
fn list_table(rows: Vec<Vec<Option<String>>>) -> Response {
    Response {
        tables: vec![ResultTable {
            columns: [
                "NUMBER",
                "NAME",
                "UID",
                "USER",
                "JOB",
                "SESSION_ID",
                "OUTQ",
                "QUEUE_ID",
                "STATE",
                "BYTES",
                "SHA256",
            ]
            .into_iter()
            .map(String::from)
            .collect(),
            rows,
        }],
        ..Response::status(
            "CPF0000",
            "Authenticated spool subset; no local files imported",
        )
    }
}
fn queue_table(q: &QueueRef, held: bool, count: usize) -> Response {
    inventory::queue_result(vec![inventory::queue_row(q, held, count)])
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) fn fixture() -> (tempfile::TempDir, Manager, Session, Session, PathBuf) {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        let root = tempfile::Builder::new()
            .permissions(std::fs::Permissions::from_mode(0o700))
            .tempdir()
            .unwrap();
        for name in ["QSYS", ".jobs"] {
            std::fs::DirBuilder::new()
                .mode(0o700)
                .create(root.path().join(name))
                .unwrap();
        }
        super::super::filesystem::recover(root.path()).unwrap();
        let peer = super::super::PeerCredentials {
            pid: std::process::id() as i32,
            uid: unsafe { libc::geteuid() },
            gid: unsafe { libc::getegid() },
        };
        let owner = Session::create(root.path(), peer, None).unwrap();
        let other_name = if peer.uid == 65534 { "ROOT" } else { "NOBODY" };
        let (uid, gid) = crate::identity::named_account(other_name).unwrap().unwrap();
        let other = Session::create(
            root.path(),
            super::super::PeerCredentials { uid, gid, ..peer },
            None,
        )
        .unwrap();
        let library = root.path().join("QSYS");
        crate::context::with_context(&owner.context, || {
            object::catalog_object(&library, "*LIB", Some("LIB"), None).unwrap();
            auth::set_object_authorities(
                &library,
                &[("*PUBLIC".into(), L400Authority::Use)].into(),
            )
            .unwrap();
        });
        crate::bootstrap::fixture_commands(
            root.path(),
            &["WRKOUTQ", "WRKSPLF", "DSPOUTQ", "HLDOUTQ", "RLSOUTQ"],
        );
        let queue = library.join("FIXOUTQ");
        std::fs::write(&queue, []).unwrap();
        xattr::set(&queue, "user.l400.objtype", b"*OUTQ").unwrap();
        xattr::set(&queue, object::L400_ID_ATTR, b"synthetic-spool-queue").unwrap();
        let (daemon, _) = crate::identity::named_account("DAEMON").unwrap().unwrap();
        assert_ne!(daemon, peer.uid);
        xattr::set(&queue, object::L400_OWNER_ATTR, b"DAEMON").unwrap();
        xattr::set(
            &queue,
            object::L400_OWNER_UID_ATTR,
            daemon.to_string().as_bytes(),
        )
        .unwrap();
        rights(&queue, &owner, L400Authority::Change);
        let manager = Manager::new(root.path());
        (root, manager, owner, other, queue)
    }
    pub(super) fn rights(queue: &Path, owner: &Session, right: L400Authority) {
        auth::set_object_authorities(
            queue,
            &[
                (owner.context.identity.profile.clone(), right),
                ("*PUBLIC".into(), L400Authority::Use),
            ]
            .into(),
        )
        .unwrap();
    }
    pub(super) fn run(m: &Manager, s: &Session, c: &str, args: &str) -> io::Result<Response> {
        m.execute(s, c, args, &RwLock::new(()), None)
    }
    pub(super) fn admit(m: &Manager, s: &Session) -> Response {
        run(
            m,
            s,
            "L400SPOOL",
            "OUTQ(QSYS/FIXOUTQ) KEY(first) NAME(REPORT) TEXT('private synthetic report')",
        )
        .unwrap()
    }
    #[test]
    fn compiler_listing_revalidates_authority_identity_and_private_read() {
        let (_root, manager, owner, other, queue) = fixture();
        let listing = manager
            .prepare_compilation_listing(&owner, "QSYS/FIXOUTQ")
            .unwrap();
        rights(&queue, &owner, L400Authority::Use);
        assert!(
            manager
                .prepare_compilation_listing(&owner, "QSYS/FIXOUTQ")
                .is_err()
        );
        assert!(listing.admit(&owner, "private compiler source").is_err());
        rights(&queue, &owner, L400Authority::Change);
        xattr::set(&queue, object::L400_ID_ATTR, b"replacement-queue").unwrap();
        assert!(listing.admit(&owner, "private compiler source").is_err());
        xattr::set(&queue, object::L400_ID_ATTR, b"synthetic-spool-queue").unwrap();
        let reference = listing.admit(&owner, "private compiler source").unwrap();
        assert!(reference.contains("SPLF(1)"));
        let read = run(&manager, &owner, "DSPSPLF", "SPLF(1)").unwrap();
        assert_eq!(
            read.tables[0].rows[0][1].as_deref(),
            Some("private compiler source")
        );
        assert_eq!(read.tables[0].rows[0][3].as_deref(), Some("Held"));
        assert!(run(&manager, &other, "DSPSPLF", "SPLF(1)").is_err());
    }
    #[test]
    fn lazy_read_and_strict_admission_preserve_authenticated_origin() {
        for command in [
            "L400SPOOL",
            "WRKSPLF",
            "DSPSPLF",
            "HLDSPOOL",
            "RLSSPOOL",
            "CHGSPLFA",
            "DLTSPLF",
            "WRKOUTQ",
            "DSPOUTQ",
            "HLDOUTQ",
            "RLSOUTQ",
        ] {
            assert!(super::super::messages::Manager::handles(command));
        }
        let (root, m, owner, _, _) = fixture();
        assert!(
            run(&m, &owner, "WRKSPLF", "").unwrap().tables[0]
                .rows
                .is_empty()
        );
        assert!(!root.path().join(".spool").exists());
        let first = admit(&m, &owner);
        assert_eq!(first.tables[0].rows[0][5], Some(owner.job_id.clone()));
        let next = Session::create(root.path(), owner.peer, None).unwrap();
        assert_ne!(owner.job_id, next.job_id);
        assert_eq!(admit(&m, &next).tables[0].rows, first.tables[0].rows);
        run(
            &m,
            &next,
            "DSPSPLF",
            "SPLF(1) OUTQID(synthetic-spool-queue) KEY(first)",
        )
        .unwrap();
        for wrong in [
            "SPLF(1) OUTQID(synthetic-spool-queue) KEY(different)",
            "SPLF(1) OUTQID(other) KEY(first)",
            "SPLF(1) OUTQID(synthetic-spool-queue)",
            "SPLF(1) KEY(first)",
        ] {
            assert!(run(&m, &next, "DSPSPLF", wrong).is_err());
        }
        assert!(
            run(
                &m,
                &owner,
                "L400SPOOL",
                "OUTQ(QSYS/FIXOUTQ) KEY(first) TEXT('changed')"
            )
            .is_err()
        );
        for args in [
            "SPLF(/tmp/report)",
            "SPLF(1) USER(ROOT)",
            "SPLF(1) SPLF(2)",
            "1",
            "SPLF(0)",
        ] {
            assert!(run(&m, &owner, "DSPSPLF", args).is_err(), "{args}");
        }
    }
    #[test]
    fn current_rights_separate_producer_owner_other_and_queue_operator() {
        let (_root, m, owner, other, queue) = fixture();
        admit(&m, &owner);
        assert!(
            run(
                &m,
                &other,
                "L400SPOOL",
                "OUTQ(QSYS/FIXOUTQ) KEY(other) TEXT('other')"
            )
            .is_err()
        );
        assert!(
            run(&m, &other, "WRKSPLF", "").unwrap().tables[0]
                .rows
                .is_empty()
        );
        assert!(run(&m, &other, "DSPSPLF", "SPLF(1)").is_err());
        assert!(run(&m, &owner, "HLDOUTQ", "OUTQ(QSYS/FIXOUTQ)").is_err());
        run(&m, &owner, "HLDSPOOL", "SPLF(1)").unwrap();
        rights(&queue, &owner, L400Authority::Use);
        assert!(run(&m, &owner, "RLSSPOOL", "SPLF(1)").is_err());
        assert_eq!(
            run(&m, &owner, "DSPSPLF", "SPLF(1)").unwrap().tables[0].rows[0][1].as_deref(),
            Some("private synthetic report")
        );
        rights(&queue, &owner, L400Authority::Exclude);
        assert!(run(&m, &owner, "DSPSPLF", "SPLF(1)").is_err());
        assert!(
            run(&m, &owner, "WRKSPLF", "").unwrap().tables[0]
                .rows
                .is_empty()
        );
        rights(&queue, &owner, L400Authority::All);
        run(&m, &owner, "HLDOUTQ", "OUTQ(QSYS/FIXOUTQ)").unwrap();
        assert_eq!(
            run(&m, &owner, "DSPOUTQ", "OUTQ(QSYS/FIXOUTQ)")
                .unwrap()
                .tables[0]
                .rows[0][2]
                .as_deref(),
            Some("YES")
        );
    }
    #[test]
    fn stable_queue_identity_and_peer_binding_are_revalidated_without_repair() {
        let (root, m, mut owner, _, queue) = fixture();
        admit(&m, &owner);
        let snapshot = std::fs::read(root.path().join(".spool/state.json")).unwrap();
        xattr::set(&queue, object::L400_ID_ATTR, b"replaced-queue").unwrap();
        assert!(run(&m, &owner, "DSPSPLF", "SPLF(1)").is_err());
        assert!(
            run(&m, &owner, "WRKSPLF", "").unwrap().tables[0]
                .rows
                .is_empty()
        );
        owner.context.identity.profile = "FORGED".into();
        assert!(run(&m, &owner, "WRKSPLF", "").is_err());
        assert_eq!(
            std::fs::read(root.path().join(".spool/state.json")).unwrap(),
            snapshot
        );
    }
    #[test]
    fn confirmed_cancel_is_durable_and_retry_does_not_resurrect_content() {
        let (root, m, owner, _, queue) = fixture();
        admit(&m, &owner);
        assert!(run(&m, &owner, "DLTSPLF", "SPLF(1)").is_err());
        assert!(run(&m, &owner, "CHGSPLFA", "SPLF(1) STATUS(SAVED)").is_err());
        run(&m, &owner, "DLTSPLF", "SPLF(1) CONFIRM(*YES)").unwrap();
        assert_eq!(
            admit(&m, &owner).tables[0].rows[0][8].as_deref(),
            Some("Cancelled")
        );
        drop(m);
        let reopened = Manager::new(root.path());
        assert!(run(&reopened, &owner, "DSPSPLF", "SPLF(1)").is_err());
        assert!(
            run(&reopened, &owner, "WRKSPLF", "").unwrap().tables[0]
                .rows
                .is_empty()
        );
        crate::storage::write_string_attr(
            &queue,
            crate::storage::L400_OUTQ_DEFAULT_STATUS_ATTR,
            "SAVED",
        )
        .unwrap();
        assert!(
            run(
                &reopened,
                &owner,
                "L400SPOOL",
                "OUTQ(QSYS/FIXOUTQ) KEY(second) TEXT('new')"
            )
            .is_err()
        );
    }
}

#[cfg(test)]
mod report_tests;

#[cfg(test)]
mod language_report_tests;

#[cfg(test)]
mod format_lifecycle_tests;

#[cfg(test)]
mod display_exchange_tests;
#[cfg(test)]
mod routing_tests;
