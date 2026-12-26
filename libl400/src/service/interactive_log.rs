//! Bounded authenticated interactive command observations, never effect receipts.
use super::*;
use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::fs::OpenOptionsExt;
use std::sync::Mutex;
mod append;
mod live;
mod pages;
use pages::PageRef;
const MAX_EVENTS: usize = 1024;
const MAX_PAGES: usize = 16;
const MAX_HISTORY_EVENTS: usize = MAX_EVENTS * MAX_PAGES;
const QUERY_ROWS: usize = 128;
const MAX_SESSIONS: usize = 1024;
const MAX_BYTES: u64 = 256 * 1024;
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Event {
    sequence: u64,
    request: u64,
    command: String,
    depth: usize,
    code: Option<String>,
    reference: Option<u64>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct History {
    version: u32,
    device: u64,
    inode: u64,
    session: crate::scheduler::SessionId,
    uid: u32,
    profile: String,
    closure: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pages: Vec<PageRef>,
    events: Vec<Event>,
}
fn label(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 32
        && s.bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
}
fn event_class(event: &Event, resolved: &BTreeSet<u64>) -> &'static str {
    match event.code.as_deref() {
        None if resolved.contains(&event.request) => "*INTENT",
        None => "*PENDING",
        Some("CPF0000") => "*INFO",
        _ => "*ERROR",
    }
}
impl History {
    fn validate(&self, id: &str, device: u64, inode: u64) -> io::Result<append::Pending> {
        if !matches!(self.version, 1 | 2)
            || self.device != device
            || self.inode != inode
            || self.session.as_str() != id
            || self.events.len() > MAX_HISTORY_EVENTS
            || self.pages.len() >= MAX_PAGES
            || (self.version == 1 && !self.pages.is_empty())
        {
            return Err(invalid(
                "Interactive history identity/version/capacity mismatch",
            ));
        }
        crate::object::validate_object_name(&self.profile).map_err(invalid)?;
        let mut pending = append::Pending::new();
        for (index, e) in self.events.iter().enumerate() {
            e.accept(index as u64 + 1, &mut pending)?;
        }
        Ok(pending)
    }
}
struct State {
    recent: append::Recent,
    count: usize,
    poisoned: bool,
}

// A crash can interrupt either writer before its atomic rename. Never parse,
// replay or delete the unpublished bytes. Admit only the two private staging
// formats under the directory lease, keeping inventory strict after startup.
#[derive(PartialEq, Eq)]
struct Unpublished {
    inode: u64,
    changed: (i64, i64),
    size: u64,
}

fn unpublished(entry: &fs::DirEntry, name: &str, device: u64) -> io::Result<Option<Unpublished>> {
    let Some(fields) = name.strip_suffix(".tmp").and_then(|stem| {
        stem.strip_prefix(".l400-")
            .or_else(|| stem.strip_prefix(".history-page-"))
    }) else {
        return Ok(None);
    };
    let (pid, sequence) = fields
        .split_once('-')
        .ok_or_else(|| invalid("Invalid interactive staging name"))?;
    let pid = pid.parse::<i32>().map_err(invalid)?;
    let sequence = sequence.parse::<u64>().map_err(invalid)?;
    let m = entry.metadata()?; // DirEntry::metadata does not follow symlinks.
    if pid <= 0
        || fields != format!("{pid}-{sequence}")
        || !m.is_file()
        || m.dev() != device
        || m.nlink() != 1
        || m.uid() != unsafe { libc::geteuid() }
        || m.mode() & 0o7777 != 0o600
        || m.len() > MAX_BYTES
    {
        return Err(invalid("Unsafe interactive staging entry"));
    }
    Ok(Some(Unpublished {
        inode: m.ino(),
        changed: (m.ctime(), m.ctime_nsec()),
        size: m.len(),
    }))
}

