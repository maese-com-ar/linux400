//! Read-only projection of recorded namespace changes. Never replay actions or
//! expose their attribute values, physical staging paths or object contents.
use super::{AUDIT, Action, MAX_RECOVERY_BYTES, Operation};
use crate::service::{Request, Response, ResultTable, Session};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::CString,
    fs::{self, File, OpenOptions},
    io,
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::fs::{MetadataExt, OpenOptionsExt},
    },
    path::{Component, Path, PathBuf},
};

const MAX_FILES: usize = 4096;
const MAX_TOTAL: u64 = 8 * 1024 * 1024;
const MAX_TARGETS: usize = 8192;
const MAX_PAGE_TARGETS: usize = 128 * 1024;
fn invalid(s: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, s)
}
fn id(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit())
}
fn label(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 32
        && s.bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
}
fn fd_path(f: &File) -> PathBuf {
    PathBuf::from(format!("/proc/self/fd/{}", f.as_raw_fd()))
}
fn path_parts(path: &Path) -> io::Result<Vec<&str>> {
    let mut parts = vec![];
    for part in path.components() {
        let Component::Normal(part) = part else {
            return Err(invalid("Unsafe catalog-history path"));
        };
        let text = part
            .to_str()
            .ok_or_else(|| invalid("Unsupported catalog-history path encoding"))?;
        if text.is_empty() || text.len() > 255 || text.chars().any(char::is_control) {
            return Err(invalid("Unsafe catalog-history path"));
        }
        parts.push(text);
    }
    if parts.is_empty() || parts.len() > 32 {
        return Err(invalid("Unsafe catalog-history path"));
    }
    Ok(parts)
}
fn object(path: &Path) -> io::Result<Option<String>> {
    let parts = path_parts(path)?;
    let parts = &parts[..parts.len().min(2)];
    if parts.iter().any(|p| p.starts_with('.')) {
        return Ok(None);
    }
    for part in parts {
        crate::object::validate_object_name(part)
            .map_err(|_| invalid("Invalid catalog-history target"))?;
    }
    Ok(Some(parts.join("/")))
}
#[derive(Clone, Debug)]
struct Row {
    at: u64,
    id: String,
    uid: u32,
    profile: String,
    job: String,
    command: String,
    actions: usize,
    targets: String,
}
impl Row {
    fn key(&self) -> (u64, &str) {
        (self.at, &self.id)
    }
    fn values(&self) -> Vec<Option<String>> {
        [
            self.at.to_string(),
            self.id.clone(),
            self.uid.to_string(),
            self.profile.clone(),
            self.job.clone(),
            self.command.clone(),
            self.actions.to_string(),
            self.targets.clone(),
        ]
        .into_iter()
        .map(Some)
        .collect()
    }
}
fn project_bytes(bytes: &[u8], filename: &str) -> io::Result<Row> {
    if let Ok(operation) = serde_json::from_slice::<Operation>(bytes) {
        return project(operation, filename);
    }
    let record = super::owned_attributes::historical_text(bytes)?;
    if filename != format!("{}.json", record.id) {
        return Err(invalid("Historical filename/contract mismatch"));
    }
    crate::object::validate_object_name(&record.profile)
        .map_err(|_| invalid("Invalid catalog-history profile"))?;
    let target = object(&record.path)?.unwrap_or_default();
    if target.len() > MAX_TARGETS {
        return Err(invalid("Catalog-history target capacity exceeded"));
    }
    Ok(Row {
        at: record.at,
        id: record.id,
        uid: record.uid,
        profile: record.profile,
        job: record.job,
        command: "CHGOBJD".into(),
        actions: 1,
        targets: target,
    })
}

