//! Quiescent message component snapshots. No database/system checkpoint, user
//! remapping, application replay or source-repair side effects.
use super::{Snapshot, decode_snapshot};
use crate::{
    component_backup::{CatalogEntry, ProfileBindings},
    postgres::backup::Identity,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::CString,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{
            ffi::OsStrExt,
            fs::{MetadataExt, OpenOptionsExt},
        },
    },
    path::{Path, PathBuf},
};
use xattr::FileExt;
const MAX_PACKAGE: u64 = 48 * 1024 * 1024;
const MAX_ATTRIBUTES: usize = 1024 * 1024;
const WAIT_BYTES: u64 = 4 * 1024 * 1024;
fn invalid(s: impl ToString) -> io::Error {
    io::Error::other(s.to_string())
}
fn digest(b: &[u8]) -> String {
    Sha256::digest(b)
        .iter()
        .map(|n| format!("{n:02x}"))
        .collect()
}
fn valid_digest(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn platform() -> String {
    format!(
        "{}-{}-{}-{}",
        std::env::consts::OS,
        std::env::consts::ARCH,
        usize::BITS,
        env!("CARGO_PKG_VERSION")
    )
}
fn fd_path(f: &File) -> PathBuf {
    format!("/proc/self/fd/{}", f.as_raw_fd()).into()
}
fn child(parent: &File, name: &str, directory: bool) -> io::Result<File> {
    let name = CString::new(name).map_err(invalid)?;
    let fd = unsafe {
        libc::openat(
            parent.as_raw_fd(),
            name.as_ptr(),
            libc::O_RDONLY
                | libc::O_NOFOLLOW
                | libc::O_NONBLOCK
                | libc::O_CLOEXEC
                | if directory { libc::O_DIRECTORY } else { 0 },
        )
    };
    if fd < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(unsafe { File::from_raw_fd(fd) })
    }
}
fn private_dir(path: &Path) -> io::Result<File> {
    let f = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(path)?;
    let m = f.metadata()?;
    if m.uid() != unsafe { libc::geteuid() }
        || m.gid() != unsafe { libc::getegid() }
        || m.mode() & 0o7777 != 0o700
    {
        return Err(invalid(
            "Private operator-owned mode0700 root/directory required",
        ));
    }
    Ok(f)
}
#[derive(PartialEq, Eq)]
struct Stamp {
    device: u64,
    inode: u64,
    size: u64,
    mode: u32,
    uid: u32,
    gid: u32,
    links: u64,
    modified: (i64, i64),
    changed: (i64, i64),
}
fn stamp(m: &fs::Metadata) -> Stamp {
    Stamp {
        device: m.dev(),
        inode: m.ino(),
        size: m.len(),
        mode: m.mode(),
        uid: m.uid(),
        gid: m.gid(),
        links: m.nlink(),
        modified: (m.mtime(), m.mtime_nsec()),
        changed: (m.ctime(), m.ctime_nsec()),
    }
}
fn binding(f: &File) -> io::Result<(u64, u64)> {
    let m = f.metadata()?;
    Ok((m.dev(), m.ino()))
}
fn same_dir(f: &File, path: &Path) -> io::Result<()> {
    let m = fs::symlink_metadata(path)?;
    let before = f.metadata()?;
    if !m.is_dir()
        || m.dev() != before.dev()
        || m.ino() != before.ino()
        || m.mode() != before.mode()
        || m.uid() != before.uid()
        || m.gid() != before.gid()
    {
        Err(invalid("Component/root directory changed"))
    } else {
        Ok(())
    }
}
fn internal(dir: &File, name: &str, limit: u64) -> io::Result<Vec<u8>> {
    let f = child(dir, name, false)?;
    let m = f.metadata()?;
    if !m.is_file()
        || m.nlink() != 1
        || m.uid() != unsafe { libc::geteuid() }
        || m.gid() != unsafe { libc::getegid() }
        || m.mode() & 0o7777 != 0o600
        || m.len() > limit
        || f.list_xattr()?.next().is_some()
    {
        return Err(invalid(
            "Unsafe/oversized internal message file or unsupported xattrs",
        ));
    }
    let bytes = crate::persistence::read_bounded(f.try_clone()?, limit)?;
    if stamp(&m) != stamp(&f.metadata()?)
        || stamp(&m) != stamp(&fs::symlink_metadata(fd_path(dir).join(name))?)
    {
        return Err(invalid("Message source file changed during read"));
    }
    Ok(bytes)
}
fn inventory(dir: &File) -> io::Result<BTreeSet<String>> {
    let names = fs::read_dir(fd_path(dir))?
        .map(|e| {
            e?.file_name()
                .into_string()
                .map_err(|_| invalid("Unsupported message filename"))
        })
        .collect::<io::Result<BTreeSet<_>>>()?;
    if !names.contains("state.json")
        || !names.contains(".runtime.lock")
        || names
            .iter()
            .any(|n| !["state.json", "waits.json", ".runtime.lock"].contains(&n.as_str()))
    {
        return Err(invalid("Unknown or incomplete message component inventory"));
    }
    Ok(names)
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Package {
    format: u32,
    platform: String,
    identity: Identity,
    profile_bindings: ProfileBindings,
    catalog: Vec<CatalogEntry>,
    source_device: u64,
    source_inode: u64,
    state: String,
    waits: Option<String>,
}
struct Data {
    state: Snapshot,
    waits: Option<crate::service::MessageWaitArchiveInfo>,
    archive_format: u32,
    definition_files: usize,
}
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Summary {
    pub sha256: String,
    pub archive_format: u32,
    pub definition_files: usize,
    pub definition_coverage: String,
    pub schema: u32,
    pub messages: usize,
    pub retired: usize,
    pub retention_decisions: usize,
    pub wait_attempts: usize,
    pub stored_waiting: usize,
}
fn summary(data: &Data, sha256: String) -> Summary {
    Summary {
        sha256,
        archive_format: data.archive_format,
        definition_files: data.definition_files,
        definition_coverage: if data.archive_format == 2 {
            "complete-live"
        } else {
            "legacy-untracked"
        }
        .into(),
        schema: data.state.version,
        messages: data.state.inquiries.len(),
        retired: data.state.retired.len(),
        retention_decisions: data.state.retention.len(),
        wait_attempts: data.waits.as_ref().map_or(0, |w| w.attempts.len()),
        stored_waiting: data.waits.as_ref().map_or(0, |w| {
            w.attempts.iter().filter(|a| a.state == "Waiting").count()
        }),
    }
}
fn data(state: &str, waits: Option<&str>, source: (u64, u64)) -> io::Result<Data> {
    if state.len() as u64 > super::MAX_BYTES
        || waits.is_some_and(|s| s.len() as u64 > WAIT_BYTES)
        || source.1 == 0
    {
        return Err(invalid("Message component byte/anchor capacity exceeded"));
    }
    let state =
        decode_snapshot(state.as_bytes()).map_err(|_| invalid("Invalid message snapshot"))?;
    let waits = waits
        .map(|s| {
            crate::service::inspect_message_wait_archive(s.as_bytes(), source)
                .map_err(|_| invalid("Invalid message wait snapshot"))
        })
        .transpose()?;
    if let Some(w) = &waits {
        for attempt in &w.attempts {
            let queue = state
                .inquiries
                .iter()
                .find(|m| m.number == attempt.message)
                .map(|m| &m.queue_id)
                .or_else(|| {
                    state
                        .retired
                        .iter()
                        .find(|m| m.number == attempt.message)
                        .map(|m| &m.queue_id)
                });
            if queue != Some(&attempt.queue_id) {
                return Err(invalid(
                    "Wait message/queue reference is absent or inconsistent",
                ));
            }
        }
    }
    Ok(Data {
        state,
        waits,
        archive_format: 0,
        definition_files: 0,
    })
}
fn queues(d: &Data) -> BTreeSet<String> {
    d.state
        .inquiries
        .iter()
        .map(|m| m.queue_id.clone())
        .chain(d.state.retired.iter().map(|m| m.queue_id.clone()))
        .chain(d.state.retention.iter().map(|m| m.queue_id.clone()))
        .chain(
            d.waits
                .iter()
                .flat_map(|w| w.attempts.iter().map(|a| a.queue_id.clone())),
        )
        .collect()
}
// Retired receipts intentionally retain no source/arguments/body, so the scope
// is exactly live messages, not all historical MSGF objects in a whole system.
fn definition_ref(source: &super::Source) -> Option<(&str, &str, &[String])> {
    match source {
        super::Source::Inline => None,
        super::Source::Definition {
            file_id,
            message_id,
        } => Some((file_id, message_id, &[])),
        super::Source::DefinitionArguments {
            file_id,
            message_id,
            arguments,
        } => Some((file_id, message_id, arguments)),
    }
}
fn definitions(d: &Data) -> BTreeSet<String> {
    d.state
        .inquiries
        .iter()
        .filter_map(|m| definition_ref(&m.source).map(|(id, _, _)| id.into()))
        .collect()
}
fn validate_definition(c: &CatalogEntry, d: &Data, id: &str) -> io::Result<()> {
    if c.attributes.get("user.l400.objattr").map(Vec::as_slice) != Some(b"MSGF")
        || c.attributes.get("user.l400.size").map(Vec::as_slice) != Some(b"0")
        || c.content.as_deref() != Some(digest(b"").as_str())
    {
        return Err(invalid(
            "Referenced MSGF requires empty carrier and MSGF metadata",
        ));
    }
    let payload = c
        .attributes
        .get("user.l400.message_file")
        .ok_or_else(|| invalid("Referenced MSGF payload absent"))?;
    for message in &d.state.inquiries {
        if let Some((file, code, args)) = definition_ref(&message.source)
            && file == id
        {
            let (kind, body, severity) =
                crate::service::inspect_message_definition_archive(payload, code, args)?;
            if kind != message.kind || body != message.text || severity != message.severity {
                return Err(invalid(
                    "Referenced MSGF definition differs from retained live message",
                ));
            }
        }
    }
    Ok(())
}
fn actor_observations(d: &Data) -> io::Result<(Vec<u32>, BTreeSet<String>)> {
    let mut uids = BTreeSet::new();
    let mut profiles = BTreeSet::new();
    let mut add = |a: &super::Actor| {
        uids.insert(a.uid);
        profiles.insert(a.profile.clone());
    };
    for m in &d.state.inquiries {
        add(&m.sender);
        if let Some(r) = &m.reply {
            add(&r.actor);
        }
        if let Some(a) = &m.acknowledgement {
            add(&a.actor);
        }
    }
    for m in &d.state.retired {
        add(&m.sender);
        if let Some(r) = &m.reply {
            add(&r.actor);
        }
        add(&m.acknowledgement.actor);
        add(&m.removal.actor);
    }
    for m in &d.state.retention {
        add(&m.actor);
    }
    for w in d.waits.iter().flat_map(|w| &w.attempts) {
        uids.insert(w.uid);
        profiles.insert(w.profile.clone());
    }
    if uids.len() > 4096 || profiles.len() > 4096 {
        return Err(invalid("Message identity capacity exceeds4096"));
    }
    Ok((uids.into_iter().collect(), profiles))
}
fn observations(d: &Data, c: &[CatalogEntry]) -> io::Result<(Identity, ProfileBindings)> {
    let (uids, profiles) = actor_observations(d)?;
    let (identity, mut bindings) = crate::component_backup::observed_identity(c, &uids)?;
    for profile in profiles {
        if !bindings.iter().any(|(p, _)| p == &profile) {
            let account = crate::identity::named_account(&profile)?;
            bindings.push((profile, account));
        }
    }
    bindings.sort();
    if bindings.len() > 4096 {
        return Err(invalid("Profile observation capacity exceeded"));
    }
    Ok((identity, bindings))
}
fn attributes(f: &File, total: &mut usize) -> io::Result<BTreeMap<String, Vec<u8>>> {
    let mut attributes = BTreeMap::new();
    for name in f.list_xattr()? {
        let name = name
            .into_string()
            .map_err(|_| invalid("Non-UTF8 catalog xattr"))?;
        let value = f
            .get_xattr(&name)?
            .ok_or_else(|| invalid("Catalog attribute changed"))?;
        *total += name.len() + value.len();
        if name.is_empty()
            || name.len() > 255
            || name.contains('\0')
            || value.len() > 65536
            || *total > MAX_ATTRIBUTES
            || attributes.len() >= 128
        {
            return Err(invalid("Component catalog attributes exceed capacity"));
        }
        attributes.insert(name, value);
    }
    Ok(attributes)
}
fn entry(f: &File, path: String, kind: &str, total: &mut usize) -> io::Result<CatalogEntry> {
    let directory = kind == "*LIB";
    let m = f.metadata()?;
    if m.is_dir() != directory || (!directory && (!m.is_file() || m.nlink() != 1)) {
        return Err(invalid("Unsafe referenced catalog object"));
    }
    let attrs = attributes(f, total)?;
    if attrs.get("user.l400.objtype").map(Vec::as_slice) != Some(kind.as_bytes()) {
        return Err(invalid("Referenced catalog type changed"));
    }
    let content = if directory {
        None
    } else {
        Some(digest(&crate::persistence::read_bounded(
            f.try_clone()?,
            65536,
        )?))
    };
    if stamp(&m) != stamp(&f.metadata()?) {
        return Err(invalid("Catalog entry changed during capture"));
    }
    Ok(CatalogEntry {
        path,
        directory,
        uid: m.uid(),
        gid: m.gid(),
        mode: m.mode() & 0o7777,
        attributes: attrs,
        content,
    })
}
fn authority(root: &Path, paths: &[String]) -> io::Result<()> {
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
        for path in paths {
            if !crate::auth::check_authority_for_identity(
                &root.join(path),
                &context.identity,
                crate::auth::L400Authority::All,
            )
            .map_err(invalid)?
            {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "Current *ALL required for QSYS and every referenced MSGQ/MSGF/library",
                ));
            }
        }
        Ok(())
    })
}
fn catalog(
    root: &Path,
    d: &Data,
    include_definitions: bool,
    missing: &BTreeMap<String, String>,
) -> io::Result<Vec<CatalogEntry>> {
    let root_fd = private_dir(root)?;
    let needed = queues(d);
    let required_definitions = if include_definitions {
        definitions(d)
    } else {
        BTreeSet::new()
    };
    if needed.len() + required_definitions.len() > 4096
        || !needed.is_disjoint(&required_definitions)
    {
        return Err(invalid("Message queue reference capacity exceeded"));
    }
    let mut found = BTreeMap::<String, (String, File)>::new();
    let mut found_definitions = BTreeMap::<String, (String, File)>::new();
    let mut libraries = BTreeMap::new();
    let mut objects = 0;
    for dir in fs::read_dir(fd_path(&root_fd))? {
        let dir = dir?;
        let name = dir
            .file_name()
            .into_string()
            .map_err(|_| invalid("Non-UTF8 root entry"))?;
        if name.starts_with('.') || crate::object::validate_object_name(&name).is_err() {
            continue;
        }
        if dir.file_type()?.is_symlink() {
            return Err(invalid("Symbolic catalog library is unsupported"));
        }
        if !dir.file_type()?.is_dir() {
            continue;
        }
        if libraries.len() >= 128 {
            return Err(invalid("Namespace library scan exceeds128"));
        }
        let library = child(&root_fd, &name, true)?;
        if library.get_xattr("user.l400.objtype")?.as_deref() != Some(b"*LIB") {
            return Err(invalid("Unexpected catalog library type"));
        }
        if !missing.is_empty()
            && let Some(id) = library.get_xattr(crate::object::L400_ID_ATTR)?
            && std::str::from_utf8(&id).is_ok_and(|id| missing.contains_key(id))
        {
            return Err(invalid(
                "Missing catalog identity exists in another library",
            ));
        }
        for leaf in fs::read_dir(fd_path(&library))? {
            let leaf = leaf?;
            let object = leaf
                .file_name()
                .into_string()
                .map_err(|_| invalid("Non-UTF8 object entry"))?;
            if object.starts_with('.') || crate::object::validate_object_name(&object).is_err() {
                continue;
            }
            objects += 1;
            if objects > 16384 {
                return Err(invalid("Namespace object scan exceeds16384"));
            }
            let f = child(&library, &object, false)?;
            if !missing.is_empty()
                && let Some(id) = f.get_xattr(crate::object::L400_ID_ATTR)?
                && std::str::from_utf8(&id).is_ok_and(|id| missing.contains_key(id))
            {
                return Err(invalid(
                    "Missing message catalog identity already exists elsewhere, including another object type",
                ));
            }
            let kind = f.get_xattr("user.l400.objtype")?;
            if kind.as_deref() != Some(b"*MSGQ")
                && !(include_definitions && kind.as_deref() == Some(b"*MSGF"))
            {
                continue;
            }
            let id = String::from_utf8(
                f.get_xattr(crate::object::L400_ID_ATTR)?
                    .ok_or_else(|| invalid("MSGQ identity absent"))?,
            )
            .map_err(invalid)?;
            if kind.as_deref() == Some(b"*MSGQ") {
                if needed.contains(&id)
                    && found.insert(id, (format!("{name}/{object}"), f)).is_some()
                {
                    return Err(invalid("Ambiguous duplicate referenced MSGQ identity"));
                }
            } else if required_definitions.contains(&id) {
                crate::service::inspect_message_file_catalog(
                    root,
                    &root.join(&name).join(&object),
                )?;
                if found_definitions
                    .insert(id, (format!("{name}/{object}"), f))
                    .is_some()
                {
                    return Err(invalid("Ambiguous duplicate referenced MSGF identity"));
                }
            }
        }
        libraries.insert(name, library);
    }
    if missing.iter().any(|(id, path)| {
        (path.contains('/') && !needed.contains(id) && !required_definitions.contains(id))
            || found.contains_key(id)
            || found_definitions.contains_key(id)
    }) {
        return Err(invalid(
            "Missing MSGQ/MSGF identity exists elsewhere or is not referenced; no adoption",
        ));
    }
    if found.len() + missing.keys().filter(|id| needed.contains(*id)).count() != needed.len()
        || found_definitions.len()
            + missing
                .keys()
                .filter(|id| required_definitions.contains(*id))
                .count()
            != required_definitions.len()
    {
        return Err(invalid(
            "Referenced MSGQ or live MSGF catalog identity is absent",
        ));
    }
    let mut paths = BTreeMap::from([("QSYS".to_string(), "*LIB")]);
    for (path, _) in found.values() {
        paths.insert(path.split('/').next().unwrap().into(), "*LIB");
        paths.insert(path.clone(), "*MSGQ");
    }
    for (path, _) in found_definitions.values() {
        paths.insert(path.split('/').next().unwrap().into(), "*LIB");
        paths.insert(path.clone(), "*MSGF");
    }
    let missing_libraries = missing
        .values()
        .filter(|p| !p.contains('/'))
        .map(String::as_str)
        .collect::<BTreeSet<_>>();
    for path in missing.values() {
        let library = path.split('/').next().unwrap();
        if !missing_libraries.contains(library) {
            paths.insert(library.into(), "*LIB");
        }
    }
    let mut total = 0;
    let mut result = vec![];
    for (path, kind) in paths {
        let f = if kind == "*LIB" {
            libraries
                .get(&path)
                .ok_or_else(|| invalid("Referenced library absent"))?
        } else if kind == "*MSGF" {
            &found_definitions
                .values()
                .find(|(p, _)| p == &path)
                .unwrap()
                .1
        } else {
            &found.values().find(|(p, _)| p == &path).unwrap().1
        };
        result.push(entry(f, path, kind, &mut total)?);
    }
    authority(
        root,
        &result.iter().map(|c| c.path.clone()).collect::<Vec<_>>(),
    )?;
    Ok(result)
}
fn validate_package(p: &Package) -> io::Result<Data> {
    if !matches!(p.format, 1 | 2) || p.platform != platform() {
        return Err(invalid("Unsupported message component format/platform"));
    }
    let mut d = data(
        &p.state,
        p.waits.as_deref(),
        (p.source_device, p.source_inode),
    )?;
    let needed = queues(&d);
    let required_definitions = if p.format == 2 {
        definitions(&d)
    } else {
        BTreeSet::new()
    };
    if needed.len() + required_definitions.len() > 4096
        || !needed.is_disjoint(&required_definitions)
        || p.catalog.len() > 4096 + 128
        || p.profile_bindings.len() > 4096
    {
        return Err(invalid(
            "Package reference/catalog/profile capacity exceeded",
        ));
    }
    let mut objects = BTreeSet::new();
    let mut files = BTreeSet::new();
    let mut libs = BTreeSet::new();
    let mut names = BTreeSet::new();
    let mut required = BTreeSet::from(["QSYS".to_string()]);
    let mut total = 0;
    for c in &p.catalog {
        if !names.insert(c.path.clone()) || c.mode & !0o7777 != 0 || c.attributes.len() > 128 {
            return Err(invalid("Invalid/duplicate message catalog inventory"));
        }
        let parts = c.path.split('/').collect::<Vec<_>>();
        if parts.len() != if c.directory { 1 } else { 2 }
            || parts
                .iter()
                .any(|n| crate::object::validate_object_name(n).is_err())
        {
            return Err(invalid("Unsafe catalog path"));
        }
        for (k, v) in &c.attributes {
            total += k.len() + v.len();
            if k.is_empty()
                || k.len() > 255
                || k.contains('\0')
                || v.len() > 65536
                || total > MAX_ATTRIBUTES
            {
                return Err(invalid("Invalid catalog attribute capacity"));
            }
        }
        if c.directory {
            if c.attributes.get("user.l400.objtype").map(Vec::as_slice) != Some(b"*LIB")
                || c.content.is_some()
            {
                return Err(invalid("Invalid library observation"));
            }
            libs.insert(c.path.clone());
        } else {
            let id = String::from_utf8(
                c.attributes
                    .get(crate::object::L400_ID_ATTR)
                    .ok_or_else(|| invalid("Queue identity absent"))?
                    .clone(),
            )
            .map_err(invalid)?;
            match c.attributes.get("user.l400.objtype").map(Vec::as_slice) {
                Some(b"*MSGQ")
                    if needed.contains(&id)
                        && objects.insert(id.clone())
                        && c.content.as_deref().is_some_and(valid_digest) => {}
                Some(b"*MSGF")
                    if p.format == 2
                        && required_definitions.contains(&id)
                        && files.insert(id.clone()) =>
                {
                    validate_definition(c, &d, &id)?
                }
                _ => return Err(invalid("MSGQ/MSGF type, identity or content proof differs")),
            }
            required.insert(parts[0].into());
        }
    }
    if objects != needed || files != required_definitions || libs != required || libs.len() > 128 {
        return Err(invalid("Incomplete referenced message catalog"));
    }
    let (identity, profiles) = observations(&d, &p.catalog)?;
    if identity != p.identity || profiles != p.profile_bindings {
        return Err(invalid(
            "Current boot/namespace/NSS identity domain differs; no remapping",
        ));
    }
    d.archive_format = p.format;
    d.definition_files = files.len();
    Ok(d)
}
fn read_package(input: &Path, expected: &str) -> io::Result<(Package, Data, Summary)> {
    if !valid_digest(expected) {
        return Err(invalid("Exact reviewed lowercase SHA256 required"));
    }
    let parent = input
        .parent()
        .ok_or_else(|| invalid("Input parent required"))?;
    let dir = private_dir(parent)?;
    let bytes = internal(
        &dir,
        input
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| invalid("UTF8 input name required"))?,
        MAX_PACKAGE,
    )?;
    if digest(&bytes) != expected {
        return Err(invalid("Message package digest mismatch"));
    }
    let p: Package = serde_json::from_slice(&bytes).map_err(invalid)?;
    let d = validate_package(&p)?;
    let result = summary(&d, expected.into());
    Ok((p, d, result))
}
fn publish(parent: &File, source: &Path, name: &std::ffi::OsStr) -> io::Result<()> {
    let source = CString::new(source.as_os_str().as_bytes()).map_err(invalid)?;
    let name = CString::new(name.as_bytes()).map_err(invalid)?;
    if unsafe {
        crate::util::renameat2(
            libc::AT_FDCWD,
            source.as_ptr(),
            parent.as_raw_fd(),
            name.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    } != 0
    {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}
/// Captures data without opening/migrating the live message/wait stores.
pub fn capture(root: &Path, output: &Path) -> io::Result<Summary> {
    let root_dir = private_dir(root)?;
    authority(root, &["QSYS".into()])?;
    let _root_lease = crate::service::lock_catalog_root(root)?;
    crate::service::require_component_catalog_ready(root)?;
    same_dir(&root_dir, root)?;
    let path = root.join(".messages");
    let dir = private_dir(&path)?;
    let existing_lock = child(&dir, ".runtime.lock", false)?;
    let lock_metadata = existing_lock.metadata()?;
    if !lock_metadata.is_file()
        || lock_metadata.nlink() != 1
        || lock_metadata.uid() != unsafe { libc::geteuid() }
        || lock_metadata.mode() & 0o077 != 0
    {
        return Err(invalid("Existing safe message component lock required"));
    }
    let _component_lease = crate::service::lock_catalog_root(&path)?;
    same_dir(&dir, &path)?;
    if dir.list_xattr()?.next().is_some() {
        return Err(invalid("Internal message directory xattrs unsupported"));
    }
    let names = inventory(&dir)?;
    let state =
        String::from_utf8(internal(&dir, "state.json", super::MAX_BYTES)?).map_err(invalid)?;
    let waits = if names.contains("waits.json") {
        Some(String::from_utf8(internal(&dir, "waits.json", WAIT_BYTES)?).map_err(invalid)?)
    } else {
        None
    };
    let source = binding(&dir)?;
    let d = data(&state, waits.as_deref(), source)?;
    let c = catalog(root, &d, true, &BTreeMap::new())?;
    let (identity, profiles) = observations(&d, &c)?;
    let p = Package {
        format: 2,
        platform: platform(),
        identity,
        profile_bindings: profiles,
        catalog: c,
        source_device: source.0,
        source_inode: source.1,
        state,
        waits,
    };
    let verified_data = validate_package(&p)?;
    let bytes = serde_json::to_vec(&p).map_err(invalid)?;
    if bytes.len() as u64 > MAX_PACKAGE {
        return Err(invalid("Message package exceeds48MiB"));
    }
    let parent = output
        .parent()
        .ok_or_else(|| invalid("Backup parent required"))?;
    let parent_dir = private_dir(parent)?;
    if binding(&parent_dir)? == source {
        return Err(invalid("Backup output cannot be inside message component"));
    }
    let mut stage = tempfile::NamedTempFile::new_in(parent)?;
    stage.write_all(&bytes)?;
    stage.as_file().sync_all()?;
    same_dir(&root_dir, root)?;
    same_dir(&dir, &path)?;
    if inventory(&dir)? != names
        || internal(&dir, "state.json", super::MAX_BYTES)? != p.state.as_bytes()
        || p.waits
            .as_deref()
            .map(|_| internal(&dir, "waits.json", WAIT_BYTES))
            .transpose()?
            .as_deref()
            != p.waits.as_deref().map(str::as_bytes)
        || catalog(root, &d, p.format == 2, &BTreeMap::new())? != p.catalog
    {
        return Err(invalid("Message source/catalog changed before publication"));
    }
    validate_package(&p)?;
    crate::service::require_component_catalog_ready(root)?;
    publish(
        &parent_dir,
        stage.path(),
        output
            .file_name()
            .ok_or_else(|| invalid("Output filename required"))?,
    )?;
    parent_dir.sync_all().map_err(|e| {
        invalid(format!(
            "Backup published; parent sync uncertain, inspect output: {e}"
        ))
    })?;
    Ok(summary(&verified_data, digest(&bytes)))
}
pub fn verify(input: &Path, expected: &str) -> io::Result<Summary> {
    read_package(input, expected).map(|(_, _, result)| result)
}
/// Fresh restore alone rebinds the physical wait-registry anchor. Normal opens
/// retain strict binding and their existing interrupted-wait recovery behavior.
pub fn restore(root: &Path, input: &Path, expected: &str) -> io::Result<Summary> {
    restore_inner(root, input, expected, false, false, false)
}
/// Explicit format2 recovery of absent private referenced MSGFs plus messages.
/// Existing matching objects remain; queues/libraries must be restored first.
pub fn restore_with_definitions(root: &Path, input: &Path, expected: &str) -> io::Result<Summary> {
    restore_inner(root, input, expected, true, false, false)
}
/// Explicit format2 recovery of missing referenced MSGQ and/or MSGF carriers.
/// Libraries must already match. A digest cannot reconstruct nonempty bytes.
pub fn restore_with_catalog(
    root: &Path,
    input: &Path,
    expected: &str,
    restore_msgf: bool,
    restore_msgq: bool,
) -> io::Result<Summary> {
    restore_inner(root, input, expected, restore_msgf, restore_msgq, false)
}
/// Restore missing referenced private library shells, never QSYS or uncaptured objects.
/// MSGQ and MSGF contents still require their corresponding explicit options.
pub fn restore_with_libraries(
    root: &Path,
    input: &Path,
    expected: &str,
    restore_msgf: bool,
    restore_msgq: bool,
) -> io::Result<Summary> {
    restore_inner(root, input, expected, restore_msgf, restore_msgq, true)
}
fn restore_inner(
    root: &Path,
    input: &Path,
    expected: &str,
    restore_msgf: bool,
    restore_msgq: bool,
    restore_libraries: bool,
) -> io::Result<Summary> {
    let (p, d, result) = read_package(input, expected)?;
    if (restore_msgf || restore_msgq || restore_libraries) && p.format != 2 {
        return Err(invalid(
            "Catalog recovery requires format2; legacy definitions were not captured",
        ));
    }
    let root_dir = private_dir(root)?;
    authority(root, &["QSYS".into()])?;
    let _root_lease = crate::service::lock_catalog_root(root)?;
    crate::service::require_component_catalog_ready(root)?;
    same_dir(&root_dir, root)?;
    let target = root.join(".messages");
    match fs::symlink_metadata(&target) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        _ => {
            return Err(invalid(
                "Restore requires absent .messages; never overwrite/adopt history",
            ));
        }
    }
    let mut missing = BTreeMap::new();
    if restore_libraries {
        for entry in p
            .catalog
            .iter()
            .filter(|entry| entry.directory && entry.path != "QSYS")
        {
            match child(&root_dir, &entry.path, true) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    let id = String::from_utf8(
                        entry
                            .attributes
                            .get(crate::object::L400_ID_ATTR)
                            .ok_or_else(|| invalid("Missing library identity was not captured"))?
                            .clone(),
                    )
                    .map_err(invalid)?;
                    if missing.insert(id, entry.path.clone()).is_some() {
                        return Err(invalid("Ambiguous missing catalog identities"));
                    }
                }
                Ok(_) => {}
                Err(e) => return Err(e),
            }
        }
    }
    let missing_libraries = missing.values().cloned().collect::<BTreeSet<_>>();
    if restore_msgf || restore_msgq || restore_libraries {
        for entry in p.catalog.iter().filter(|entry| !entry.directory) {
            let kind = entry.attributes.get("user.l400.objtype").map(Vec::as_slice);
            let selected = (restore_msgf && kind == Some(b"*MSGF"))
                || (restore_msgq && kind == Some(b"*MSGQ"));
            let (library, name) = entry
                .path
                .split_once('/')
                .ok_or_else(|| invalid("Missing message catalog library"))?;
            if missing_libraries.contains(library) && !selected {
                return Err(invalid(
                    "Missing library contents require explicit MSGQ/MSGF recovery options",
                ));
            }
            if !selected {
                continue;
            }
            let absent = if missing_libraries.contains(library) {
                true
            } else {
                let parent = child(&root_dir, library, true)?;
                match child(&parent, name, false) {
                    Err(e) if e.kind() == io::ErrorKind::NotFound => true,
                    Ok(_) => false,
                    Err(e) => return Err(e),
                }
            };
            if absent {
                if kind == Some(b"*MSGQ")
                    && (entry.content.as_deref() != Some(digest(b"").as_str())
                        || entry.attributes.get("user.l400.size").map(Vec::as_slice) != Some(b"0"))
                {
                    return Err(invalid(
                        "Missing MSGQ requires a proven empty carrier; package contains no carrier bytes",
                    ));
                }
                let id = String::from_utf8(entry.attributes[crate::object::L400_ID_ATTR].clone())
                    .map_err(invalid)?;
                if missing.insert(id, entry.path.clone()).is_some() {
                    return Err(invalid("Ambiguous missing catalog identities"));
                }
            }
        }
    }
    let paths = missing.values().collect::<BTreeSet<_>>();
    let expected_catalog = p
        .catalog
        .iter()
        .filter(|entry| !paths.contains(&entry.path))
        .collect::<Vec<_>>();
    let check_catalog = || {
        same_dir(&root_dir, root)?;
        match fs::symlink_metadata(&target) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Ok(_) => return Err(invalid("Message component appeared; no overwrite")),
            Err(e) => return Err(e),
        }
        let current = catalog(root, &d, p.format == 2, &missing)?;
        if !current.iter().eq(expected_catalog.iter().copied()) {
            return Err(invalid(
                "Restore requires identical libraries and existing MSGQ/MSGF catalog",
            ));
        }
        validate_package(&p)?;
        crate::service::require_component_catalog_ready(root)
    };
    check_catalog()?;
    let stage = tempfile::Builder::new()
        .prefix(".messages-restore-")
        .tempdir_in(root)?;
    let stage_dir = private_dir(stage.path())?;
    let _lease = crate::service::lock_catalog_root(stage.path())?;
    let target_binding = binding(&stage_dir)?;
    let wait_bytes = p
        .waits
        .as_deref()
        .map(|b| {
            crate::service::rebind_message_wait_archive(
                b.as_bytes(),
                (p.source_device, p.source_inode),
                target_binding,
            )
        })
        .transpose()?;
    for (name, bytes) in [
        ("state.json", Some(p.state.as_bytes())),
        ("waits.json", wait_bytes.as_deref()),
    ] {
        if let Some(bytes) = bytes {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
                .open(stage.path().join(name))?;
            file.write_all(bytes)?;
            file.sync_all()?;
        }
    }
    if internal(&stage_dir, "state.json", super::MAX_BYTES)? != p.state.as_bytes() {
        return Err(invalid("Staged message bytes differ"));
    }
    if let Some(bytes) = &wait_bytes {
        let observed = crate::service::inspect_message_wait_archive(bytes, target_binding)?;
        if d.waits.as_ref() != Some(&observed) {
            return Err(invalid("Wait rebind changed historical attempts/counter"));
        }
    }
    stage_dir.sync_all()?;
    if restore_msgf || restore_msgq || restore_libraries {
        let files = p
            .catalog
            .iter()
            .filter(|entry| paths.contains(&entry.path))
            .collect::<Vec<_>>();
        crate::service::publish_message_restore(root, stage.path(), &files, check_catalog)?;
        if catalog(root, &d, true, &BTreeMap::new())? != p.catalog {
            return Err(invalid(
                "Restore published; catalog post-check differs, inspect before retry",
            ));
        }
    } else {
        check_catalog()?;
        publish(&root_dir, stage.path(), std::ffi::OsStr::new(".messages"))?;
        root_dir.sync_all().map_err(|e| {
            invalid(format!(
                "Restored .messages published; root sync uncertain, inspect target: {e}"
            ))
        })?;
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        context::ExecutionContext,
        messaging::{Actor, Kind, MessageData, Source, Store},
    };
    use std::os::unix::fs::PermissionsExt;
    fn fixture() -> (tempfile::TempDir, Actor, String) {
        let root = tempfile::tempdir().unwrap();
        let identity = crate::identity::account_identity(unsafe { libc::geteuid() }, unsafe {
            libc::getegid()
        })
        .unwrap();
        let actor = Actor {
            uid: identity.uid,
            profile: identity.profile.clone(),
            job: "00000000000000000000000000000001".into(),
        };
        let context = ExecutionContext {
            identity,
            root: root.path().into(),
            qtemp: root.path().join("QTEMP"),
            current_library: "QGPL".into(),
            library_list: vec!["QSYS".into(), "QGPL".into()],
        };
        crate::context::with_context(&context, || {
            crate::bootstrap_l400_root(root.path()).unwrap();
            let path = root.path().join("QGPL/MAIL");
            fs::write(&path, b"queue").unwrap();
            crate::object::catalog_object(&path, "*MSGQ", None, None).unwrap();
        });
        // Component-only fixtures previously had no catalog journal. Initialize
        // the same private directories and managers as normal daemon startup.
        drop(
            crate::service::Service::bind(root.path(), &root.path().join(".fixture.sock")).unwrap(),
        );
        let id = String::from_utf8(
            xattr::get(root.path().join("QGPL/MAIL"), crate::object::L400_ID_ATTR)
                .unwrap()
                .unwrap(),
        )
        .unwrap();
        let mut store = Store::open(&root.path().join(".messages")).unwrap();
        let retired = store
            .send_classified(
                &id,
                actor.clone(),
                "retired-key",
                "retired-secret",
                MessageData {
                    kind: Kind::Informational,
                    source: Source::Inline,
                    severity: 99,
                },
            )
            .unwrap();
        store
            .acknowledge(&id, retired.number, actor.clone(), "ack")
            .unwrap();
        store
            .retire(&id, retired.number, actor.clone(), "remove")
            .unwrap();
        store
            .send_classified(
                &id,
                actor.clone(),
                "live-key",
                "live-secret",
                MessageData {
                    kind: Kind::Inquiry,
                    source: Source::Inline,
                    severity: 40,
                },
            )
            .unwrap();
        drop(store);
        (root, actor, id)
    }
    fn empty_queue_fixture() -> (tempfile::TempDir, Actor, String) {
        let (root, actor, id) = fixture();
        let queue = root.path().join("QGPL/MAIL");
        fs::write(&queue, b"").unwrap();
        fs::set_permissions(&queue, fs::Permissions::from_mode(0o600)).unwrap();
        xattr::set(&queue, "user.l400.size", b"0").unwrap();
        xattr::set(&queue, "user.l400.objattr", b"MSGQ").unwrap();
        xattr::set(&queue, "user.l400.text", b"").unwrap();
        (root, actor, id)
    }
    fn application_fixture() -> (tempfile::TempDir, Actor, String) {
        use std::os::unix::fs::DirBuilderExt;
        let (root, actor, queue) = empty_queue_fixture();
        let defs = defined_message(root.path(), &actor, &queue);
        let app = root.path().join("APPMSG");
        fs::DirBuilder::new().mode(0o700).create(&app).unwrap();
        let context = ExecutionContext {
            identity: crate::identity::account_identity(actor.uid, unsafe { libc::getegid() })
                .unwrap(),
            root: root.path().into(),
            qtemp: root.path().join("QTEMP"),
            current_library: "QGPL".into(),
            library_list: vec!["QSYS".into(), "QGPL".into()],
        };
        crate::context::with_context(&context, || {
            crate::object::catalog_object(
                &app,
                "*LIB",
                Some("LIB"),
                Some("private application messages"),
            )
            .unwrap();
            crate::auth::set_object_authorities(
                &app,
                &[("*PUBLIC".into(), crate::auth::L400Authority::Exclude)].into(),
            )
            .unwrap();
        });
        fs::rename(root.path().join("QGPL/MAIL"), app.join("MAIL")).unwrap();
        fs::rename(defs, app.join("DEFS")).unwrap();
        (root, actor, queue)
    }
    fn wait_image(root: &Path, actor: &Actor, id: &str) -> Vec<u8> {
        let m = root.join(".messages").metadata().unwrap();
        serde_json::to_vec(&serde_json::json!({"version":1,"device":m.dev(),"inode":m.ino(),"next":2,"attempts":[{"id":1,"job":1,"session":"00000000000000000000000000000001","uid":actor.uid,"profile":actor.profile,"queue":"QGPL/MAIL","queue_id":id,"message":2,"state":"Waiting"}]})).unwrap()
    }
    fn private_write(path: &Path, bytes: &[u8]) {
        fs::write(path, bytes).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
    }
    fn defined_message(root: &Path, actor: &Actor, queue: &str) -> PathBuf {
        defined_named(root, actor, queue, "DEFS", "defined-key")
    }
    fn defined_named(root: &Path, actor: &Actor, queue: &str, name: &str, key: &str) -> PathBuf {
        let context = ExecutionContext {
            identity: crate::identity::account_identity(actor.uid, unsafe { libc::getegid() })
                .unwrap(),
            root: root.into(),
            qtemp: root.join("QTEMP"),
            current_library: "QGPL".into(),
            library_list: vec!["QSYS".into(), "QGPL".into()],
        };
        let path = root.join("QGPL").join(name);
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .unwrap();
        crate::context::with_context(&context, || {
            crate::object::catalog_object(&path, "*MSGF", Some("MSGF"), Some("private fixture"))
                .unwrap();
            crate::auth::set_object_authorities(
                &path,
                &[("*PUBLIC".into(), crate::auth::L400Authority::Exclude)].into(),
            )
            .unwrap();
        });
        xattr::set(&path, "user.l400.message_file", br#"{"version":3,"definitions":[{"id":"APP0001","kind":"*DIAG","text":"Hello {1}","parameters":1,"severity":40}]}"#).unwrap();
        let file_id = String::from_utf8(
            xattr::get(&path, crate::object::L400_ID_ATTR)
                .unwrap()
                .unwrap(),
        )
        .unwrap();
        Store::open(&root.join(".messages"))
            .unwrap()
            .send_classified(
                queue,
                actor.clone(),
                key,
                "Hello José",
                MessageData {
                    kind: Kind::Diagnostic,
                    severity: 40,
                    source: Source::DefinitionArguments {
                        file_id,
                        message_id: "APP0001".into(),
                        arguments: vec!["José".into()],
                    },
                },
            )
            .unwrap();
        path
    }
    #[test]
    fn explicit_integrated_restore_handles_missing_mixed_and_matching_msgfs_without_overwrite() {
        for keep in 0..=2 {
            let (root, actor, queue) = fixture();
            let paths = [
                defined_message(root.path(), &actor, &queue),
                defined_named(root.path(), &actor, &queue, "EXTRA", "second-key"),
            ];
            let physical = paths
                .iter()
                .map(|p| p.metadata().unwrap().ino())
                .collect::<Vec<_>>();
            let ids = paths
                .iter()
                .map(|p| xattr::get(p, crate::object::L400_ID_ATTR).unwrap().unwrap())
                .collect::<Vec<_>>();
            let out = root.path().join("integrated.json");
            let saved = capture(root.path(), &out).unwrap();
            let original = fs::read(root.path().join(".messages/state.json")).unwrap();
            fs::rename(
                root.path().join(".messages"),
                root.path().join(".old-messages"),
            )
            .unwrap();
            for (index, path) in paths.iter().enumerate().skip(keep) {
                fs::rename(path, root.path().join(format!(".old-msgf{index}"))).unwrap();
            }
            if keep < 2 {
                assert!(restore(root.path(), &out, &saved.sha256).is_err());
            }
            assert_eq!(
                restore_with_definitions(root.path(), &out, &saved.sha256).unwrap(),
                saved
            );
            assert_eq!(
                fs::read(root.path().join(".messages/state.json")).unwrap(),
                original
            );
            for (index, path) in paths.iter().enumerate() {
                assert_eq!(
                    xattr::get(path, crate::object::L400_ID_ATTR)
                        .unwrap()
                        .unwrap(),
                    ids[index]
                );
                assert_eq!(
                    path.metadata().unwrap().ino() == physical[index],
                    index < keep
                );
                assert_eq!(path.metadata().unwrap().mode() & 0o7777, 0o600);
            }
            let operation = fs::read_dir(root.path().join(".catalog-audit"))
                .unwrap()
                .find_map(|e| {
                    let p: serde_json::Value =
                        serde_json::from_slice(&fs::read(e.unwrap().path()).unwrap()).unwrap();
                    (p["command"] == "RSTMSGF").then_some(p)
                })
                .unwrap();
            assert_eq!(operation["actions"].as_array().unwrap().len(), 3 - keep);
            assert_eq!(
                operation["actions"].as_array().unwrap().last().unwrap()["to"],
                ".messages"
            );
            assert_eq!(operation["job"], "00000000000000000000000000000000");
            let mut store = Store::open(&root.path().join(".messages")).unwrap();
            let m = store.get(3).unwrap().unwrap().clone();
            assert_eq!(
                store
                    .send_classified(
                        &queue,
                        actor.clone(),
                        "defined-key",
                        &m.text,
                        MessageData {
                            kind: m.kind,
                            source: m.source,
                            severity: m.severity
                        }
                    )
                    .unwrap()
                    .number,
                3
            );
            assert_eq!(store.get(4).unwrap().unwrap().text, "Hello José");
            drop(store);
            assert!(restore_with_definitions(root.path(), &out, &saved.sha256).is_err());
        }
    }
    #[test]
    fn integrated_restore_rejects_unsupported_physical_metadata_legacy_and_conflicts_before_publication()
     {
        let (root, actor, queue) = fixture();
        let path = defined_message(root.path(), &actor, &queue);
        let out = root.path().join("integrated.json");
        let saved = capture(root.path(), &out).unwrap();
        let (original, _, _) = read_package(&out, &saved.sha256).unwrap();
        fs::rename(
            root.path().join(".messages"),
            root.path().join(".old-messages"),
        )
        .unwrap();
        fs::rename(&path, root.path().join(".old-msgf")).unwrap();
        let original: serde_json::Value = serde_json::to_value(original).unwrap();
        for case in 0..4 {
            let mut p = original.clone();
            let entries = p["catalog"].as_array_mut().unwrap();
            let i = entries
                .iter()
                .position(|c| c["path"] == "QGPL/DEFS")
                .unwrap();
            match case {
                0 => entries[i]["mode"] = serde_json::json!(0o4600),
                1 => entries[i]["attributes"]["security.capability"] = serde_json::json!(vec![1u8]),
                2 => {
                    entries.remove(i);
                    p["format"] = serde_json::json!(1);
                }
                _ => {
                    fs::write(&path, b"competing-unique-carrier").unwrap();
                }
            }
            let bytes = serde_json::to_vec(&p).unwrap();
            let bad = root.path().join(format!("unsafe{case}.json"));
            private_write(&bad, &bytes);
            assert!(restore_with_definitions(root.path(), &bad, &digest(&bytes)).is_err());
            assert!(!root.path().join(".messages").exists());
            assert!(
                fs::read_dir(root.path().join(".catalog-pending"))
                    .unwrap()
                    .next()
                    .is_none()
            );
            assert!(
                fs::read_dir(root.path().join(".catalog-stage"))
                    .unwrap()
                    .next()
                    .is_none()
            );
            if case == 3 {
                assert_eq!(fs::read(&path).unwrap(), b"competing-unique-carrier");
            } else {
                assert!(!path.exists());
            }
        }
    }
    #[test]
    fn library_restore_completes_referenced_closure_and_preserves_unrelated_and_existing_objects() {
        for keep_library in [false, true] {
            let (root, _, _) = application_fixture();
            let app = root.path().join("APPMSG");
            private_write(&app.join("EXTRA"), b"uncaptured unique fixture");
            let old_inode = app.metadata().unwrap().ino();
            let queue_inode = app.join("MAIL").metadata().unwrap().ino();
            let qsys_inode = root.path().join("QSYS").metadata().unwrap().ino();
            let out = root.path().join("libraries.json");
            let saved = capture(root.path(), &out).unwrap();
            let original = fs::read(root.path().join(".messages/state.json")).unwrap();
            fs::rename(
                root.path().join(".messages"),
                root.path().join(".old-messages"),
            )
            .unwrap();
            if keep_library {
                fs::rename(app.join("DEFS"), root.path().join(".old-defs")).unwrap();
            } else {
                fs::rename(&app, root.path().join(".old-library")).unwrap();
            }
            if !keep_library {
                assert!(
                    restore_with_catalog(root.path(), &out, &saved.sha256, true, true).is_err()
                );
                assert!(
                    restore_with_libraries(root.path(), &out, &saved.sha256, false, false).is_err()
                );
            }
            assert_eq!(
                restore_with_libraries(root.path(), &out, &saved.sha256, true, true).unwrap(),
                saved
            );
            assert_eq!(
                fs::read(root.path().join(".messages/state.json")).unwrap(),
                original
            );
            assert_eq!(app.metadata().unwrap().ino() == old_inode, keep_library);
            assert_eq!(
                app.join("MAIL").metadata().unwrap().ino() == queue_inode,
                keep_library
            );
            assert_eq!(
                root.path().join("QSYS").metadata().unwrap().ino(),
                qsys_inode
            );
            if keep_library {
                assert_eq!(
                    fs::read(app.join("EXTRA")).unwrap(),
                    b"uncaptured unique fixture"
                );
            } else {
                assert!(!app.join("EXTRA").exists());
                assert_eq!(
                    fs::read(root.path().join(".old-library/EXTRA")).unwrap(),
                    b"uncaptured unique fixture"
                );
            }
        }
    }
    #[test]
    fn library_recovery_rejects_identity_adoption_unsafe_metadata_and_missing_qsys() {
        let (root, _, _) = application_fixture();
        let out = root.path().join("libraries.json");
        let saved = capture(root.path(), &out).unwrap();
        let (package, _, _) = read_package(&out, &saved.sha256).unwrap();
        fs::rename(root.path().join("APPMSG"), root.path().join(".old-library")).unwrap();
        fs::rename(
            root.path().join(".messages"),
            root.path().join(".old-messages"),
        )
        .unwrap();
        let original = serde_json::to_value(&package).unwrap();
        for case in 0..7 {
            let mut value = original.clone();
            let entry = value["catalog"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|entry| entry["path"] == "APPMSG")
                .unwrap();
            match case {
                0 => entry["mode"] = serde_json::json!(0o755),
                1 => entry["attributes"]["security.capability"] = serde_json::json!([1]),
                2 => {
                    entry["attributes"]["user.l400.auth.manifest"] =
                        serde_json::json!(b"broken".to_vec())
                }
                3 => {
                    entry["attributes"]["user.l400.objattr"] = serde_json::json!(b"OTHER".to_vec())
                }
                4 => {
                    entry["attributes"][crate::storage::L400_DATA_FORMAT_VERSION_ATTR] =
                        serde_json::json!(b"999".to_vec())
                }
                5 => {
                    entry["attributes"][crate::object::L400_ID_ATTR] =
                        serde_json::json!(b"".to_vec())
                }
                _ => {
                    entry["attributes"][crate::object::L400_CREATED_ATTR] =
                        serde_json::json!(b"0".to_vec())
                }
            }
            let bytes = serde_json::to_vec(&value).unwrap();
            let input = root.path().join(format!("unsafe-library{case}.json"));
            private_write(&input, &bytes);
            assert!(
                restore_with_libraries(root.path(), &input, &digest(&bytes), true, true).is_err(),
                "case{case}"
            );
            assert!(
                !root.path().join("APPMSG").exists() && !root.path().join(".messages").exists()
            );
            for dir in [".catalog-stage", ".catalog-pending"] {
                assert!(
                    fs::read_dir(root.path().join(dir))
                        .unwrap()
                        .next()
                        .is_none()
                );
            }
        }
        // A missing library ID occupied by a differently typed object cannot be adopted.
        let alias = root.path().join("QGPL/ALIAS");
        private_write(&alias, b"");
        xattr::set(&alias, "user.l400.objtype", b"*PGM").unwrap();
        let app = package
            .catalog
            .iter()
            .find(|entry| entry.path == "APPMSG")
            .unwrap();
        xattr::set(
            &alias,
            crate::object::L400_ID_ATTR,
            &app.attributes[crate::object::L400_ID_ATTR],
        )
        .unwrap();
        assert!(restore_with_libraries(root.path(), &out, &saved.sha256, true, true).is_err());
        fs::remove_file(alias).unwrap();
        fs::rename(root.path().join("QSYS"), root.path().join(".old-QSYS")).unwrap();
        assert!(restore_with_libraries(root.path(), &out, &saved.sha256, true, true).is_err());
        assert!(!root.path().join("QSYS").exists() && !root.path().join("APPMSG").exists());
    }
    #[test]
    fn startup_recovers_library_subtree_and_existing_library_carrier_at_every_boundary() {
        use std::os::unix::fs::DirBuilderExt;
        for cut in 0..=3 {
            let (root, actor, queue) = application_fixture();
            let second = defined_named(root.path(), &actor, &queue, "SECOND", "second-key");
            let out = root.path().join("libraries.json");
            let saved = capture(root.path(), &out).unwrap();
            fs::rename(root.path().join("APPMSG"), root.path().join(".old-library")).unwrap();
            fs::rename(second, root.path().join(".old-second")).unwrap();
            fs::rename(
                root.path().join(".messages"),
                root.path().join(".old-messages"),
            )
            .unwrap();
            restore_with_libraries(root.path(), &out, &saved.sha256, true, true).unwrap();
            let (audit, mut operation) = fs::read_dir(root.path().join(".catalog-audit"))
                .unwrap()
                .find_map(|entry| {
                    let path = entry.unwrap().path();
                    let op: serde_json::Value =
                        serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
                    (op["command"] == "RSTMSGLIB").then_some((path, op))
                })
                .unwrap();
            assert_eq!(operation["actions"].as_array().unwrap().len(), 3);
            assert_eq!(operation["actions"][0]["to"], "APPMSG");
            let state = fs::read(root.path().join(".messages/state.json")).unwrap();
            for action in operation["actions"].as_array().unwrap().iter().skip(cut) {
                let from = root.path().join(action["from"].as_str().unwrap());
                let to = root.path().join(action["to"].as_str().unwrap());
                fs::DirBuilder::new()
                    .recursive(true)
                    .mode(0o700)
                    .create(from.parent().unwrap())
                    .unwrap();
                fs::rename(to, from).unwrap();
            }
            fs::remove_file(audit).unwrap();
            operation["next"] = serde_json::json!(cut);
            let pending = root
                .path()
                .join(".catalog-pending")
                .join(format!("{}.json", operation["id"].as_str().unwrap()));
            crate::persistence::atomic_write(
                &pending,
                &serde_json::to_vec(&operation).unwrap(),
                0o600,
            )
            .unwrap();
            for _ in 0..2 {
                drop(
                    crate::service::Service::bind(root.path(), &root.path().join("recovery.sock"))
                        .unwrap(),
                );
            }
            assert!(!pending.exists());
            assert_eq!(
                fs::read(root.path().join(".messages/state.json")).unwrap(),
                state
            );
            assert!(
                root.path().join("APPMSG/MAIL").is_file()
                    && root.path().join("APPMSG/DEFS").is_file()
                    && root.path().join("QGPL/SECOND").is_file()
            );
        }
    }
    #[test]
    fn library_publication_revalidates_inventory_and_keeps_whole_tree_when_pending() {
        for pending in [false, true] {
            let (root, _, _) = application_fixture();
            let out = root.path().join("libraries.json");
            let saved = capture(root.path(), &out).unwrap();
            let (package, _, _) = read_package(&out, &saved.sha256).unwrap();
            fs::rename(root.path().join("APPMSG"), root.path().join(".old-library")).unwrap();
            fs::rename(
                root.path().join(".messages"),
                root.path().join(".old-messages"),
            )
            .unwrap();
            let stage = tempfile::Builder::new()
                .prefix(".messages-restore-")
                .tempdir_in(root.path())
                .unwrap();
            private_write(&stage.path().join("state.json"), package.state.as_bytes());
            let files = package
                .catalog
                .iter()
                .filter(|entry| entry.path == "APPMSG" || entry.path.starts_with("APPMSG/"))
                .collect::<Vec<_>>();
            let result =
                crate::service::publish_message_restore(root.path(), stage.path(), &files, || {
                    if pending {
                        crate::persistence::atomic_write(
                            &root.path().join(".catalog-pending/fixture.json"),
                            b"synthetic competing intent",
                            0o600,
                        )?;
                    } else {
                        let directory = fs::read_dir(root.path().join(".catalog-stage"))?
                            .next()
                            .unwrap()?
                            .path();
                        fs::write(directory.join("L0000/STRAY"), b"uncaptured staging drift")?;
                    }
                    Ok(())
                });
            assert!(result.is_err());
            drop(stage);
            assert!(
                !root.path().join("APPMSG").exists() && !root.path().join(".messages").exists()
            );
            let entries = fs::read_dir(root.path().join(".catalog-stage"))
                .unwrap()
                .collect::<Vec<_>>();
            if pending {
                let kept = entries[0].as_ref().unwrap().path();
                assert!(kept.join("L0000/MAIL").is_file() && kept.join("L0000/DEFS").is_file());
                assert_eq!(
                    fs::read(kept.join("messages/state.json")).unwrap(),
                    package.state.as_bytes()
                );
            } else {
                assert!(entries.is_empty());
            }
        }
    }
    #[test]
    fn explicit_queue_and_definition_flags_restore_only_missing_carriers_and_keep_exact_history() {
        for (missing_queue, missing_file) in
            [(false, false), (false, true), (true, false), (true, true)]
        {
            let (root, actor, queue) = empty_queue_fixture();
            let msgf = defined_message(root.path(), &actor, &queue);
            let mail = root.path().join("QGPL/MAIL");
            let out = root.path().join("queues.json");
            let saved = capture(root.path(), &out).unwrap();
            let original = fs::read(root.path().join(".messages/state.json")).unwrap();
            let original_queue_inode = mail.metadata().unwrap().ino();
            let original_file_inode = msgf.metadata().unwrap().ino();
            fs::rename(
                root.path().join(".messages"),
                root.path().join(".old-messages"),
            )
            .unwrap();
            if missing_queue {
                fs::rename(&mail, root.path().join(".old-queue")).unwrap();
            }
            if missing_file {
                fs::rename(&msgf, root.path().join(".old-msgf")).unwrap();
            }
            if missing_queue {
                assert!(restore_with_definitions(root.path(), &out, &saved.sha256).is_err());
            }
            if missing_file {
                assert!(
                    restore_with_catalog(root.path(), &out, &saved.sha256, false, true).is_err()
                );
            }
            assert_eq!(
                restore_with_catalog(root.path(), &out, &saved.sha256, missing_file, true).unwrap(),
                saved
            );
            assert_eq!(
                fs::read(root.path().join(".messages/state.json")).unwrap(),
                original
            );
            assert_eq!(
                mail.metadata().unwrap().ino() == original_queue_inode,
                !missing_queue
            );
            assert_eq!(
                msgf.metadata().unwrap().ino() == original_file_inode,
                !missing_file
            );
            let store = Store::open(&root.path().join(".messages")).unwrap();
            assert_eq!(store.get(3).unwrap().unwrap().text, "Hello José");
            assert!(store.get(1).unwrap().is_none()); // retired receipt was not resurrected
            drop(store);
            assert!(restore_with_catalog(root.path(), &out, &saved.sha256, true, true).is_err());
        }
    }
    #[test]
    fn queue_recovery_refuses_unrecorded_carrier_bytes_and_invalid_metadata_before_publication() {
        let (root, _, _) = empty_queue_fixture();
        let out = root.path().join("queues.json");
        let saved = capture(root.path(), &out).unwrap();
        let (original, _, _) = read_package(&out, &saved.sha256).unwrap();
        fs::rename(
            root.path().join(".messages"),
            root.path().join(".old-messages"),
        )
        .unwrap();
        fs::rename(
            root.path().join("QGPL/MAIL"),
            root.path().join(".old-queue"),
        )
        .unwrap();
        let alias = root.path().join("QGPL/ALIAS");
        private_write(&alias, b"");
        xattr::set(&alias, "user.l400.objtype", b"*PGM").unwrap();
        xattr::set(
            &alias,
            crate::object::L400_ID_ATTR,
            &original
                .catalog
                .iter()
                .find(|e| e.path == "QGPL/MAIL")
                .unwrap()
                .attributes[crate::object::L400_ID_ATTR],
        )
        .unwrap();
        assert!(restore_with_catalog(root.path(), &out, &saved.sha256, false, true).is_err());
        fs::remove_file(alias).unwrap();
        for case in 0..8 {
            let mut value = serde_json::to_value(&original).unwrap();
            let entry = value["catalog"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|e| e["path"] == "QGPL/MAIL")
                .unwrap();
            match case {
                0 => entry["content"] = digest(b"carrier absent from package").into(),
                1 => entry["mode"] = serde_json::json!(0o4600),
                2 => entry["attributes"]["security.capability"] = serde_json::json!([1]),
                3 => {
                    entry["attributes"]["user.l400.auth.manifest"] =
                        serde_json::json!(b"broken".to_vec())
                }
                4 => {
                    entry["attributes"]["user.l400.objattr"] = serde_json::json!(b"OTHER".to_vec())
                }
                5 => {
                    entry["attributes"][crate::storage::L400_DATA_FORMAT_VERSION_ATTR] =
                        serde_json::json!(b"999".to_vec())
                }
                6 => entry["attributes"]["user.l400.size"] = serde_json::json!(b"1".to_vec()),
                _ => value["format"] = 1.into(),
            }
            let bytes = serde_json::to_vec(&value).unwrap();
            let input = root.path().join(format!("queue-bad{case}.json"));
            private_write(&input, &bytes);
            assert!(
                restore_with_catalog(root.path(), &input, &digest(&bytes), false, true).is_err(),
                "case{case}"
            );
            assert!(!root.path().join(".messages").exists());
            assert!(!root.path().join("QGPL/MAIL").exists());
            for dir in [".catalog-stage", ".catalog-pending"] {
                assert!(
                    fs::read_dir(root.path().join(dir))
                        .unwrap()
                        .next()
                        .is_none()
                );
            }
        }
    }
    #[test]
    fn actual_startup_recovers_missing_queue_definitions_and_messages_at_every_move_boundary() {
        use std::os::unix::fs::DirBuilderExt;
        for cut in 0..=4 {
            let (root, actor, queue) = empty_queue_fixture();
            let first = defined_message(root.path(), &actor, &queue);
            let second = defined_named(root.path(), &actor, &queue, "EXTRA", "second-key");
            let out = root.path().join("integrated.json");
            let saved = capture(root.path(), &out).unwrap();
            fs::rename(
                root.path().join(".messages"),
                root.path().join(".old-messages"),
            )
            .unwrap();
            fs::rename(first, root.path().join(".old-first")).unwrap();
            fs::rename(second, root.path().join(".old-second")).unwrap();
            fs::rename(
                root.path().join("QGPL/MAIL"),
                root.path().join(".old-queue"),
            )
            .unwrap();
            restore_with_catalog(root.path(), &out, &saved.sha256, true, true).unwrap();
            let audit = fs::read_dir(root.path().join(".catalog-audit"))
                .unwrap()
                .find_map(|e| {
                    let path = e.unwrap().path();
                    let p: serde_json::Value =
                        serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
                    (p["command"] == "RSTMSGQ").then_some((path, p))
                })
                .unwrap();
            let (audit, mut operation) = audit;
            assert_eq!(operation["actions"].as_array().unwrap().len(), 4);
            let state = fs::read(root.path().join(".messages/state.json")).unwrap();
            for action in operation["actions"].as_array().unwrap().iter().skip(cut) {
                let from = root.path().join(action["from"].as_str().unwrap());
                let to = root.path().join(action["to"].as_str().unwrap());
                fs::DirBuilder::new()
                    .recursive(true)
                    .mode(0o700)
                    .create(from.parent().unwrap())
                    .unwrap();
                fs::rename(to, from).unwrap();
            }
            fs::remove_file(audit).unwrap();
            operation["next"] = serde_json::json!(cut);
            let pending = root
                .path()
                .join(".catalog-pending")
                .join(format!("{}.json", operation["id"].as_str().unwrap()));
            crate::persistence::atomic_write(
                &pending,
                &serde_json::to_vec(&operation).unwrap(),
                0o600,
            )
            .unwrap();
            for _ in 0..2 {
                drop(
                    crate::service::Service::bind(root.path(), &root.path().join("recovery.sock"))
                        .unwrap(),
                );
            }
            assert!(!pending.exists());
            assert_eq!(
                fs::read(root.path().join(".messages/state.json")).unwrap(),
                state
            );
            let store = Store::open(&root.path().join(".messages")).unwrap();
            assert_eq!(store.get(3).unwrap().unwrap().text, "Hello José");
            assert_eq!(store.get(4).unwrap().unwrap().text, "Hello José");
        }
    }
    #[test]
    fn actual_startup_replays_synthetic_intent_at_every_msgf_and_message_move_boundary() {
        use std::os::unix::fs::DirBuilderExt;
        for cut in 0..=3 {
            let (root, actor, queue) = fixture();
            let first = defined_message(root.path(), &actor, &queue);
            let second = defined_named(root.path(), &actor, &queue, "EXTRA", "second-key");
            let out = root.path().join("integrated.json");
            let saved = capture(root.path(), &out).unwrap();
            fs::rename(
                root.path().join(".messages"),
                root.path().join(".old-messages"),
            )
            .unwrap();
            fs::rename(first, root.path().join(".old-first")).unwrap();
            fs::rename(second, root.path().join(".old-second")).unwrap();
            restore_with_definitions(root.path(), &out, &saved.sha256).unwrap();
            let audit = fs::read_dir(root.path().join(".catalog-audit"))
                .unwrap()
                .find_map(|e| {
                    let path = e.unwrap().path();
                    let p: serde_json::Value =
                        serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
                    (p["command"] == "RSTMSGF").then_some((path, p))
                })
                .unwrap();
            let (audit, mut operation) = audit;
            assert_eq!(operation["actions"].as_array().unwrap().len(), 3);
            let state = fs::read(root.path().join(".messages/state.json")).unwrap();
            for action in operation["actions"].as_array().unwrap().iter().skip(cut) {
                let from = root.path().join(action["from"].as_str().unwrap());
                let to = root.path().join(action["to"].as_str().unwrap());
                fs::DirBuilder::new()
                    .recursive(true)
                    .mode(0o700)
                    .create(from.parent().unwrap())
                    .unwrap();
                fs::rename(to, from).unwrap();
            }
            fs::remove_file(audit).unwrap();
            operation["next"] = serde_json::json!(cut);
            let pending = root
                .path()
                .join(".catalog-pending")
                .join(format!("{}.json", operation["id"].as_str().unwrap()));
            crate::persistence::atomic_write(
                &pending,
                &serde_json::to_vec(&operation).unwrap(),
                0o600,
            )
            .unwrap();
            for _ in 0..2 {
                drop(
                    crate::service::Service::bind(root.path(), &root.path().join("recovery.sock"))
                        .unwrap(),
                );
            }
            assert!(!pending.exists());
            assert_eq!(
                fs::read(root.path().join(".messages/state.json")).unwrap(),
                state
            );
            let store = Store::open(&root.path().join(".messages")).unwrap();
            assert_eq!(store.get(3).unwrap().unwrap().text, "Hello José");
            assert_eq!(store.get(4).unwrap().unwrap().text, "Hello José");
        }
    }
    #[test]
    fn publication_error_with_pending_recovery_keeps_staged_messages_and_msgf_bytes() {
        let (root, actor, queue) = fixture();
        let path = defined_message(root.path(), &actor, &queue);
        let out = root.path().join("integrated.json");
        let saved = capture(root.path(), &out).unwrap();
        let (package, _, _) = read_package(&out, &saved.sha256).unwrap();
        fs::rename(&path, root.path().join(".old-msgf")).unwrap();
        fs::rename(
            root.path().join(".messages"),
            root.path().join(".old-messages"),
        )
        .unwrap();
        let stage = tempfile::Builder::new()
            .prefix(".messages-restore-")
            .tempdir_in(root.path())
            .unwrap();
        private_write(&stage.path().join("state.json"), package.state.as_bytes());
        let files = package
            .catalog
            .iter()
            .filter(|c| c.path == "QGPL/DEFS")
            .collect::<Vec<_>>();
        let pending = root
            .path()
            .join(".catalog-pending/ffffffffffffffffffffffffffffffff.json");
        let result =
            crate::service::publish_message_restore(root.path(), stage.path(), &files, || {
                // Synthetic competing intent after preparation, before commit.
                crate::persistence::atomic_write(
                    &pending,
                    b"synthetic competing intent retained",
                    0o600,
                )
            });
        assert!(result.unwrap_err().to_string().contains("intent retained"));
        drop(stage);
        assert!(pending.exists());
        assert!(!path.exists());
        assert!(!root.path().join(".messages").exists());
        let kept = fs::read_dir(root.path().join(".catalog-stage"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        assert_eq!(
            fs::read(kept.join("messages/state.json")).unwrap(),
            package.state.as_bytes()
        );
        assert_eq!(
            xattr::get(kept.join("M0000"), "user.l400.message_file")
                .unwrap()
                .unwrap(),
            files[0].attributes["user.l400.message_file"]
        );
    }
    #[test]
    fn live_definitions_are_exact_dependencies_and_fresh_restore_requires_the_same_catalog() {
        let (root, actor, queue) = fixture();
        let msgf = defined_message(root.path(), &actor, &queue);
        let raw = xattr::get(&msgf, "user.l400.message_file")
            .unwrap()
            .unwrap();
        let output = root.path().join("definitions.json");
        let saved = capture(root.path(), &output).unwrap();
        assert_eq!(
            (
                saved.archive_format,
                saved.definition_files,
                saved.definition_coverage.as_str()
            ),
            (2, 1, "complete-live")
        );
        let (package, _, _) = read_package(&output, &saved.sha256).unwrap();
        assert_eq!(
            package
                .catalog
                .iter()
                .find(|c| c.path == "QGPL/DEFS")
                .unwrap()
                .attributes["user.l400.message_file"],
            raw
        );
        assert_eq!(verify(&output, &saved.sha256).unwrap(), saved);
        fs::rename(
            root.path().join(".messages"),
            root.path().join(".old-messages"),
        )
        .unwrap();
        let archived = root.path().join(".old-msgf");
        fs::rename(&msgf, &archived).unwrap();
        assert!(restore(root.path(), &output, &saved.sha256).is_err());
        assert!(!root.path().join(".messages").exists());
        fs::rename(archived, &msgf).unwrap();
        let changed = String::from_utf8(raw.clone())
            .unwrap()
            .replace("Hello", "Other");
        xattr::set(&msgf, "user.l400.message_file", changed.as_bytes()).unwrap();
        assert!(restore(root.path(), &output, &saved.sha256).is_err());
        assert!(!root.path().join(".messages").exists());
        xattr::set(&msgf, "user.l400.message_file", &raw).unwrap();
        assert_eq!(restore(root.path(), &output, &saved.sha256).unwrap(), saved);
        let mut store = Store::open(&root.path().join(".messages")).unwrap();
        let message = store.get(3).unwrap().unwrap().clone();
        assert_eq!(message.text, "Hello José");
        assert_eq!(
            store
                .send_classified(
                    &queue,
                    actor,
                    "defined-key",
                    &message.text,
                    MessageData {
                        kind: message.kind,
                        source: message.source,
                        severity: message.severity
                    }
                )
                .unwrap()
                .number,
            3
        );
        assert_eq!(
            xattr::get(&msgf, "user.l400.message_file")
                .unwrap()
                .unwrap(),
            raw
        );
    }
    #[test]
    fn self_consistent_package_hash_cannot_hide_definition_omission_or_template_drift() {
        let (root, actor, queue) = fixture();
        defined_message(root.path(), &actor, &queue);
        let output = root.path().join("definitions.json");
        let saved = capture(root.path(), &output).unwrap();
        let original: serde_json::Value =
            serde_json::from_slice(&fs::read(&output).unwrap()).unwrap();
        for case in 0..5 {
            let mut p = original.clone();
            let entries = p["catalog"].as_array_mut().unwrap();
            let index = entries
                .iter()
                .position(|c| c["path"] == "QGPL/DEFS")
                .unwrap();
            match case {
                0 => {
                    entries.remove(index);
                }
                1 => {
                    let mut c = entries[index].clone();
                    c["path"] = "QGPL/DUP".into();
                    entries.push(c);
                }
                2 => {
                    entries[index]["attributes"]["user.l400.message_file"] =
                        serde_json::json!(b"broken".to_vec())
                }
                3 => {
                    let bytes: Vec<u8> = serde_json::from_value(
                        entries[index]["attributes"]["user.l400.message_file"].clone(),
                    )
                    .unwrap();
                    let changed = String::from_utf8(bytes).unwrap().replace("Hello", "Other");
                    entries[index]["attributes"]["user.l400.message_file"] =
                        serde_json::json!(changed.into_bytes());
                }
                _ => entries[index]["content"] = digest(b"not-empty").into(),
            }
            let bytes = serde_json::to_vec(&p).unwrap();
            let bad = root.path().join(format!("bad{case}.json"));
            private_write(&bad, &bytes);
            assert!(verify(&bad, &digest(&bytes)).is_err(), "case{case}");
            assert_eq!(fs::read(&bad).unwrap(), bytes);
        }
        assert_eq!(verify(&output, &saved.sha256).unwrap(), saved);
    }
    #[test]
    fn legacy_format_one_remains_usable_with_explicit_untracked_definition_coverage() {
        let (root, actor, queue) = fixture();
        defined_message(root.path(), &actor, &queue);
        let output = root.path().join("definitions.json");
        let saved = capture(root.path(), &output).unwrap();
        let (mut package, _, _) = read_package(&output, &saved.sha256).unwrap();
        package.format = 1;
        package
            .catalog
            .retain(|c| c.attributes.get("user.l400.objtype").map(Vec::as_slice) != Some(b"*MSGF"));
        let bytes = serde_json::to_vec(&package).unwrap();
        let old = root.path().join("legacy.json");
        private_write(&old, &bytes);
        let result = verify(&old, &digest(&bytes)).unwrap();
        assert_eq!(
            (
                result.archive_format,
                result.definition_files,
                result.definition_coverage.as_str()
            ),
            (1, 0, "legacy-untracked")
        );
        fs::rename(
            root.path().join(".messages"),
            root.path().join(".old-messages"),
        )
        .unwrap();
        assert_eq!(restore(root.path(), &old, &digest(&bytes)).unwrap(), result);
    }
    #[test]
    fn cold_component_preserves_raw_severity_keys_retired_hash_and_allocator_without_replay() {
        let (root, actor, id) = fixture();
        let component = root.path().join(".messages");
        let original = fs::read(component.join("state.json")).unwrap();
        let output = root.path().join("backup.json");
        let result = capture(root.path(), &output).unwrap();
        assert_eq!((result.schema, result.messages, result.retired), (9, 1, 1));
        assert_eq!(verify(&output, &result.sha256).unwrap(), result);
        assert_eq!(fs::read(component.join("state.json")).unwrap(), original);
        let text = serde_json::to_string(&result).unwrap();
        assert!(!text.contains("secret") && !text.contains("retired-key"));
        fs::rename(&component, root.path().join(".messages-preserved")).unwrap();
        assert_eq!(
            restore(root.path(), &output, &result.sha256).unwrap(),
            result
        );
        assert_eq!(fs::read(component.join("state.json")).unwrap(), original);
        let mut store = Store::open(&component).unwrap();
        assert_eq!(store.get(2).unwrap().unwrap().severity, 40);
        let retired = store.retired(1).unwrap().unwrap().clone();
        assert_eq!(retired.severity, 99);
        assert_eq!(
            store
                .retired_classified_submission(
                    &id,
                    &actor,
                    "retired-key",
                    "retired-secret",
                    &MessageData {
                        kind: Kind::Informational,
                        source: Source::Inline,
                        severity: 99
                    }
                )
                .unwrap()
                .unwrap(),
            &retired
        );
        assert_eq!(store.send(&id, actor, "new", "new body").unwrap().number, 3);
    }
    #[test]
    fn legacy_raw8_capture_verify_restore_never_upgrade_source_and_keep_native_zero_receipt() {
        let (root, actor, queue) = fixture();
        let msgf = defined_message(root.path(), &actor, &queue);
        let bytes = include_bytes!("../../tests/fixtures/message-severity-legacy8.json");
        let legacy: serde_json::Value = serde_json::from_slice(bytes).unwrap();
        // Restore the genuine legacy dependency too; do not weaken format2.
        xattr::set(
            &msgf,
            crate::object::L400_ID_ATTR,
            legacy["inquiries"][0]["source"]["Definition"]["file_id"]
                .as_str()
                .unwrap()
                .as_bytes(),
        )
        .unwrap();
        xattr::set(
            &msgf,
            "user.l400.message_file",
            include_bytes!("../../tests/fixtures/message-severity-msgf2.json"),
        )
        .unwrap();
        xattr::set(
            root.path().join("QGPL/MAIL"),
            crate::object::L400_ID_ATTR,
            legacy["inquiries"][0]["queue_id"]
                .as_str()
                .unwrap()
                .as_bytes(),
        )
        .unwrap();
        let dir = root.path().join(".messages");
        private_write(&dir.join("state.json"), bytes);
        let output = root.path().join("legacy.json");
        let result = capture(root.path(), &output).unwrap();
        assert_eq!(result.schema, 8);
        assert_eq!(fs::read(dir.join("state.json")).unwrap(), bytes);
        assert_eq!(verify(&output, &result.sha256).unwrap(), result);
        fs::rename(&dir, root.path().join(".legacy-preserved")).unwrap();
        restore(root.path(), &output, &result.sha256).unwrap();
        assert_eq!(fs::read(dir.join("state.json")).unwrap(), bytes);
        let store = Store::open(&dir).unwrap();
        assert_eq!(store.state.version, 9);
        assert_eq!(
            store.retired(1).unwrap().unwrap().submission_digest,
            "77cd8d9929cd916729dcda0b522c2afe1734436d6eec696a895eda5ca427e1a0"
        );
        assert_eq!(store.get(2).unwrap().unwrap().severity, 0);
    }
    #[test]
    fn explicit_fresh_wait_rebind_changes_only_physical_anchor_and_leaves_source_untouched() {
        let (root, actor, id) = fixture();
        let component = root.path().join(".messages");
        let bytes = wait_image(root.path(), &actor, &id);
        private_write(&component.join("waits.json"), &bytes);
        let output = root.path().join("backup.json");
        let result = capture(root.path(), &output).unwrap();
        assert_eq!((result.wait_attempts, result.stored_waiting), (1, 1));
        assert_eq!(fs::read(component.join("waits.json")).unwrap(), bytes);
        let original = component.metadata().unwrap();
        fs::rename(&component, root.path().join(".messages-preserved")).unwrap();
        restore(root.path(), &output, &result.sha256).unwrap();
        let restored = component.metadata().unwrap();
        assert_ne!(original.ino(), restored.ino());
        let mut before: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let mut after: serde_json::Value =
            serde_json::from_slice(&fs::read(component.join("waits.json")).unwrap()).unwrap();
        assert_eq!(after["device"], restored.dev());
        assert_eq!(after["inode"], restored.ino());
        before.as_object_mut().unwrap().remove("device");
        before.as_object_mut().unwrap().remove("inode");
        after.as_object_mut().unwrap().remove("device");
        after.as_object_mut().unwrap().remove("inode");
        assert_eq!(before, after);
    }
    #[test]
    fn root_and_component_leases_block_capture_and_existing_destination_is_never_overwritten() {
        let (root, _, _) = fixture();
        let output = root.path().join("backup.json");
        let root_lease = crate::service::lock_catalog_root(root.path()).unwrap();
        assert!(capture(root.path(), &output).is_err());
        assert!(!output.exists());
        drop(root_lease);
        let store = Store::open(&root.path().join(".messages")).unwrap();
        assert!(capture(root.path(), &output).is_err());
        assert!(!output.exists());
        drop(store);
        private_write(&output, b"do not replace");
        assert!(capture(root.path(), &output).is_err());
        assert_eq!(fs::read(&output).unwrap(), b"do not replace");
        let good = root.path().join("good.json");
        let result = capture(root.path(), &good).unwrap();
        let before = fs::read(root.path().join(".messages/state.json")).unwrap();
        assert!(restore(root.path(), &good, &result.sha256).is_err());
        assert_eq!(
            fs::read(root.path().join(".messages/state.json")).unwrap(),
            before
        );
    }
    #[test]
    fn inconsistent_wait_reference_missing_queue_and_current_denial_do_not_publish_or_repair() {
        let (root, actor, id) = fixture();
        let component = root.path().join(".messages");
        let pending = root.path().join(".catalog-pending");
        fs::create_dir_all(&pending).unwrap();
        private_write(&pending.join("intent.json"), b"pending");
        let blocked_output = root.path().join("blocked.json");
        assert!(capture(root.path(), &blocked_output).is_err());
        assert_eq!(fs::read(pending.join("intent.json")).unwrap(), b"pending");
        assert!(!blocked_output.exists());
        fs::remove_file(pending.join("intent.json")).unwrap();
        let mut wait: serde_json::Value =
            serde_json::from_slice(&wait_image(root.path(), &actor, &id)).unwrap();
        wait["attempts"][0]["message"] = serde_json::json!(999);
        let bytes = serde_json::to_vec(&wait).unwrap();
        private_write(&component.join("waits.json"), &bytes);
        let output = root.path().join("backup.json");
        assert!(capture(root.path(), &output).is_err());
        assert!(!output.exists());
        assert_eq!(fs::read(component.join("waits.json")).unwrap(), bytes);
        fs::remove_file(component.join("waits.json")).unwrap();
        let queue = root.path().join("QGPL/MAIL");
        let original = xattr::get(&queue, crate::object::L400_ID_ATTR)
            .unwrap()
            .unwrap();
        xattr::set(&queue, crate::object::L400_ID_ATTR, b"replaced").unwrap();
        assert!(capture(root.path(), &output).is_err());
        xattr::set(&queue, crate::object::L400_ID_ATTR, &original).unwrap();
        xattr::set(&queue, crate::object::L400_OWNER_ATTR, b"OTHER").unwrap();
        crate::auth::grant_object_authority(
            &queue,
            &actor.profile,
            crate::auth::L400Authority::Exclude,
        )
        .unwrap();
        crate::auth::grant_object_authority(&queue, "*PUBLIC", crate::auth::L400Authority::Exclude)
            .unwrap();
        assert_eq!(
            capture(root.path(), &output).unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
        assert!(!output.exists());
    }
    #[test]
    fn package_tampering_wrong_digest_and_unsafe_input_never_create_target() {
        let (root, _, _) = fixture();
        let output = root.path().join("backup.json");
        let result = capture(root.path(), &output).unwrap();
        let original = fs::read(&output).unwrap();
        assert!(verify(&output, &"0".repeat(64)).is_err());
        for kind in 0..5 {
            let mut p: serde_json::Value = serde_json::from_slice(&original).unwrap();
            match kind {
                0 => p["format"] = serde_json::json!(3),
                1 => p["identity"]["boot"] = serde_json::json!("wrong-boot"),
                2 => p["catalog"][0]["path"] = serde_json::json!("../escape"),
                3 => {
                    let mut state: serde_json::Value =
                        serde_json::from_str(p["state"].as_str().unwrap()).unwrap();
                    state["inquiries"][0]["severity"] = serde_json::json!(100);
                    p["state"] = serde_json::json!(serde_json::to_string(&state).unwrap());
                }
                _ => p["unknown"] = serde_json::json!(1),
            }
            let bytes = serde_json::to_vec(&p).unwrap();
            private_write(&output, &bytes);
            assert!(verify(&output, &digest(&bytes)).is_err());
        }
        private_write(&output, &original);
        let alias = root.path().join("alias.json");
        fs::hard_link(&output, &alias).unwrap();
        assert!(verify(&output, &result.sha256).is_err());
        fs::remove_file(alias).unwrap();
        fs::set_permissions(&output, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(verify(&output, &result.sha256).is_err());
    }
    #[test]
    fn unsafe_internal_files_unknown_inventory_and_size_limits_fail_closed() {
        let (root, _, _) = fixture();
        let dir = root.path().join(".messages");
        let output = root.path().join("backup.json");
        let state = dir.join("state.json");
        let original = fs::read(&state).unwrap();
        private_write(&dir.join("unexpected"), b"preserve");
        assert!(capture(root.path(), &output).is_err());
        fs::remove_file(dir.join("unexpected")).unwrap();
        fs::set_permissions(&state, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(capture(root.path(), &output).is_err());
        fs::set_permissions(&state, fs::Permissions::from_mode(0o600)).unwrap();
        xattr::set(&state, "user.unhandled", b"preserve").unwrap();
        assert!(capture(root.path(), &output).is_err());
        xattr::remove(&state, "user.unhandled").unwrap();
        fs::rename(&state, root.path().join(".state-preserved")).unwrap();
        let name = CString::new(state.as_os_str().as_bytes()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
        assert!(capture(root.path(), &output).is_err());
        fs::remove_file(&state).unwrap();
        private_write(&state, &original);
        let huge = root.path().join("huge.json");
        let f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&huge)
            .unwrap();
        f.set_len(MAX_PACKAGE + 1).unwrap();
        assert!(verify(&huge, &"0".repeat(64)).is_err());
        assert!(!output.exists());
        assert_eq!(fs::read(&state).unwrap(), original);
    }
}