pub(super) struct Manager {
    directory: PathBuf,
    mount_device: u64,
    device: u64,
    inode: u64,
    _lease: File,
    unpublished: BTreeMap<String, Unpublished>,
    live: live::Directory,
    state: Mutex<State>,
}
impl Manager {
    pub(super) fn open(root: &Path) -> io::Result<Arc<Self>> {
        let directory = root.join(".interactive-logs");
        private_directory(&directory)?;
        let metadata = fs::symlink_metadata(&directory)?;
        let lease = lock_catalog_root(&directory)?;
        let mut manager = Self {
            device: crate::persistence::directory_device(&directory, &metadata)?,
            directory,
            mount_device: metadata.dev(),
            inode: metadata.ino(),
            _lease: lease,
            unpublished: BTreeMap::new(),
            live: live::Directory::default(),
            state: Mutex::new(State {
                recent: append::Recent::default(),
                count: 0,
                poisoned: false,
            }),
        };
        let mut count = 0;
        let mut archived = vec![];
        for entry in fs::read_dir(&manager.directory)? {
            let entry = entry?;
            if entry.file_name() == ".runtime.lock" {
                continue;
            }
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| invalid("Invalid interactive history filename"))?;
            if let Some(metadata) = unpublished(&entry, &name, manager.mount_device)? {
                if manager.unpublished.len() >= MAX_SESSIONS
                    || manager.unpublished.insert(name, metadata).is_some()
                {
                    return Err(invalid("Unexpected interactive staging inventory"));
                }
                continue;
            }
            let id = name
                .strip_suffix(".json")
                .ok_or_else(|| invalid("Unexpected interactive history entry"))?;
            if let Some((session, page)) = id.split_once(".page-") {
                crate::scheduler::SessionId::try_from(session.to_string()).map_err(invalid)?;
                let page = page.parse::<usize>().map_err(invalid)?;
                if page >= MAX_PAGES - 1 || id != format!("{session}.page-{page:04}") {
                    return Err(invalid("Invalid interactive history page filename"));
                }
                archived.push((session.to_string(), page));
                if archived.len() > MAX_SESSIONS * (MAX_PAGES - 1) {
                    return Err(invalid("Interactive history page capacity exceeded"));
                }
                continue;
            }
            crate::scheduler::SessionId::try_from(id.to_string()).map_err(invalid)?;
            count += 1;
            if count > MAX_SESSIONS {
                return Err(invalid("Interactive history session capacity exceeded"));
            }
            manager.read(id)?;
        }
        for (id, page) in archived {
            let history = manager.read(&id)?;
            // An interrupted rollover may leave one exact copy of the old full
            // active page. It remains inert until a later manifest references it.
            pages::verify_entry(&manager, &history, page)?;
        }
        manager
            .state
            .lock()
            .map_err(|_| invalid("Interactive history lock unavailable"))?
            .count = count;
        Ok(Arc::new(manager))
    }
    fn healthy(&self, state: &State) -> io::Result<()> {
        let m = fs::symlink_metadata(&self.directory)?;
        if state.poisoned
            || !m.is_dir()
            || m.dev() != self.mount_device
            || m.ino() != self.inode
            || m.uid() != unsafe { libc::geteuid() }
            || m.mode() & 0o077 != 0
        {
            return Err(invalid(
                "Interactive history unavailable/uncertain; explicit restart required",
            ));
        }
        Ok(())
    }
    fn path(&self, id: &str) -> io::Result<PathBuf> {
        crate::scheduler::SessionId::try_from(id.to_string()).map_err(invalid)?;
        Ok(self.directory.join(format!("{id}.json")))
    }
    fn header_bytes(&self, id: &str) -> io::Result<Vec<u8>> {
        let f = fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(self.path(id)?)?;
        let m = f.metadata()?;
        if !m.is_file()
            || m.nlink() != 1
            || m.uid() != unsafe { libc::geteuid() }
            || m.mode() & 0o077 != 0
        {
            return Err(invalid("Unsafe interactive history"));
        }
        crate::persistence::read_bounded(f, MAX_BYTES)
    }
    fn read(&self, id: &str) -> io::Result<History> {
        let mut h: History = serde_json::from_slice(&self.header_bytes(id)?).map_err(invalid)?;
        if h.events.len() > MAX_EVENTS || h.pages.len() >= MAX_PAGES {
            return Err(invalid("Interactive history active page exceeds capacity"));
        }
        let mut events = Vec::new();
        for (index, reference) in h.pages.iter().enumerate() {
            events.extend(pages::read(&self.directory, &h, index, reference)?);
        }
        events.append(&mut h.events);
        h.events = events;
        h.validate(id, self.device, self.inode)?;
        Ok(h)
    }
    fn write(&self, state: &mut State, h: &History) -> io::Result<()> {
        let pending = h.validate(h.session.as_str(), self.device, self.inode)?;
        let mut snapshots = Vec::new();
        let mut header = h.clone();
        header.pages.clear();
        let archived = h.events.len().saturating_sub(1) / MAX_EVENTS;
        for index in 0..archived {
            match pages::publish(&self.directory, h, index) {
                Ok((reference, data)) => {
                    header.pages.push(reference);
                    snapshots.push(data);
                }
                Err(error) => {
                    state.poisoned = true;
                    return Err(error);
                }
            }
        }
        header.version = if archived == 0 { 1 } else { 2 };
        header.events = h.events[archived * MAX_EVENTS..].to_vec();
        self.commit_header(state, header, snapshots, pending)
    }

    fn commit_header(
        &self,
        state: &mut State,
        header: History,
        pages: Vec<Vec<u8>>,
        pending: append::Pending,
    ) -> io::Result<()> {
        let bytes = serde_json::to_vec(&header).map_err(invalid)?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(invalid("Interactive history byte capacity reached"));
        }
        if let Err(e) =
            crate::persistence::atomic_write(&self.path(header.session.as_str())?, &bytes, 0o600)
        {
            state.poisoned = true;
            return Err(e);
        }
        state.recent.keep(append::Active {
            header,
            bytes,
            pages,
            pending,
        });
        Ok(())
    }
    pub(super) fn start(&self, session: &Session) -> io::Result<()> {
        let mut s = self
            .state
            .lock()
            .map_err(|_| invalid("Interactive history lock unavailable"))?;
        self.healthy(&s)?;
        if s.count >= MAX_SESSIONS {
            return Err(invalid(
                "Interactive history session capacity reached; no automatic retention",
            ));
        }
        match fs::symlink_metadata(self.path(&session.job_id)?) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
            Ok(_) => return Err(invalid("Interactive history already exists; no adoption")),
        }
        self.write(
            &mut s,
            &History {
                version: 1,
                device: self.device,
                inode: self.inode,
                session: crate::scheduler::SessionId::try_from(session.job_id.clone())
                    .map_err(invalid)?,
                uid: session.peer.uid,
                profile: session.context.identity.profile.clone(),
                closure: None,
                pages: vec![],
                events: vec![],
            },
        )?;
        s.count += 1;
        Ok(())
    }
    pub(super) fn command_event(
        &self,
        session: &Session,
        command: &str,
        request: Option<u64>,
        response: Option<&Response>,
    ) -> io::Result<u64> {
        let mut s = self
            .state
            .lock()
            .map_err(|_| invalid("Interactive history lock unavailable"))?;
        self.healthy(&s)?;
        let (mut h, working) = match s.recent.take(self, &session.job_id)? {
            Some(active) => (active.header, Some((active.pages, active.pending))),
            None => (self.read(&session.job_id)?, None),
        };
        if h.uid != session.peer.uid
            || h.profile != session.context.identity.profile
            || h.closure.is_some()
        {
            return Err(invalid("Interactive log owner/session changed or closed"));
        }
        let (count, pending) = if let Some((pages, open)) = &working {
            (pages.len() * MAX_EVENTS + h.events.len(), open.len())
        } else {
            (
                h.events.len(),
                h.events.iter().filter(|e| e.code.is_none()).count() * 2 - h.events.len(),
            )
        };
        if count + pending + if response.is_none() { 2 } else { 0 } > MAX_HISTORY_EVENTS {
            return Err(invalid(
                "Interactive history capacity reached; no command dispatched",
            ));
        }
        let sequence = count as u64 + 1;
        let reference = response
            .filter(|r| r.succeeded())
            .filter(|_| matches!(command, "SNDPGMMSG" | "L400SPOOL"))
            .and_then(|r| r.tables.first())
            .and_then(|t| {
                t.columns
                    .iter()
                    .position(|c| c == "NUMBER")
                    .and_then(|i| t.rows.first()?.get(i)?.as_deref()?.parse().ok())
            });
        let event = Event {
            sequence,
            request: request.unwrap_or(sequence),
            command: command.into(),
            depth: session.call_depth,
            code: response.map(|r| r.code.clone()),
            reference,
        };
        if let Some((pages, mut pending)) = working {
            event.accept(sequence, &mut pending)?;
            h.events.push(event);
            self.commit_header(&mut s, h, pages, pending)?;
        } else {
            h.events.push(event);
            self.write(&mut s, &h)?;
        }
        Ok(sequence)
    }
    pub(super) fn finish(&self, session: &Session, clean: bool) -> io::Result<()> {
        let mut s = self
            .state
            .lock()
            .map_err(|_| invalid("Interactive history lock unavailable"))?;
        self.healthy(&s)?;
        let mut h = self.read(&session.job_id)?;
        if h.uid != session.peer.uid
            || h.profile != session.context.identity.profile
            || h.closure.is_some()
        {
            return Err(invalid(
                "Interactive closure does not match owner/open session",
            ));
        }
        h.closure = Some(clean);
        self.write(&mut s, &h)
    }
    // The caller holds state: starts/events/closure cannot change this local view.
    // This is discovery of durable observations, never a process registry.
    fn inventory(&self, session: &Session, from: u64, class: &str) -> io::Result<Response> {
        super::command_catalog::authorize_compiled(session, "L400DSPSESSIONLOG")?;
        let mut ids = BTreeSet::new();
        let mut archived: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        let mut page_count = 0;
        let mut staged = 0;
        for entry in fs::read_dir(&self.directory)? {
            if crate::cancellation::requested() {
                return Err(invalid("Session inventory cancelled before publication"));
            }
            let entry = entry?;
            if entry.file_name() == ".runtime.lock" {
                continue;
            }
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| invalid("Invalid interactive history filename"))?;
            if let Some(metadata) = unpublished(&entry, &name, self.mount_device)? {
                if self.unpublished.get(&name) != Some(&metadata) {
                    return Err(invalid("Interactive staging entry changed after startup"));
                }
                staged += 1;
                continue;
            }
            let id = name
                .strip_suffix(".json")
                .ok_or_else(|| invalid("Unexpected interactive history entry"))?;
            if let Some((owner, page)) = id.split_once(".page-") {
                crate::scheduler::SessionId::try_from(owner.to_string()).map_err(invalid)?;
                let page = page.parse::<usize>().map_err(invalid)?;
                if page >= MAX_PAGES - 1 || id != format!("{owner}.page-{page:04}") {
                    return Err(invalid("Invalid interactive history page filename"));
                }
                page_count += 1;
                if page_count > MAX_SESSIONS * (MAX_PAGES - 1) {
                    return Err(invalid("Interactive history page capacity exceeded"));
                }
                archived.entry(owner.into()).or_default().push(page);
            } else {
                crate::scheduler::SessionId::try_from(id.to_string()).map_err(invalid)?;
                ids.insert(id.to_string());
                if ids.len() > MAX_SESSIONS {
                    return Err(invalid("Interactive history session capacity exceeded"));
                }
            }
        }
        if staged != self.unpublished.len() {
            return Err(invalid(
                "Interactive staging inventory changed after startup",
            ));
        }
        if archived.keys().any(|id| !ids.contains(id)) {
            return Err(invalid("Interactive history page has no owner header"));
        }
        let mut rows = Vec::new();
        let mut visible = 0u64;
        for id in ids {
            if crate::cancellation::requested() {
                return Err(invalid("Session inventory cancelled before publication"));
            }
            let h = self.read(&id)?;
            if let Some(pages) = archived.get(&id) {
                for page in pages {
                    pages::verify_entry(self, &h, *page)?;
                }
            }
            if h.uid != session.peer.uid || h.profile != session.context.identity.profile {
                continue;
            }
            let resolved: BTreeSet<_> = h
                .events
                .iter()
                .filter(|e| e.code.is_some())
                .map(|e| e.request)
                .collect();
            let pending = h
                .events
                .iter()
                .filter(|event| event_class(event, &resolved) == "*PENDING")
                .count();
            let matches = if class == "*ALL" {
                h.events.len()
            } else {
                h.events
                    .iter()
                    .filter(|event| event_class(event, &resolved) == class)
                    .count()
            };
            if class != "*ALL" && matches == 0 {
                continue;
            }
            // FROM is the ordinal among matching own histories in this view,
            // not the ordinal before filtering and not an event sequence.
            visible += 1;
            if visible < from {
                continue;
            }
            rows.push(vec![
                Some(id),
                Some(h.uid.to_string()),
                Some(h.profile),
                Some(
                    match h.closure {
                        None => "OPEN",
                        Some(true) => "CLOSED",
                        Some(false) => "FAILED",
                    }
                    .into(),
                ),
                Some(h.events.len().to_string()),
                Some(pending.to_string()),
                Some(class.into()),
                Some(matches.to_string()),
            ]);
            if rows.len() > QUERY_ROWS {
                break;
            }
        }
        let more = rows.len() > QUERY_ROWS;
        rows.truncate(QUERY_ROWS);
        let returned = rows.len();
        let next = if more {
            format!("; next FROM({})", from + QUERY_ROWS as u64)
        } else {
            String::new()
        };
        // Preserve the current-identity/compiled-definition boundary even after a
        // potentially long read. A rejected view publishes no partial rows.
        super::command_catalog::authorize_compiled(session, "L400DSPSESSIONLOG")?;
        if crate::cancellation::requested() {
            return Err(invalid("Session inventory cancelled before publication"));
        }
        Ok(Response {
            tables: vec![ResultTable {
                columns: [
                    "SESSION", "UID", "PROFILE", "CLOSURE", "EVENTS", "PENDING", "CLASS", "MATCHES",
                ]
                .into_iter()
                .map(str::to_string)
                .collect(),
                rows,
            }],
            ..Response::status(
                "CPF0000",
                format!(
                    "Own durable interactive histories matching CLASS({class}), ordered by SESSION; OPEN does not prove liveness; FROM is a positive row ordinal among matching histories in this fresh view, not a cross-request snapshot; MATCHES counts classified observations, not effect receipts; returned {returned}, page limit {QUERY_ROWS}{next}"
                ),
            )
        })
    }
    pub(super) fn query(&self, session: &Session, raw: &str) -> io::Result<Response> {
        self.query_limited(session, raw, None)
    }
    fn query_limited(
        &self,
        session: &Session,
        raw: &str,
        limit: Option<usize>,
    ) -> io::Result<Response> {
        let page_size = limit.unwrap_or(QUERY_ROWS).clamp(1, QUERY_ROWS);
        let fields = crate::cl::parse_fields(raw).map_err(invalid)?;
        if fields
            .keys()
            .any(|k| !["SESSION", "FROM", "CLASS"].contains(&k.as_str()))
        {
            return Err(invalid("Unsupported session log parameter"));
        }
        let id = fields
            .get("SESSION")
            .filter(|s| s.as_str() != "*CURRENT")
            .map_or(session.job_id.as_str(), String::as_str);
        let from = fields
            .get("FROM")
            .map(|s| s.parse::<u64>().map_err(invalid))
            .transpose()?
            .unwrap_or(1);
        if from == 0 {
            return Err(invalid("FROM requires positive sequence"));
        }
        let class = fields.get("CLASS").map_or("*ALL", String::as_str);
        if !["*ALL", "*INFO", "*ERROR", "*PENDING", "*INTENT"].contains(&class) {
            return Err(invalid("CLASS requires a session result classification"));
        }
        let identity = crate::identity::account_identity(session.peer.uid, session.peer.gid)?;
        if identity.uid != session.context.identity.uid
            || identity.profile != session.context.identity.profile
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Session log identity changed",
            ));
        }
        let s = self
            .state
            .lock()
            .map_err(|_| invalid("Interactive history lock unavailable"))?;
        self.healthy(&s)?;
        if id == "*ALL" {
            let response = self.inventory(session, from, class)?;
            self.healthy(&s)?;
            return Ok(response);
        }
        let h = self.read(id)?;
        if h.uid != identity.uid || h.profile != identity.profile {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Session history belongs to another UID/profile",
            ));
        }
        let resolved: BTreeSet<_> = h
            .events
            .iter()
            .filter(|e| e.code.is_some())
            .map(|e| e.request)
            .collect();
        let mut rows: Vec<_> = h
            .events
            .iter()
            .filter_map(|e| {
                let level = event_class(e, &resolved);
                if e.sequence < from || (class != "*ALL" && class != level) {
                    return None;
                }
                Some(vec![
                    Some(e.sequence.to_string()),
                    Some(e.request.to_string()),
                    Some(e.command.clone()),
                    Some(e.depth.to_string()),
                    e.code.clone(),
                    Some(level.into()),
                    e.reference.map(|n| n.to_string()),
                ])
            })
            .take(page_size + 1)
            .collect();
        let more = rows.len() > page_size;
        rows.truncate(page_size);
        let next = if more {
            rows.last()
                .and_then(|row| row[0].as_deref()?.parse::<u64>().ok())
                .map(|n| format!("; next FROM({})", n + 1))
                .unwrap_or_default()
        } else {
            String::new()
        };
        let returned = rows.len();
        let mut tables = vec![ResultTable {
            columns: [
                "SEQUENCE",
                "REQUEST",
                "COMMAND",
                "DEPTH",
                "CODE",
                "CLASS",
                "REFERENCE",
            ]
            .into_iter()
            .map(str::to_string)
            .collect(),
            rows,
        }];
        if limit.is_some() {
            // Reading the current job log adds two observations to that very
            // log. Give readers an explicit endpoint for a finite review.
            tables.push(ResultTable {
                columns: vec!["SESSION_ID".into(), "THROUGH".into()],
                rows: vec![vec![
                    Some(h.session.as_str().into()),
                    Some(h.events.len().to_string()),
                ]],
            });
        }
        Ok(Response {
            tables,
            ..Response::status(
                "CPF0000",
                format!(
                    "Interactive session {} uid={} profile={} closure={} (OPEN does not prove liveness); command observations without payload; returned {returned}, page limit {page_size}{next}",
                    h.session.as_str(),
                    h.uid,
                    h.profile,
                    match h.closure {
                        None => "OPEN",
                        Some(true) => "CLOSED",
                        Some(false) => "FAILED",
                    }
                ),
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (tempfile::TempDir, Arc<Manager>, Session) {
        let root = tempfile::tempdir().unwrap();
        crate::bootstrap_l400_root(root.path()).unwrap();
        filesystem::recover(root.path()).unwrap();
        private_directory(&root.path().join(".jobs")).unwrap();
        let mut session = Session::create(
            root.path(),
            PeerCredentials {
                pid: std::process::id() as i32,
                uid: unsafe { libc::geteuid() },
                gid: unsafe { libc::getegid() },
            },
            None,
        )
        .unwrap();
        let manager = Manager::open(root.path()).unwrap();
        manager.start(&session).unwrap();
        session.interactive_log = Some(manager.clone());
        (root, manager, session)
    }
    fn request(session: &mut Session, command: &str, raw: &str) -> Response {
        execute_request(
            session,
            Request {
                version: PROTOCOL_VERSION,
                command: command.into(),
                arguments: crate::cl::tokenize(raw).unwrap(),
                structured: true,
            },
            &std::sync::RwLock::new(()),
            None,
        )
    }
    #[test]
    fn interactive_history_triage_uses_same_classification_for_discovery_and_selected_events() {
        let (_root, manager, session) = fixture();
        {
            let mut state = manager.state.lock().unwrap();
            let mut h = manager.read(&session.job_id).unwrap();
            h.closure = Some(true);
            h.events = vec![
                Event {
                    sequence: 1,
                    request: 1,
                    command: "GOOD".into(),
                    depth: 0,
                    code: None,
                    reference: None,
                },
                Event {
                    sequence: 2,
                    request: 1,
                    command: "GOOD".into(),
                    depth: 0,
                    code: Some("CPF0000".into()),
                    reference: None,
                },
                Event {
                    sequence: 3,
                    request: 3,
                    command: "BAD".into(),
                    depth: 0,
                    code: None,
                    reference: None,
                },
                Event {
                    sequence: 4,
                    request: 3,
                    command: "BAD".into(),
                    depth: 0,
                    code: Some("CPF2204".into()),
                    reference: None,
                },
                Event {
                    sequence: 5,
                    request: 5,
                    command: "CALL".into(),
                    depth: 0,
                    code: None,
                    reference: None,
                },
            ];
            manager.write(&mut state, &h).unwrap();
            h.session = crate::scheduler::SessionId::try_from(format!("{:032x}", 1)).unwrap();
            h.uid = session.peer.uid.wrapping_add(1);
            h.profile = "SYNTHETIC".into();
            manager.write(&mut state, &h).unwrap();
            state.count += 1;
        }
        let bytes = fs::read(manager.path(&session.job_id).unwrap()).unwrap();
        for (class, expected) in [
            ("*ALL", 5),
            ("*INFO", 1),
            ("*ERROR", 1),
            ("*PENDING", 1),
            ("*INTENT", 2),
        ] {
            let inventory = manager
                .query(&session, &format!("SESSION(*ALL) CLASS({class})"))
                .unwrap();
            assert_eq!(inventory.tables[0].rows.len(), 1, "{class}");
            let row = &inventory.tables[0].rows[0];
            assert_eq!(row[0].as_deref(), Some(session.job_id.as_str()));
            assert_eq!(row[3].as_deref(), Some("CLOSED"));
            assert_eq!(row[6].as_deref(), Some(class));
            assert_eq!(row[7].as_deref(), Some(expected.to_string().as_str()));
            let selected = manager
                .query(
                    &session,
                    &format!("SESSION({}) CLASS({class})", session.job_id),
                )
                .unwrap();
            assert_eq!(selected.tables[0].rows.len(), expected);
        }
        assert_eq!(
            fs::read(manager.path(&session.job_id).unwrap()).unwrap(),
            bytes
        );
    }
    #[test]
    fn interactive_history_triage_paginates_matching_sessions_not_unfiltered_ordinals() {
        let (_root, manager, session) = fixture();
        {
            let mut state = manager.state.lock().unwrap();
            let mut h = manager.read(&session.job_id).unwrap();
            h.closure = Some(true);
            for number in 1..=260 {
                h.session =
                    crate::scheduler::SessionId::try_from(format!("{number:032x}")).unwrap();
                h.events = vec![
                    Event {
                        sequence: 1,
                        request: 1,
                        command: "CALL".into(),
                        depth: 0,
                        code: None,
                        reference: None,
                    },
                    Event {
                        sequence: 2,
                        request: 1,
                        command: "CALL".into(),
                        depth: 0,
                        code: Some(
                            if number % 2 == 0 {
                                "CPF2204"
                            } else {
                                "CPF0000"
                            }
                            .into(),
                        ),
                        reference: None,
                    },
                ];
                manager.write(&mut state, &h).unwrap();
                state.count += 1;
            }
        }
        let first = manager
            .query(&session, "SESSION(*ALL) CLASS(*ERROR)")
            .unwrap();
        let next = manager
            .query(&session, "SESSION(*ALL) CLASS(*ERROR) FROM(129)")
            .unwrap();
        assert_eq!(first.tables[0].rows.len(), 128);
        assert!(first.message.contains("next FROM(129)"));
        assert_eq!(
            first.tables[0].rows[0][0].as_deref(),
            Some(format!("{:032x}", 2).as_str())
        );
        assert_eq!(next.tables[0].rows.len(), 2);
        assert_eq!(
            next.tables[0].rows[0][0].as_deref(),
            Some(format!("{:032x}", 258).as_str())
        );
        assert_eq!(
            next.tables[0].rows[1][0].as_deref(),
            Some(format!("{:032x}", 260).as_str())
        );
        assert!(!next.message.contains("next FROM("));
        assert!(
            manager
                .query(&session, "SESSION(*ALL) CLASS(*PENDING)")
                .unwrap()
                .tables[0]
                .rows
                .is_empty()
        );
    }
    #[test]
    fn interactive_history_triage_counts_classification_across_archived_page_boundary() {
        let (_root, manager, session) = fixture();
        {
            let mut state = manager.state.lock().unwrap();
            let mut h = manager.read(&session.job_id).unwrap();
            h.events = (1..=MAX_EVENTS as u64)
                .map(|n| Event {
                    sequence: n,
                    request: n,
                    command: "CALL".into(),
                    depth: 0,
                    code: None,
                    reference: None,
                })
                .collect();
            h.events.push(Event {
                sequence: MAX_EVENTS as u64 + 1,
                request: 1,
                command: "CALL".into(),
                depth: 0,
                code: Some("CPF0001".into()),
                reference: None,
            });
            manager.write(&mut state, &h).unwrap();
        }
        for (class, expected) in [("*INTENT", 1), ("*PENDING", MAX_EVENTS - 1), ("*ERROR", 1)] {
            let response = manager
                .query(&session, &format!("SESSION(*ALL) CLASS({class})"))
                .unwrap();
            assert_eq!(response.tables[0].rows.len(), 1);
            assert_eq!(
                response.tables[0].rows[0][7].as_deref(),
                Some(expected.to_string().as_str())
            );
        }
        assert!(
            manager
                .query(&session, "SESSION(*ALL) CLASS(*INFO)")
                .unwrap()
                .tables[0]
                .rows
                .is_empty()
        );
    }
    #[test]
    fn interactive_commands_preserve_owner_nested_order_references_and_closure() {
        if crate::isolated_process_test(
            "service::interactive_log::tests::interactive_commands_preserve_owner_nested_order_references_and_closure",
        ) {
            return;
        }
        let (root, manager, mut session) = fixture();
        let created = request(&mut session, "CRTLIB", "LIB(INTERACT)");
        assert!(created.succeeded(), "{} {}", created.code, created.message);
        let outer = manager.command_event(&session, "CALL", None, None).unwrap();
        session.call_depth = 1;
        let inner = manager
            .command_event(&session, "L400SPOOL", None, None)
            .unwrap();
        let mut response = Response::status("CPF0000", "private payload/key must not be stored");
        response.tables = vec![ResultTable {
            columns: vec!["NUMBER".into()],
            rows: vec![vec![Some("9".into())]],
        }];
        manager
            .command_event(&session, "L400SPOOL", Some(inner), Some(&response))
            .unwrap();
        session.call_depth = 0;
        manager
            .command_event(
                &session,
                "CALL",
                Some(outer),
                Some(&Response::status("CPF0001", "private error")),
            )
            .unwrap();
        let errors = manager.query(&session, "CLASS(*ERROR) FROM(3)").unwrap();
        assert_eq!(errors.tables[0].rows.len(), 1);
        assert_eq!(errors.tables[0].rows[0][4].as_deref(), Some("CPF0001"));
        assert!(
            manager.query(&session, "CLASS(*PENDING)").unwrap().tables[0]
                .rows
                .is_empty()
        );
        let id = session.job_id.clone();
        let log = manager.path(&id).unwrap();
        let bytes = fs::read(&log).unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("private"));
        manager.finish(&session, true).unwrap();
        session.interactive_log = None;
        drop(manager);
        let manager = Manager::open(root.path()).unwrap();
        let current = Session::create(root.path(), session.peer, None).unwrap();
        let history = manager.query(&current, &format!("SESSION({id})")).unwrap();
        assert!(history.message.contains("closure=CLOSED"));
        assert_eq!(history.tables[0].rows.len(), 6);
        assert_eq!(history.tables[0].rows[4][6].as_deref(), Some("9"));
        assert!(manager.start(&session).is_err());
        assert!(manager.query(&current, "SESSION(../escape)").is_err());
    }
    #[test]
    fn history_revalidates_identity_rejects_corruption_and_preserves_unresolved_intents() {
        if crate::isolated_process_test(
            "service::interactive_log::tests::history_revalidates_identity_rejects_corruption_and_preserves_unresolved_intents",
        ) {
            return;
        }
        let (root, manager, session) = fixture();
        manager.command_event(&session, "CALL", None, None).unwrap();
        let current = Session::create(
            root.path(),
            PeerCredentials {
                pid: std::process::id() as i32,
                uid: if session.peer.uid == 65534 { 0 } else { 65534 },
                gid: if session.peer.uid == 65534 { 0 } else { 65534 },
            },
            None,
        )
        .unwrap();
        assert!(
            manager
                .query(&current, &format!("SESSION({})", session.job_id))
                .is_err()
        );
        let path = manager.path(&session.job_id).unwrap();
        let bytes = fs::read(&path).unwrap();
        let other = tempfile::tempdir().unwrap();
        let foreign = Manager::open(other.path()).unwrap();
        fs::copy(&path, foreign.path(&session.job_id).unwrap()).unwrap();
        assert!(foreign.read(&session.job_id).is_err());
        drop(foreign);
        assert!(Manager::open(other.path()).is_err());
        fs::hard_link(&path, root.path().join("hardlink")).unwrap();
        assert!(manager.query(&session, "").is_err());
        fs::remove_file(root.path().join("hardlink")).unwrap();
        let mut value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        value["events"][0]["request"] = 99.into();
        fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
        assert!(manager.query(&session, "").is_err());
        fs::write(&path, &bytes).unwrap();
        assert_eq!(
            manager.query(&session, "CLASS(*PENDING)").unwrap().tables[0]
                .rows
                .len(),
            1
        );
        assert_eq!(bytes, fs::read(&path).unwrap());
        let mut changed = Session::create(root.path(), session.peer, None).unwrap();
        changed.context.identity.profile = "FORGED".into();
        assert!(
            manager
                .query(&changed, &format!("SESSION({})", session.job_id))
                .is_err()
        );
    }
    #[test]
    fn bounded_history_reserves_results_and_retains_every_session_without_rotation() {
        if crate::isolated_process_test(
            "service::interactive_log::tests::bounded_history_reserves_results_and_retains_every_session_without_rotation",
        ) {
            return;
        }
        let (root, manager, session) = fixture();
        let mut h = manager.read(&session.job_id).unwrap();
        for n in 0..(MAX_HISTORY_EVENTS as u64 / 2 - 1) {
            let sequence = n * 2 + 1;
            h.events.push(Event {
                sequence,
                request: sequence,
                command: "CALL".into(),
                depth: 0,
                code: None,
                reference: None,
            });
            h.events.push(Event {
                sequence: sequence + 1,
                request: sequence,
                command: "CALL".into(),
                depth: 0,
                code: Some("CPF0000".into()),
                reference: None,
            });
        }
        manager
            .write(&mut manager.state.lock().unwrap(), &h)
            .unwrap();
        let intent = manager.command_event(&session, "CALL", None, None).unwrap();
        let before = fs::read(manager.path(&session.job_id).unwrap()).unwrap();
        assert!(manager.command_event(&session, "CALL", None, None).is_err());
        assert_eq!(
            before,
            fs::read(manager.path(&session.job_id).unwrap()).unwrap()
        );
        manager
            .command_event(
                &session,
                "CALL",
                Some(intent),
                Some(&Response::status("CPF0000", "")),
            )
            .unwrap();
        for n in 1..MAX_SESSIONS {
            let id = format!("{n:032x}");
            let history = History {
                version: 1,
                device: manager.device,
                inode: manager.inode,
                session: crate::scheduler::SessionId::try_from(id.clone()).unwrap(),
                uid: session.peer.uid,
                profile: session.context.identity.profile.clone(),
                closure: Some(true),
                pages: vec![],
                events: vec![],
            };
            crate::persistence::atomic_write(
                &manager.path(&id).unwrap(),
                &serde_json::to_vec(&history).unwrap(),
                0o600,
            )
            .unwrap();
        }
        drop(session);
        drop(manager);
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
        assert!(manager.start(&session).is_err());
        assert_eq!(manager.state.lock().unwrap().count, MAX_SESSIONS);
    }

    fn completed(h: &mut History, commands: usize) {
        for n in 0..commands as u64 {
            let sequence = n * 2 + 1;
            h.events.push(Event {
                sequence,
                request: sequence,
                command: "L400RCD".into(),
                depth: 0,
                code: None,
                reference: None,
            });
            h.events.push(Event {
                sequence: sequence + 1,
                request: sequence,
                command: "L400RCD".into(),
                depth: 0,
                code: Some("CPF0000".into()),
                reference: None,
            });
        }
    }

    #[test]
    fn append_verifies_active_bytes_and_every_archived_page_and_recovers_from_eviction() {
        if crate::isolated_process_test(
            "service::interactive_log::tests::append_verifies_active_bytes_and_every_archived_page_and_recovers_from_eviction",
        ) {
            return;
        }
        let (root, manager, session) = fixture();
        let mut history = manager.read(&session.job_id).unwrap();
        completed(&mut history, MAX_EVENTS + 1);
        manager
            .write(&mut manager.state.lock().unwrap(), &history)
            .unwrap();
        let path = manager.path(&session.job_id).unwrap();
        let saved = fs::read(&path).unwrap();
        let mut different: History = serde_json::from_slice(&saved).unwrap();
        for event in &mut different.events {
            event.command = "SESSION".into();
        }
        let swapped = serde_json::to_vec(&different).unwrap();
        fs::write(&path, &swapped).unwrap();
        // Even a decodable alternate header cannot replace a live prefix.
        let start = || manager.command_event(&session, "CALL", None, None);
        assert!(manager.read(&session.job_id).is_ok());
        assert!(start().is_err());
        assert!(start().is_err());
        assert_eq!(fs::read(&path).unwrap(), swapped);
        fs::write(&path, &saved).unwrap();
        for index in 0..2 {
            let archive = pages::path(&manager.directory, &session.job_id, index).unwrap();
            let bytes = fs::read(&archive).unwrap();
            let alias = root.path().join("alternate");
            fs::hard_link(&archive, &alias).unwrap();
            assert!(start().is_err());
            fs::remove_file(&alias).unwrap();
            let mut corrupt = bytes.clone();
            corrupt[42] ^= 1;
            fs::write(&archive, corrupt).unwrap();
            assert!(start().is_err());
            assert_eq!(fs::read(&path).unwrap(), saved);
            fs::write(&archive, bytes).unwrap();
        }
        let n = start().unwrap();
        assert_eq!(n as usize, history.events.len() + 1);
        let result = Response::status("CPF0000", "Done");
        assert!(
            manager
                .command_event(&session, "OTHER", Some(n), Some(&result))
                .is_err()
        );
        let m = manager
            .command_event(&session, "CALL", Some(n), Some(&result))
            .unwrap();
        assert_eq!(m, n + 1);
        assert!(
            manager
                .state
                .lock()
                .unwrap()
                .recent
                .remove(&session.job_id)
                .is_some()
        );
        assert_eq!(start().unwrap(), m + 1);
        manager.finish(&session, false).unwrap();
        assert!(
            manager
                .state
                .lock()
                .unwrap()
                .recent
                .remove(&session.job_id)
                .is_none()
        );
        let durable = manager.read(&session.job_id).unwrap();
        assert_eq!(durable.events.len(), m as usize + 1);
        assert_eq!(durable.closure, Some(false));
    }

    #[test]
    fn legacy_rollover_preserves_nested_intents_and_paginates_every_observation() {
        if crate::isolated_process_test(
            "service::interactive_log::tests::legacy_rollover_preserves_nested_intents_and_paginates_every_observation",
        ) {
            return;
        }
        let (root, manager, session) = fixture();
        let mut h = manager.read(&session.job_id).unwrap();
        completed(&mut h, MAX_EVENTS / 2 - 1);
        manager
            .write(&mut manager.state.lock().unwrap(), &h)
            .unwrap();
        let header = manager.path(&session.job_id).unwrap();
        let legacy: serde_json::Value =
            serde_json::from_slice(&fs::read(&header).unwrap()).unwrap();
        assert_eq!(legacy["version"], 1);
        assert!(legacy.get("pages").is_none());
        let outer = manager.command_event(&session, "CALL", None, None).unwrap();
        let inner = manager
            .command_event(&session, "L400RCD", None, None)
            .unwrap();
        manager
            .command_event(
                &session,
                "L400RCD",
                Some(inner),
                Some(&Response::status("CPF0000", "private body")),
            )
            .unwrap();
        manager
            .command_event(
                &session,
                "CALL",
                Some(outer),
                Some(&Response::status("CPF0001", "private error")),
            )
            .unwrap();
        let logical = manager.read(&session.job_id).unwrap();
        assert_eq!(logical.events.len(), MAX_EVENTS + 2);
        assert_eq!(logical.pages.len(), 1);
        let bytes = fs::read(&header).unwrap();
        let disk: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(disk["version"], 2);
        assert_eq!(disk["events"].as_array().unwrap().len(), 2);
        let mut from = 1;
        let mut sequences = vec![];
        loop {
            let response = manager.query(&session, &format!("FROM({from})")).unwrap();
            assert!(response.tables[0].rows.len() <= QUERY_ROWS);
            if response.tables[0].rows.is_empty() {
                break;
            }
            for row in &response.tables[0].rows {
                sequences.push(row[0].as_deref().unwrap().parse::<u64>().unwrap());
            }
            from = sequences.last().unwrap() + 1;
        }
        assert_eq!(sequences, (1..=(MAX_EVENTS + 2) as u64).collect::<Vec<_>>());
        assert_eq!(
            manager.query(&session, "CLASS(*PENDING)").unwrap().tables[0]
                .rows
                .len(),
            0
        );
        assert_eq!(fs::read(&header).unwrap(), bytes);
        assert!(!String::from_utf8(bytes).unwrap().contains("private"));
        let expected = serde_json::to_value(&logical).unwrap();
        let id = session.job_id.clone();
        drop(session);
        drop(manager);
        let reopened = Manager::open(root.path()).unwrap();
        assert_eq!(
            serde_json::to_value(reopened.read(&id).unwrap()).unwrap(),
            expected
        );
    }

    #[test]
    fn interrupted_rollover_is_inert_and_archives_are_never_replaced_or_adopted() {
        if crate::isolated_process_test(
            "service::interactive_log::tests::interrupted_rollover_is_inert_and_archives_are_never_replaced_or_adopted",
        ) {
            return;
        }
        let (root, manager, mut session) = fixture();
        let mut h = manager.read(&session.job_id).unwrap();
        completed(&mut h, MAX_EVENTS / 2);
        manager
            .write(&mut manager.state.lock().unwrap(), &h)
            .unwrap();
        let header = manager.path(&session.job_id).unwrap();
        let committed = fs::read(&header).unwrap();
        // Simulate a crash after immutable-page publication, before the header.
        pages::publish(&manager.directory, &h, 0).unwrap();
        let archive = manager
            .directory
            .join(format!("{}.page-0000.json", session.job_id));
        let archived = fs::read(&archive).unwrap();
        assert_eq!(
            manager.read(&session.job_id).unwrap().events.len(),
            MAX_EVENTS
        );
        let id = session.job_id.clone();
        session.interactive_log = None;
        drop(manager);
        let reopened = Manager::open(root.path()).unwrap();
        assert_eq!(fs::read(&header).unwrap(), committed);
        // Retain the original trusted Session object; never forge/adopt a new
        // connection's identity to resume an old history.
        reopened
            .command_event(&session, "CALL", None, None)
            .unwrap();
        assert_eq!(fs::read(&archive).unwrap(), archived);
        assert_eq!(reopened.read(&id).unwrap().events.len(), MAX_EVENTS + 1);
        let alias = root.path().join("archive-hardlink");
        fs::hard_link(&archive, &alias).unwrap();
        assert!(reopened.read(&id).is_err());
        fs::remove_file(alias).unwrap();
        let mut tampered = archived.clone();
        tampered[0] = b'!';
        fs::write(&archive, &tampered).unwrap();
        assert!(reopened.read(&id).is_err());
        assert!(pages::publish(&reopened.directory, &h, 0).is_err());
        assert_eq!(fs::read(&archive).unwrap(), tampered);
        drop(reopened);
        assert!(Manager::open(root.path()).is_err());
    }
    #[test]
    fn history_failure_before_execution_blocks_effect() {
        if crate::isolated_process_test(
            "service::interactive_log::tests::history_failure_before_execution_blocks_effect",
        ) {
            return;
        }
        let (root, manager, mut session) = fixture();
        let path = manager.path(&session.job_id).unwrap();
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        assert_eq!(
            request(&mut session, "CRTLIB", "LIB(BLOCKED)").code,
            "CPF9898"
        );
        assert!(!root.path().join("BLOCKED").exists());
        assert!(session.interactive_history_failed);
    }
    #[test]
    fn failure_after_native_effect_never_replays_or_continues_session() {
        if crate::isolated_process_test(
            "service::interactive_log::tests::failure_after_native_effect_never_replays_or_continues_session",
        ) {
            return;
        }
        let (root, manager, mut session) = fixture();
        let path = manager.path(&session.job_id).unwrap();
        let program = root.path().join("QGPL/EFFECT");
        fs::copy("/bin/sh", &program).unwrap();
        crate::context::with_context(&session.context, || {
            crate::catalog_object(&program, "*PGM", Some("C"), None).unwrap();
            crate::storage::write_toolchain_manifest(
                &program,
                "c400c",
                env!("CARGO_PKG_VERSION"),
                None,
            )
            .unwrap();
        });
        let effect = root.path().join("synthetic-effect");
        let script = format!(
            "echo effect >> '{}'; mv '{}' '{}.saved'; mkdir '{}'",
            effect.display(),
            path.display(),
            path.display(),
            path.display()
        );
        let raw = format!(
            "PGM(QGPL/EFFECT) PARM('-c' {})",
            crate::cl::quote_value(&script)
        );
        let called = request(&mut session, "CALL", &raw);
        assert_eq!(called.code, "CPF9898", "{}", called.message);
        assert_eq!(fs::read_to_string(&effect).unwrap(), "effect\n");
        fs::remove_dir(&path).unwrap();
        fs::rename(format!("{}.saved", path.display()), &path).unwrap();
        assert_eq!(request(&mut session, "CALL", &raw).code, "CPF9898");
        assert_eq!(fs::read_to_string(&effect).unwrap(), "effect\n");
        session.interactive_log = None;
        drop(manager);
        let manager = Manager::open(root.path()).unwrap();
        assert_eq!(
            manager.query(&session, "CLASS(*PENDING)").unwrap().tables[0]
                .rows
                .len(),
            1
        );
        assert!(
            manager
                .query(&session, "")
                .unwrap()
                .message
                .contains("closure=OPEN")
        );
    }
    #[test]
    fn session_inventory_discovers_own_closure_and_unresolved_observation_without_mutation() {
        let (_root, manager, session) = fixture();
        manager.command_event(&session, "CALL", None, None).unwrap();
        manager.finish(&session, true).unwrap();
        let current = Session::create(&session.context.root, session.peer, None).unwrap();
        manager.start(&current).unwrap();
        let old_bytes = fs::read(manager.path(&session.job_id).unwrap()).unwrap();
        let response = manager.query(&current, "SESSION(*ALL)").unwrap();
        assert_eq!(response.tables[0].rows.len(), 2);
        assert_eq!(
            response.tables[0].columns,
            [
                "SESSION", "UID", "PROFILE", "CLOSURE", "EVENTS", "PENDING", "CLASS", "MATCHES"
            ]
        );
        let old = response.tables[0]
            .rows
            .iter()
            .find(|r| r[0].as_deref() == Some(session.job_id.as_str()))
            .unwrap();
        assert_eq!(old[3].as_deref(), Some("CLOSED"));
        assert_eq!(old[4].as_deref(), Some("1"));
        assert_eq!(old[5].as_deref(), Some("1"));
        assert!(response.message.contains("not prove liveness"));
        assert_eq!(
            fs::read(manager.path(&session.job_id).unwrap()).unwrap(),
            old_bytes
        );
        assert_eq!(
            manager
                .query(
                    &current,
                    &format!("SESSION({}) CLASS(*PENDING)", session.job_id)
                )
                .unwrap()
                .tables[0]
                .rows
                .len(),
            1
        );
    }
    #[test]
    fn session_inventory_is_bounded_and_pages_only_current_owned_ids() {
        let (_root, manager, session) = fixture();
        {
            let mut state = manager.state.lock().unwrap();
            let mut history = manager.read(&session.job_id).unwrap();
            history.closure = Some(true);
            for number in 1..=130 {
                history.session =
                    crate::scheduler::SessionId::try_from(format!("{number:032x}")).unwrap();
                manager.write(&mut state, &history).unwrap();
                state.count += 1;
            }
            history.session =
                crate::scheduler::SessionId::try_from(format!("{:032x}", 131)).unwrap();
            history.uid = session.peer.uid.wrapping_add(1);
            history.profile = "SYNTHETIC".into();
            manager.write(&mut state, &history).unwrap();
            state.count += 1;
        }
        let first = manager.query(&session, "SESSION(*ALL)").unwrap();
        let next = manager.query(&session, "SESSION(*ALL) FROM(129)").unwrap();
        assert_eq!(first.tables[0].rows.len(), 128);
        assert_eq!(next.tables[0].rows.len(), 3);
        assert!(first.message.contains("next FROM(129)"));
        let ids: BTreeSet<_> = first.tables[0]
            .rows
            .iter()
            .chain(&next.tables[0].rows)
            .map(|r| r[0].clone().unwrap())
            .collect();
        assert_eq!(ids.len(), 131);
        assert!(!ids.contains(&format!("{:032x}", 131)));
        assert!(manager.query(&session, "SESSION(*ALL) FROM(0)").is_err());
        assert!(
            manager
                .query(&session, "SESSION(*ALL) CLASS(*INVALID)")
                .is_err()
        );
    }

    #[test]
    fn session_inventory_revalidates_identity_and_compiled_definition_without_repair() {
        let (root, manager, mut session) = fixture();
        let cmd = root.path().join("QSYS/L400DSPSESSIONLOG");
        let before = fs::read(manager.path(&session.job_id).unwrap()).unwrap();
        let version = xattr::get(&cmd, "user.l400.cmd.schema").unwrap().unwrap();
        xattr::set(&cmd, "user.l400.cmd.schema", b"85").unwrap();
        assert!(manager.query(&session, "SESSION(*ALL)").is_err());
        assert_eq!(
            xattr::get(&cmd, "user.l400.cmd.schema").unwrap().as_deref(),
            Some(b"85".as_slice())
        );
        xattr::set(&cmd, "user.l400.cmd.schema", &version).unwrap();
        assert_eq!(
            manager.query(&session, "SESSION(*ALL)").unwrap().tables[0]
                .rows
                .len(),
            1
        );
        session.context.identity.profile = "FORGED".into();
        assert!(manager.query(&session, "SESSION(*ALL)").is_err());
        assert_eq!(
            fs::read(manager.path(&session.job_id).unwrap()).unwrap(),
            before
        );
    }
    #[test]
    fn session_inventory_counts_and_validates_archived_pages_without_resolving_intents() {
        let (root, manager, session) = fixture();
        {
            let mut state = manager.state.lock().unwrap();
            let mut h = manager.read(&session.job_id).unwrap();
            h.events = (1..=MAX_EVENTS as u64 + 1)
                .map(|n| Event {
                    sequence: n,
                    request: n,
                    command: "CALL".into(),
                    depth: 0,
                    code: None,
                    reference: None,
                })
                .collect();
            manager.write(&mut state, &h).unwrap();
        }
        let response = manager.query(&session, "SESSION(*ALL)").unwrap();
        assert_eq!(response.tables[0].rows[0][3].as_deref(), Some("OPEN"));
        assert_eq!(response.tables[0].rows[0][4].as_deref(), Some("1025"));
        assert_eq!(response.tables[0].rows[0][5].as_deref(), Some("1025"));
        let page = root
            .path()
            .join(".interactive-logs")
            .join(format!("{}.page-0000.json", session.job_id));
        let mut bytes = fs::read(&page).unwrap();
        bytes[0] ^= 1;
        fs::write(&page, &bytes).unwrap();
        assert!(manager.query(&session, "SESSION(*ALL)").is_err());
        assert_eq!(fs::read(page).unwrap(), bytes);
    }
    #[test]
    fn restart_keeps_unpublished_bytes_inert_and_detects_later_changes() {
        let (root, manager, mut session) = fixture();
        let header = manager.path(&session.job_id).unwrap();
        let committed = fs::read(&header).unwrap();
        let staging = manager.directory.join(".l400-9-0.tmp");
        let page = manager.directory.join(".history-page-9-15.tmp");
        session.interactive_log = None;
        drop(manager);
        for path in [&staging, &page] {
            fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(path)
                .unwrap();
        }
        fs::write(&page, b"{").unwrap();
        let reopened = Manager::open(root.path()).unwrap();
        let view = reopened.query(&session, "SESSION(*ALL)").unwrap();
        assert_eq!(view.tables[0].rows.len(), 1);
        assert_eq!(fs::read(&header).unwrap(), committed);
        assert!(fs::read(&staging).unwrap().is_empty());
        assert_eq!(fs::read(&page).unwrap(), b"{");
        fs::remove_file(&page).unwrap();
        assert!(reopened.query(&session, "SESSION(*ALL)").is_err());
        drop(reopened);
        let reopened = Manager::open(root.path()).unwrap();
        fs::write(&staging, b"new").unwrap();
        assert!(reopened.query(&session, "SESSION(*ALL)").is_err());
    }

    #[test]
    fn restart_rejects_unsafe_or_noncanonical_staging_files() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let (root, manager, mut session) = fixture();
        let dir = manager.directory.clone();
        session.interactive_log = None;
        drop(manager);
        let external = root.path().join("external");
        let file = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&external)
            .unwrap();
        for name in [
            ".l400-own.tmp",
            ".l400-0-1.tmp",
            ".history-page-01-0.tmp",
            ".l400-1-+2.tmp",
            ".l400-1-18446744073709551616.tmp",
            ".other-1-2.tmp",
        ] {
            let path = dir.join(name);
            fs::rename(&external, &path).unwrap();
            assert!(Manager::open(root.path()).is_err(), "{name}");
            fs::rename(&path, &external).unwrap();
        }
        let path = dir.join(".l400-1-1.tmp");
        symlink(&external, &path).unwrap();
        assert!(Manager::open(root.path()).is_err());
        fs::remove_file(&path).unwrap();
        fs::hard_link(&external, &path).unwrap();
        assert!(Manager::open(root.path()).is_err());
        fs::remove_file(&external).unwrap();
        file.set_permissions(fs::Permissions::from_mode(0o644))
            .unwrap();
        assert!(Manager::open(root.path()).is_err());
        file.set_permissions(fs::Permissions::from_mode(0o600))
            .unwrap();
        file.set_len(MAX_BYTES + 1).unwrap();
        assert!(Manager::open(root.path()).is_err());
        file.set_len(MAX_BYTES).unwrap();
        Manager::open(root.path()).unwrap();
    }

    #[test]
    fn session_inventory_cancellation_and_unexpected_entries_never_publish_partial_view() {
        let (root, manager, session) = fixture();
        let before = fs::read(manager.path(&session.job_id).unwrap()).unwrap();
        let flag = Arc::new(std::sync::atomic::AtomicBool::new(true));
        assert!(
            crate::cancellation::scope(flag, || manager.query(&session, "SESSION(*ALL)")).is_err()
        );
        let extra = root.path().join(".interactive-logs/unexpected");
        fs::write(&extra, b"synthetic unknown fixture").unwrap();
        assert!(manager.query(&session, "SESSION(*ALL)").is_err());
        assert_eq!(fs::read(extra).unwrap(), b"synthetic unknown fixture");
        assert_eq!(
            fs::read(manager.path(&session.job_id).unwrap()).unwrap(),
            before
        );
    }
}