fn project(operation: Operation, filename: &str) -> io::Result<Row> {
    if operation.version != 1
        || operation.next != operation.actions.len()
        || !id(&operation.id)
        || filename != format!("{}.json", operation.id)
        || !id(&operation.job)
        || !label(&operation.command)
    {
        return Err(invalid("Unsupported or incomplete catalog-history record"));
    }
    crate::object::validate_object_name(&operation.profile)
        .map_err(|_| invalid("Invalid catalog-history profile"))?;
    let mut moved = BTreeMap::new();
    for action in &operation.actions {
        if let Action::Move { from, to, identity } = action {
            let from = object(from)?;
            let to = object(to)?;
            if let Some(target) = to.or(from) {
                moved.insert((identity.device, identity.inode), target);
            }
        }
    }
    let mut targets = BTreeSet::new();
    for action in &operation.actions {
        let candidate = match action {
            Action::Move { to, from, identity } => object(to)?
                .or(object(from)?)
                .or_else(|| moved.get(&(identity.device, identity.inode)).cloned()),
            Action::Attributes {
                path,
                identity,
                values,
                before,
            } => {
                if values
                    .keys()
                    .chain(before.keys())
                    .any(|n| !n.starts_with("user.l400.") || n.len() > 255 || n.contains('\0'))
                {
                    return Err(invalid("Unsupported catalog-history attributes"));
                }
                object(path)?.or_else(|| moved.get(&(identity.device, identity.inode)).cloned())
            }
            Action::RemoveApplicationFile { file } => object(&file.path)?,
            Action::Remove { path, identity }
            | Action::RemoveEmptyLibrary { path, identity, .. } => {
                object(path)?.or_else(|| moved.get(&(identity.device, identity.inode)).cloned())
            }
            Action::SpoolQueueRename {
                path,
                previous,
                next,
                ..
            } => {
                path_parts(path)?;
                for name in [&previous.library, &previous.name, &next.library, &next.name] {
                    crate::object::validate_object_name(name)
                        .map_err(|_| invalid("Invalid catalog-history queue"))?;
                }
                Some(next.spec())
            }
        };
        if let Some(candidate) = candidate {
            targets.insert(candidate);
        }
    }
    let targets = targets.into_iter().collect::<Vec<_>>().join(",");
    if targets.len() > MAX_TARGETS {
        return Err(invalid("Catalog-history record projection exceeds limit"));
    }
    Ok(Row {
        at: operation.recorded_at,
        id: operation.id.to_ascii_lowercase(),
        uid: operation.actor_uid,
        profile: operation.profile,
        job: operation.job,
        command: operation.command,
        actions: operation.actions.len(),
        targets,
    })
}
fn stamp(m: &fs::Metadata) -> (u64, u64, u64, u32, u32, u32, u64, i64, i64, i64, i64) {
    (
        m.dev(),
        m.ino(),
        m.len(),
        m.mode(),
        m.uid(),
        m.gid(),
        m.nlink(),
        m.mtime(),
        m.mtime_nsec(),
        m.ctime(),
        m.ctime_nsec(),
    )
}
fn inventory(dir: &File) -> io::Result<BTreeSet<String>> {
    let mut names = BTreeSet::new();
    for entry in fs::read_dir(fd_path(dir))? {
        let name = entry?
            .file_name()
            .into_string()
            .map_err(|_| invalid("Invalid catalog-history filename"))?;
        if !name.strip_suffix(".json").is_some_and(id)
            || !names.insert(name)
            || names.len() > MAX_FILES
        {
            return Err(invalid(
                "Catalog-history inventory invalid or capacity exceeded",
            ));
        }
    }
    Ok(names)
}
fn rows(root: &Path) -> io::Result<Vec<Row>> {
    let dir = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(root.join(AUDIT))?;
    let meta = dir.metadata()?;
    if meta.uid() != unsafe { libc::geteuid() } || meta.mode() & 0o077 != 0 {
        return Err(invalid("Unsafe catalog-history directory"));
    }
    let names = inventory(&dir)?;
    let mut result = vec![];
    let mut total = 0u64;
    let mut ids = BTreeSet::new();
    for name in &names {
        let encoded = CString::new(name.as_bytes())
            .map_err(|_| invalid("Invalid catalog-history filename"))?;
        let fd = unsafe {
            libc::openat(
                dir.as_raw_fd(),
                encoded.as_ptr(),
                libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC,
            )
        };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let f = unsafe { File::from_raw_fd(fd) };
        let before = f.metadata()?;
        if !before.is_file()
            || before.nlink() != 1
            || before.uid() != unsafe { libc::geteuid() }
            || before.mode() & 0o077 != 0
            || before.len() > MAX_RECOVERY_BYTES
        {
            return Err(invalid("Unsafe or oversized catalog-history record"));
        }
        total = total
            .checked_add(before.len())
            .ok_or_else(|| invalid("Catalog-history byte overflow"))?;
        if total > MAX_TOTAL {
            return Err(invalid("Catalog-history scan byte capacity exceeded"));
        }
        let bytes = crate::persistence::read_bounded(f.try_clone()?, MAX_RECOVERY_BYTES)?;
        let row = project_bytes(&bytes, name)?;
        if !ids.insert(row.id.clone()) {
            return Err(invalid("Duplicate canonical catalog-history identity"));
        }
        let current = fs::symlink_metadata(fd_path(&dir).join(name))?;
        if stamp(&before) != stamp(&f.metadata()?) || stamp(&before) != stamp(&current) {
            return Err(invalid("Catalog-history record changed during query"));
        }
        result.push(row);
    }
    if inventory(&dir)? != names {
        return Err(invalid("Catalog-history inventory changed during query"));
    }
    Ok(result)
}
struct Query {
    all: bool,
    command: Option<String>,
    limit: usize,
    before: Option<(u64, String)>,
}
impl Query {
    fn parse(request: &Request) -> io::Result<Self> {
        crate::cl::validate_arguments(&request.arguments).map_err(io::Error::other)?;
        let fields =
            crate::cl::parse_fields(&request.arguments.join(" ")).map_err(io::Error::other)?;
        if fields
            .keys()
            .any(|k| !["SCOPE", "USER", "CMD", "LIMIT", "BEFORE"].contains(&k.as_str()))
        {
            return Err(invalid("Unsupported catalog-history parameter"));
        }
        if !fields
            .get("SCOPE")
            .map_or("*CATALOG", String::as_str)
            .eq_ignore_ascii_case("*CATALOG")
        {
            return Err(invalid("DSPAUD supports explicit SCOPE(*CATALOG)"));
        }
        let all = match fields
            .get("USER")
            .map_or("*CURRENT", String::as_str)
            .to_ascii_uppercase()
            .as_str()
        {
            "*CURRENT" => false,
            "*ALL" => true,
            _ => return Err(invalid("USER requires *CURRENT or *ALL")),
        };
        let value = fields
            .get("CMD")
            .map_or("*ALL", String::as_str)
            .to_ascii_uppercase();
        let command = if value == "*ALL" {
            None
        } else {
            if !label(&value) {
                return Err(invalid("CMD requires exact command label or *ALL"));
            }
            Some(value)
        };
        let limit = fields.get("LIMIT").map_or(Ok(20), |n| {
            n.parse::<usize>()
                .map_err(|_| invalid("Invalid catalog-history LIMIT"))
        })?;
        if !(1..=64).contains(&limit) {
            return Err(invalid("LIMIT requires1..64"));
        }
        let before = fields
            .get("BEFORE")
            .map(|value| -> io::Result<_> {
                let (at, key) = value
                    .split_once(':')
                    .ok_or_else(|| invalid("BEFORE requires epoch_seconds:operation_id"))?;
                let number = at
                    .parse::<u64>()
                    .map_err(|_| invalid("Invalid BEFORE timestamp"))?;
                if at != number.to_string() || !id(key) {
                    return Err(invalid("Invalid canonical BEFORE cursor"));
                }
                Ok((number, key.to_ascii_lowercase()))
            })
            .transpose()?;
        Ok(Self {
            all,
            command,
            limit,
            before,
        })
    }
    fn select(&self, rows: Vec<Row>, uid: u32) -> io::Result<(Vec<Row>, bool)> {
        let mut selected = rows
            .into_iter()
            .filter(|r| {
                (self.all || r.uid == uid)
                    && self.command.as_ref().is_none_or(|c| c == &r.command)
                    && self
                        .before
                        .as_ref()
                        .is_none_or(|(at, key)| r.key() < (*at, key.as_str()))
            })
            .collect::<Vec<_>>();
        selected.sort_by(|a, b| b.key().cmp(&a.key()));
        let more = selected.len() > self.limit;
        selected.truncate(self.limit);
        if selected.iter().map(|r| r.targets.len()).sum::<usize>() > MAX_PAGE_TARGETS {
            return Err(invalid(
                "Catalog-history page projection exceeds capacity; lower LIMIT",
            ));
        }
        Ok((selected, more))
    }
}
pub(in crate::service) fn command(session: &Session, request: &Request) -> io::Result<Response> {
    let query = Query::parse(request)?;
    crate::service::command_catalog::authorize_compiled(session, "DSPAUD")?;
    if query.all
        && !crate::service::operations::special::permits(
            session,
            crate::service::operations::special::Role::Audit,
        )
        && !crate::auth::check_authority_for_identity(
            &session.context.root.join("QSYS"),
            &session.context.identity,
            crate::auth::L400Authority::All,
        )
        .map_err(io::Error::other)?
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "USER(*ALL) requires current QSYS *ALL or *AUDIT",
        ));
    }
    let (selected, more) = query.select(rows(&session.context.root)?, session.peer.uid)?;
    let next = if more {
        selected.last().map(|r| format!("{}:{}", r.at, r.id))
    } else {
        None
    };
    let tables = vec![
        ResultTable {
            columns: [
                "RECORDED_AT",
                "ID",
                "UID",
                "PROFILE",
                "SESSION",
                "COMMAND",
                "ACTIONS",
                "TARGET_OBJECTS",
            ]
            .map(String::from)
            .into(),
            rows: selected.iter().map(Row::values).collect(),
        },
        ResultTable {
            columns: ["SCOPE", "USER", "LIMIT", "RETURNED", "MORE", "NEXT_BEFORE"]
                .map(String::from)
                .into(),
            rows: vec![vec![
                Some("CATALOG".into()),
                Some(if query.all { "*ALL" } else { "*CURRENT" }.into()),
                Some(query.limit.to_string()),
                Some(selected.len().to_string()),
                Some(more.to_string()),
                next,
            ]],
        },
    ];
    let mut text = format!(
        "Recorded catalog changes\nScope: *CATALOG  User: {}  Limit: {}\n",
        if query.all { "*ALL" } else { "*CURRENT" },
        query.limit
    );
    for row in &selected {
        text.push_str(&format!("\nRecorded: {}  ID: {}\nUID: {}  Profile: {}\nSession: {}\nCommand: {}  Actions: {}\nObjects: {}\n",row.at,row.id,row.uid,row.profile,row.job,row.command,row.actions,row.targets));
    }
    text.push_str(&format!("\nReturned: {}  More: {}\n", selected.len(), more));
    if let Some(cursor) = &tables[1].rows[0][5] {
        text.push_str(&format!("Next query: BEFORE({cursor})\n"));
    }
    Ok(Response {
        tables: if request.structured { tables } else { vec![] },
        ..Response::status("CPF0000", text)
    })
}

#[cfg(test)]
mod tests {
    use super::super::Identity;
    use super::*;
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;

    fn fixture() -> (tempfile::TempDir, Session) {
        let root = tempfile::tempdir().unwrap();
        crate::bootstrap_l400_root(root.path()).unwrap();
        crate::service::private_directory(&root.path().join(".jobs")).unwrap();
        super::super::recover(root.path()).unwrap();
        let session = Session::create(
            root.path(),
            crate::service::PeerCredentials {
                pid: std::process::id() as i32,
                uid: unsafe { libc::geteuid() },
                gid: unsafe { libc::getegid() },
            },
            None,
        )
        .unwrap();
        (root, session)
    }
    fn operation(session: &Session, number: u32, at: u64, uid: u32) -> Operation {
        Operation {
            version: 1,
            id: format!("{number:032x}"),
            actor_uid: uid,
            profile: session.context.identity.profile.clone(),
            job: "abcd0000000000000000000000000000".into(),
            command: "CHGOBJD".into(),
            recorded_at: at,
            next: 1,
            actions: vec![Action::Attributes {
                path: PathBuf::from("QGPL/REMOVED/member/internal"),
                identity: Identity {
                    device: 1,
                    inode: 2,
                },
                values: BTreeMap::from([("user.l400.text".into(), Some(b"SECRET-NEW".to_vec()))]),
                before: BTreeMap::from([("user.l400.text".into(), Some(b"SECRET-OLD".to_vec()))]),
            }],
        }
    }
    fn store(root: &Path, operation: &Operation) -> PathBuf {
        let path = root.join(AUDIT).join(format!("{}.json", operation.id));
        fs::write(&path, serde_json::to_vec(operation).unwrap()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        path
    }
    fn query(session: &Session, args: &str) -> io::Result<Response> {
        command(
            session,
            &Request {
                version: crate::service::PROTOCOL_VERSION,
                command: "DSPAUD".into(),
                arguments: crate::cl::tokenize(args).unwrap(),
                structured: true,
            },
        )
    }
    #[test]
    fn authenticated_uid_projection_cursor_filters_and_deleted_targets_are_readonly() {
        let (root, session) = fixture();
        let uid = session.peer.uid;
        for (number, at, actor) in [
            (1, 10, uid),
            (2, 20, uid),
            (3, 20, uid),
            (4, 30, uid.wrapping_add(1)),
        ] {
            store(root.path(), &operation(&session, number, at, actor));
        }
        let before = fs::read(root.path().join(AUDIT).join(format!("{:032x}.json", 3))).unwrap();
        let first = query(&session, "LIMIT(1)").unwrap();
        assert_eq!(first.tables[0].rows.len(), 1);
        assert_eq!(
            first.tables[0].rows[0][1].as_deref(),
            Some("00000000000000000000000000000003")
        );
        assert_eq!(first.tables[0].rows[0][7].as_deref(), Some("QGPL/REMOVED"));
        assert!(!first.message.contains("SECRET"));
        assert!(!first.message.contains("member"));
        assert_eq!(first.tables[1].rows[0][4].as_deref(), Some("true"));
        let cursor = first.tables[1].rows[0][5].as_deref().unwrap();
        let second = query(
            &session,
            &format!("LIMIT(1) BEFORE({})", cursor.to_uppercase()),
        )
        .unwrap();
        assert_eq!(
            second.tables[0].rows[0][1].as_deref(),
            Some("00000000000000000000000000000002")
        );
        assert_eq!(
            query(&session, "CMD(CRTLIB)").unwrap().tables[0].rows.len(),
            0
        );
        assert_eq!(
            query(&session, "USER(*ALL)").unwrap().tables[0].rows.len(),
            4
        );
        assert_eq!(
            fs::read(root.path().join(AUDIT).join(format!("{:032x}.json", 3))).unwrap(),
            before
        );
    }
    #[test]
    fn staging_trash_and_attributes_only_project_logical_objects() {
        let (_root, session) = fixture();
        let mut op = operation(&session, 1, 1, session.peer.uid);
        let identity = Identity {
            device: 1,
            inode: 2,
        };
        op.actions = vec![
            Action::Attributes {
                path: ".catalog-stage/secret".into(),
                identity: identity.clone(),
                values: BTreeMap::new(),
                before: BTreeMap::new(),
            },
            Action::Move {
                from: ".catalog-stage/secret".into(),
                to: "QGPL/CREATED".into(),
                identity: identity.clone(),
            },
            Action::Move {
                from: "QGPL/DELETED".into(),
                to: ".catalog-stage/trash".into(),
                identity: Identity {
                    device: 1,
                    inode: 3,
                },
            },
            Action::Remove {
                path: ".catalog-stage/trash".into(),
                identity: Identity {
                    device: 1,
                    inode: 3,
                },
            },
        ];
        op.next = op.actions.len();
        let row = project(op, "00000000000000000000000000000001.json").unwrap();
        assert_eq!(row.targets, "QGPL/CREATED,QGPL/DELETED");
    }
    #[test]
    fn malformed_queries_never_start_a_history_read() {
        let (_root, session) = fixture();
        for args in [
            "SCOPE(*ALL)",
            "USER(ROOT)",
            "CMD(*CHG)",
            "LIMIT(0)",
            "LIMIT(65)",
            "BEFORE(01:00000000000000000000000000000000)",
            "BEFORE(1:bad)",
            "EXTRA(1)",
            "LIMIT(1) LIMIT(2)",
        ] {
            assert!(query(&session, args).is_err(), "{args}");
        }
    }
    #[test]
    fn corrupt_incomplete_aliases_and_unsafe_files_return_no_partial_rows_or_repairs() {
        let (root, session) = fixture();
        let op = operation(&session, 1, 1, session.peer.uid);
        let path = store(root.path(), &op);
        let bytes = fs::read(&path).unwrap();
        let bad = root
            .path()
            .join(AUDIT)
            .join("00000000000000000000000000000002.json");
        fs::write(&bad, b"{corrupt").unwrap();
        fs::set_permissions(&bad, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(query(&session, "").is_err());
        assert_eq!(fs::read(&bad).unwrap(), b"{corrupt");
        fs::remove_file(&bad).unwrap();
        let mut partial = operation(&session, 2, 2, session.peer.uid);
        partial.next = 0;
        store(root.path(), &partial);
        assert!(query(&session, "").is_err());
        fs::remove_file(&bad).unwrap();
        fs::hard_link(&path, &bad).unwrap();
        assert!(query(&session, "").is_err());
        fs::remove_file(&bad).unwrap();
        std::os::unix::fs::symlink(&path, &bad).unwrap();
        assert!(query(&session, "").is_err());
        fs::remove_file(&bad).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(query(&session, "").is_err());
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert_eq!(query(&session, "").unwrap().tables[0].rows.len(), 1);
        let mut upper = operation(&session, 10, 1, session.peer.uid);
        store(root.path(), &upper);
        upper.id = upper.id.to_uppercase();
        let upper_path = store(root.path(), &upper);
        assert!(query(&session, "").is_err());
        fs::remove_file(upper_path).unwrap();
    }
    #[test]
    fn bounded_scan_and_nonblocking_special_file_reject_before_partial_results() {
        let (root, session) = fixture();
        let op = operation(&session, 1, 1, session.peer.uid);
        let path = store(root.path(), &op);
        let original = fs::read(&path).unwrap();
        let mut maximum = original.clone();
        maximum.resize(MAX_RECOVERY_BYTES as usize, b' ');
        fs::write(&path, &maximum).unwrap();
        assert_eq!(query(&session, "").unwrap().tables[0].rows.len(), 1);
        fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap()
            .write_all(b" ")
            .unwrap();
        assert!(query(&session, "").is_err());
        assert_eq!(path.metadata().unwrap().len(), MAX_RECOVERY_BYTES + 1);
        fs::write(&path, &maximum).unwrap();
        for n in 2..=9 {
            let mut next = operation(&session, n, 1, session.peer.uid);
            next.actions.clear();
            next.next = 0;
            let target = store(root.path(), &next);
            let mut bytes = fs::read(&target).unwrap();
            bytes.resize(MAX_RECOVERY_BYTES as usize, b' ');
            fs::write(target, bytes).unwrap();
        }
        assert!(query(&session, "LIMIT(1)").is_err()); // scan cap applies before page slicing
        for n in 2..=9 {
            fs::remove_file(root.path().join(AUDIT).join(format!("{n:032x}.json"))).unwrap();
        }
        fs::write(&path, original).unwrap();
        let special = root
            .path()
            .join(AUDIT)
            .join("00000000000000000000000000000002.json");
        let encoded = CString::new(special.as_os_str().as_encoded_bytes()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(encoded.as_ptr(), 0o600) }, 0);
        assert!(query(&session, "").is_err());
        fs::remove_file(&special).unwrap();
        for n in 2..=MAX_FILES + 1 {
            let target = root.path().join(AUDIT).join(format!("{n:032x}.json"));
            File::create(target).unwrap();
        }
        assert!(query(&session, "LIMIT(1)").is_err());
    }
    #[test]
    fn projected_record_and_page_cap_prevent_oversized_response() {
        let (_root, session) = fixture();
        let mut op = operation(&session, 1, 1, session.peer.uid);
        op.actions = (0..500)
            .map(|n| Action::Remove {
                path: format!("LIB{n:07}/OBJ{n:07}").into(),
                identity: Identity {
                    device: 1,
                    inode: n,
                },
            })
            .collect();
        op.next = op.actions.len();
        assert!(project(op, "00000000000000000000000000000001.json").is_err());
        let row = project(
            operation(&session, 1, 1, session.peer.uid),
            "00000000000000000000000000000001.json",
        )
        .unwrap();
        let rows = (0..17)
            .map(|n| Row {
                id: format!("{n:032x}"),
                targets: "A".repeat(MAX_TARGETS),
                ..row.clone()
            })
            .collect::<Vec<_>>();
        let query = Query {
            all: false,
            command: None,
            limit: 17,
            before: None,
        };
        assert!(query.select(rows.clone(), session.peer.uid).is_err());
        assert_eq!(
            Query { limit: 16, ..query }
                .select(rows, session.peer.uid)
                .unwrap()
                .0
                .len(),
            16
        );
    }
    #[test]
    fn fresh_identity_compiled_command_and_all_authority_precede_history_access() {
        let (root, mut session) = fixture();
        let cmd = root.path().join("QSYS/DSPAUD");
        xattr::set(&cmd, "user.l400.cmd.schema", b"0").unwrap();
        assert!(query(&session, "").is_err());
        xattr::set(
            &cmd,
            "user.l400.cmd.schema",
            crate::cmd::COMMAND_METADATA_SCHEMA_VERSION
                .to_string()
                .as_bytes(),
        )
        .unwrap();
        let library = root.path().join("QSYS");
        xattr::set(&library, crate::object::L400_OWNER_ATTR, b"OTHER").unwrap();
        crate::auth::grant_object_authority(
            &library,
            &session.context.identity.profile,
            crate::auth::L400Authority::Use,
        )
        .unwrap();
        crate::auth::grant_object_authority(&library, "*PUBLIC", crate::auth::L400Authority::Use)
            .unwrap();
        assert!(query(&session, "").is_ok());
        assert_eq!(
            query(&session, "USER(*ALL)").unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
        session.context.identity.profile = "FORGED".into();
        assert_eq!(
            query(&session, "").unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
    }
}
