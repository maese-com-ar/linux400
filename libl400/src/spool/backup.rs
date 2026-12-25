//! Quiescent spool component backup. No filesystem checkpoint, external effect
//! backup, identity remapping, writer replay or coordinated database recovery.
use super::*;
#[cfg(test)]
use crate::component_backup::catalog_subjects;
use crate::component_backup::{CatalogEntry, ProfileBindings};
use crate::postgres::backup::Identity;
use std::{collections::BTreeMap, ffi::CString, io::Write, os::unix::ffi::OsStrExt};
use xattr::FileExt;

const MAX_PACKAGE: u64 = 24 * 1024 * 1024;
const MAX_ATTRIBUTES: usize = 1024 * 1024;

type Stamp = (u64, u64, u32, u32, u32, u64, u64, i64, i64, i64, i64);
fn stamp(m: &fs::Metadata) -> Stamp {
    (
        m.dev(),
        m.ino(),
        m.mode(),
        m.uid(),
        m.gid(),
        m.nlink(),
        m.len(),
        m.mtime(),
        m.mtime_nsec(),
        m.ctime(),
        m.ctime_nsec(),
    )
}
fn same_directory(file: &fs::File, path: &Path) -> io::Result<()> {
    let pinned = file.metadata()?;
    let named = fs::symlink_metadata(path)?;
    if !named.is_dir()
        || named.file_type().is_symlink()
        || (
            pinned.dev(),
            pinned.ino(),
            pinned.uid(),
            pinned.gid(),
            pinned.mode(),
        ) != (
            named.dev(),
            named.ino(),
            named.uid(),
            named.gid(),
            named.mode(),
        )
    {
        return Err(invalid("Spool component directory identity changed"));
    }
    Ok(())
}
fn absent(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        _ => Err(invalid(
            "Component target must be absent; never overwrite or adopt",
        )),
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Package {
    format: u32,
    identity: Identity,
    profile_bindings: Vec<(String, Option<(u32, u32)>)>,
    catalog: Vec<CatalogEntry>,
    state: Snapshot,
}
#[derive(Debug, Serialize)]
pub struct Summary {
    pub sha256: String,
    pub files: usize,
    pub writers: usize,
    pub queues: usize,
}
fn summary(p: &Package, sha256: String) -> Summary {
    Summary {
        sha256,
        files: p.state.files.len(),
        writers: p.state.writers.len(),
        queues: p.state.queues.len(),
    }
}
fn private_dir(path: &Path) -> io::Result<fs::File> {
    let f = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let m = f.metadata()?;
    if m.uid() != unsafe { libc::geteuid() } || m.mode() & 0o077 != 0 {
        return Err(invalid(
            "Private operator-owned backup/root directory required",
        ));
    }
    Ok(f)
}
fn read_private(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    let f = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let m = f.metadata()?;
    if !m.is_file()
        || m.uid() != unsafe { libc::geteuid() }
        || m.mode() & 0o077 != 0
        || m.nlink() != 1
        || m.len() > limit
    {
        return Err(invalid("Unsafe or oversized private backup/snapshot"));
    }
    let bytes = crate::persistence::read_bounded(&f, limit)?;
    if stamp(&m) != stamp(&f.metadata()?)
        || stamp(&m) != stamp(&fs::symlink_metadata(path)?)
        || bytes.len() as u64 != m.len()
    {
        return Err(invalid("Private spool component file changed during read"));
    }
    Ok(bytes)
}
fn quiescent(s: &Snapshot) -> io::Result<()> {
    Store::validate_anchored(s, s.device, s.inode)?;
    if s.writers
        .iter()
        .any(|w| w.state != WriterState::Stopped || w.claim.is_some())
        || s.files
            .iter()
            .any(|f| matches!(f.state, State::Writing | State::Interrupted))
    {
        return Err(invalid(
            "Stop and reconcile every writer/claim before component backup",
        ));
    }
    let mut queue_names = BTreeSet::new();
    if s.queues
        .iter()
        .any(|q| !queue_names.insert(q.identity.spec()))
    {
        return Err(invalid("Duplicate qualified component OUTQ"));
    }
    Ok(())
}
fn paths(s: &Snapshot) -> BTreeMap<String, bool> {
    let mut paths = BTreeMap::new();
    for q in &s.queues {
        paths.insert(q.identity.library.clone(), true);
        paths.insert(q.identity.spec(), false);
    }
    paths
}
fn catalog(root: &Path, s: &Snapshot) -> io::Result<Vec<CatalogEntry>> {
    catalog_except(root, s, &BTreeSet::new())
}
fn catalog_except(
    root: &Path,
    s: &Snapshot,
    missing: &BTreeSet<String>,
) -> io::Result<Vec<CatalogEntry>> {
    let mut result = vec![];
    let mut total = 0;
    for (path, directory) in paths(s) {
        if missing.contains(&path) {
            continue;
        }
        // Every library is opened and checked before its children. Root lease
        // excludes cooperating runtime writers; arbitrary operator mutation is
        // outside this advisory-lock protocol.
        let f = fs::OpenOptions::new()
            .read(true)
            .custom_flags(
                libc::O_NOFOLLOW | libc::O_NONBLOCK | if directory { libc::O_DIRECTORY } else { 0 },
            )
            .open(root.join(&path))?;
        let m = f.metadata()?;
        if m.is_dir() != directory || (!directory && (!m.is_file() || m.nlink() != 1)) {
            return Err(invalid("Unsafe component catalog entry"));
        }
        let mut attributes = BTreeMap::new();
        for n in f.list_xattr()? {
            let n = n
                .to_str()
                .ok_or_else(|| invalid("Non-UTF8 catalog attribute"))?;
            let value = f
                .get_xattr(n)?
                .ok_or_else(|| invalid("Catalog attribute changed"))?;
            total += n.len() + value.len();
            if total > MAX_ATTRIBUTES || attributes.len() >= 128 {
                return Err(invalid("Component catalog attribute capacity exceeded"));
            }
            attributes.insert(n.into(), value);
        }
        let expected_type = if directory {
            b"*LIB".as_slice()
        } else {
            b"*OUTQ".as_slice()
        };
        if attributes.get("user.l400.objtype").map(Vec::as_slice) != Some(expected_type) {
            return Err(invalid("Component catalog object type differs"));
        }
        if !directory {
            let q = s.queues.iter().find(|q| q.identity.spec() == path).unwrap();
            if attributes
                .get(crate::object::L400_ID_ATTR)
                .map(Vec::as_slice)
                != Some(q.identity.object_id.as_bytes())
            {
                return Err(invalid("Component OUTQ object identity differs"));
            }
        }
        let content = if directory {
            None
        } else {
            Some(digest(&crate::persistence::read_bounded(
                f.try_clone()?,
                65536,
            )?))
        };
        result.push(CatalogEntry {
            path,
            directory,
            uid: m.uid(),
            gid: m.gid(),
            mode: m.mode() & 0o7777,
            attributes,
            content,
        });
    }
    Ok(result)
}
fn observed_identity(s: &Snapshot, c: &[CatalogEntry]) -> io::Result<(Identity, ProfileBindings)> {
    let uids = s
        .files
        .iter()
        .map(|f| f.source.uid)
        .chain(s.writers.iter().map(|w| w.owner.uid))
        .collect::<Vec<_>>();
    crate::component_backup::observed_identity(c, &uids)
}
fn identity_matches(p: &Package) -> io::Result<bool> {
    let (identity, profiles) = observed_identity(&p.state, &p.catalog)?;
    Ok(identity == p.identity && profiles == p.profile_bindings)
}
fn validate_catalog(p: &Package) -> io::Result<()> {
    let expected = paths(&p.state);
    let actual = p
        .catalog
        .iter()
        .map(|e| (e.path.clone(), e.directory))
        .collect::<BTreeMap<_, _>>();
    if actual != expected || actual.len() != p.catalog.len() {
        return Err(invalid("Component catalog inventory differs"));
    }
    let mut total = 0;
    for e in &p.catalog {
        if e.mode & !0o7777 != 0 || e.attributes.len() > 128 {
            return Err(invalid("Invalid component catalog metadata"));
        }
        for (name, value) in &e.attributes {
            total += name.len() + value.len();
            if name.is_empty()
                || name.len() > 255
                || name.contains('\0')
                || value.len() > 65536
                || total > MAX_ATTRIBUTES
            {
                return Err(invalid("Invalid/oversized component catalog attributes"));
            }
        }
        let expected_type = if e.directory {
            b"*LIB".as_slice()
        } else {
            b"*OUTQ".as_slice()
        };
        if e.attributes.get("user.l400.objtype").map(Vec::as_slice) != Some(expected_type) {
            return Err(invalid("Component catalog type differs"));
        }
        if e.directory {
            if e.content.is_some() {
                return Err(invalid("Component library has file digest"));
            }
        } else {
            let q = p
                .state
                .queues
                .iter()
                .find(|q| q.identity.spec() == e.path)
                .unwrap();
            if e.attributes
                .get(crate::object::L400_ID_ATTR)
                .map(Vec::as_slice)
                != Some(q.identity.object_id.as_bytes())
                || !e.content.as_ref().is_some_and(|s| {
                    s.len() == 64
                        && s.bytes()
                            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                })
            {
                return Err(invalid("Component OUTQ identity/content proof differs"));
            }
        }
    }
    Ok(())
}
fn load(input: &Path, expected: &str) -> io::Result<(Package, Summary)> {
    if expected.len() != 64
        || !expected
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(invalid(
            "Explicit lowercase SHA256 of reviewed package required",
        ));
    }
    private_dir(
        input
            .parent()
            .ok_or_else(|| invalid("Backup parent required"))?,
    )?;
    let b = read_private(input, MAX_PACKAGE)?;
    if digest(&b) != expected {
        return Err(invalid("Component package SHA256 differs"));
    }
    let p: Package = serde_json::from_slice(&b).map_err(invalid)?;
    if p.format != 1 {
        return Err(invalid("Unsupported spool component package"));
    }
    quiescent(&p.state)?;
    validate_catalog(&p)?;
    if !identity_matches(&p)? {
        return Err(invalid(
            "Identity domain/NSS differs; remapping and cross-boot restore unsupported",
        ));
    }
    let result = summary(&p, expected.into());
    Ok((p, result))
}
/// Capture leaves the source snapshot untouched and never reconciles claims.
pub fn capture(root: &Path, output: &Path) -> io::Result<Summary> {
    capture_inner(root, output, |_| Ok(()))
}
fn capture_inner(
    root: &Path,
    output: &Path,
    before_publish: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<Summary> {
    let root_dir = private_dir(root)?;
    let _root_lease = crate::service::lock_catalog_root(root)?;
    crate::service::require_component_catalog_ready(root)?;
    let dir = root.join(".spool");
    let spool_dir = private_dir(&dir)?;
    let store = Store::open_for_catalog_recovery(&dir)?;
    quiescent(&store.state)?;
    let original = read_private(&dir.join("state.json"), MAX_BYTES)?;
    let disk: Snapshot = serde_json::from_slice(&original).map_err(invalid)?;
    if serde_json::to_vec(&disk).map_err(invalid)?
        != serde_json::to_vec(&store.state).map_err(invalid)?
    {
        return Err(invalid("Spool snapshot changed during capture"));
    }
    let c = catalog(root, &disk)?;
    let (identity, profile_bindings) = observed_identity(&disk, &c)?;
    let p = Package {
        format: 1,
        identity,
        profile_bindings,
        catalog: c,
        state: disk,
    };
    validate_catalog(&p)?;
    let b = serde_json::to_vec(&p).map_err(invalid)?;
    if b.len() as u64 > MAX_PACKAGE {
        return Err(invalid("Component package capacity exceeded"));
    }
    let parent = output
        .parent()
        .ok_or_else(|| invalid("Backup parent required"))?;
    let parent_dir = private_dir(parent)?;
    absent(output)?;
    let mut staged = tempfile::NamedTempFile::new_in(parent)?;
    staged.write_all(&b)?;
    staged.as_file().sync_all()?;
    let generation = stamp(&staged.as_file().metadata()?);
    let publication = (|| -> io::Result<()> {
        before_publish(staged.path())?;
        same_directory(&root_dir, root)?;
        same_directory(&spool_dir, &dir)?;
        same_directory(&parent_dir, parent)?;
        if generation != stamp(&staged.as_file().metadata()?)
            || generation != stamp(&fs::symlink_metadata(staged.path())?)
            || read_private(staged.path(), MAX_PACKAGE)? != b
            || read_private(&dir.join("state.json"), MAX_BYTES)? != original
            || catalog(root, &p.state)? != p.catalog
            || !identity_matches(&p)?
        {
            return Err(invalid(
                "Source or staged backup changed before component publication",
            ));
        }
        crate::service::require_component_catalog_ready(root)?;
        absent(output)?;
        publish(staged.path(), output)
    })();
    if let Err(error) = publication {
        let retained = staged.path().to_path_buf();
        staged.disable_cleanup(true);
        return Err(invalid(format!(
            "Backup publication not acknowledged; staging preserved at {}. Inspect source, staging and target before retry: {error}",
            retained.display()
        )));
    }
    staged.disable_cleanup(true);
    parent_dir.sync_all().map_err(|e| {
        invalid(format!(
            "Backup published; parent sync uncertain, inspect target: {e}"
        ))
    })?;
    Ok(summary(&p, digest(&b)))
}
pub fn verify(input: &Path, expected: &str) -> io::Result<Summary> {
    load(input, expected).map(|(_, s)| s)
}
fn publish(staged: &Path, target: &Path) -> io::Result<()> {
    let source = CString::new(staged.as_os_str().as_bytes()).map_err(invalid)?;
    let target = CString::new(target.as_os_str().as_bytes()).map_err(invalid)?;
    if unsafe {
        crate::util::renameat2(
            libc::AT_FDCWD,
            source.as_ptr(),
            libc::AT_FDCWD,
            target.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    } != 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
/// Only explicit restore rebinds physical spool anchors. Normal opens remain
/// strict. Existing catalog/history/identities are never overwritten.
pub fn restore(root: &Path, input: &Path, expected: &str) -> io::Result<Summary> {
    restore_inner(root, input, expected, |_| Ok(()))
}
/// Explicitly recover captured private empty OUTQ carriers as well as spool
/// state. Libraries must already match; writers remain stopped. Accepted moves
/// use the namespace journal and recover before spool startup after interruption.
pub fn restore_with_queues(root: &Path, input: &Path, expected: &str) -> io::Result<Summary> {
    restore_selected(root, input, expected, true, false, |_| Ok(()))
}
/// Also recover absent captured private library containers, containing only
/// their captured OUTQs. QSYS must exist. This is not a complete library backup.
pub fn restore_with_libraries(root: &Path, input: &Path, expected: &str) -> io::Result<Summary> {
    restore_selected(root, input, expected, true, true, |_| Ok(()))
}
fn check_restore_catalog(
    root: &Path,
    root_dir: &fs::File,
    p: &Package,
    missing: &BTreeSet<String>,
) -> io::Result<()> {
    let expected = p
        .catalog
        .iter()
        .filter(|e| !missing.contains(&e.path))
        .collect::<Vec<_>>();
    let actual = catalog_except(root, &p.state, missing)?;
    if actual.iter().collect::<Vec<_>>() != expected || !identity_matches(p)? {
        return Err(invalid(
            "Restore requires identical existing OUTQ/library catalog and identity domain",
        ));
    }
    let mut ids = BTreeMap::new();
    for entry in p.catalog.iter().filter(|e| missing.contains(&e.path)) {
        absent(&root.join(&entry.path))?;
        let id = entry
            .attributes
            .get(crate::object::L400_ID_ATTR)
            .ok_or_else(|| invalid("Missing captured OUTQ identity"))?;
        if id.len() != 32
            || !id
                .iter()
                .all(|v| v.is_ascii_digit() || (b'a'..=b'f').contains(v))
            || ids.insert(id.clone(), None).is_some()
        {
            return Err(invalid("Invalid or duplicate captured OUTQ identity"));
        }
    }
    if !ids.is_empty() {
        crate::component_backup::require_unique_catalog_ids(root_dir, &ids)?;
    }
    Ok(())
}
fn restore_inner(
    root: &Path,
    input: &Path,
    expected: &str,
    before_publish: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<Summary> {
    restore_selected(root, input, expected, false, false, before_publish)
}
fn restore_selected(
    root: &Path,
    input: &Path,
    expected: &str,
    restore_queues: bool,
    restore_libraries: bool,
    before_publish: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<Summary> {
    let (mut p, result) = load(input, expected)?;
    let root_dir = private_dir(root)?;
    let _root_lease = crate::service::lock_catalog_root(root)?;
    crate::service::require_component_catalog_ready(root)?;
    let target = root.join(".spool");
    absent(&target)?;
    let mut missing = BTreeSet::new();
    if restore_queues {
        for entry in p
            .catalog
            .iter()
            .filter(|e| restore_libraries || !e.directory)
        {
            match fs::symlink_metadata(root.join(&entry.path)) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    if entry.uid != unsafe { libc::geteuid() }
                        || entry.gid != unsafe { libc::getegid() }
                        || entry.mode != if entry.directory { 0o700 } else { 0o600 }
                        || if entry.directory {
                            entry.path == "QSYS" || entry.content.is_some()
                        } else {
                            entry.content.as_deref() != Some(&digest(&[]))
                        }
                        || entry
                            .attributes
                            .keys()
                            .any(|key| !key.starts_with("user.l400."))
                        || missing.len() >= 128
                    {
                        return Err(invalid(
                            "Spool catalog recovery requires captured current UID/GID private0700 libraries/private0600 empty OUTQs and user.l400 metadata; QSYS must exist; at most128 missing entries",
                        ));
                    }
                    missing.insert(entry.path.clone());
                }
                Err(e) => return Err(e),
                Ok(_) => {}
            }
        }
    }
    check_restore_catalog(root, &root_dir, &p, &missing)?;
    let stage = crate::component_backup::private_stage()
        .prefix(".spool-restore-")
        .tempdir_in(root)?;
    let stage_dir = private_dir(stage.path())?;
    let m = stage_dir.metadata()?;
    p.state.device = crate::persistence::bound_device(&stage_dir)?;
    p.state.inode = m.ino();
    Store::validate_anchored(&p.state, p.state.device, m.ino())?;
    let bytes = serde_json::to_vec(&p.state).map_err(invalid)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(invalid("Restored spool snapshot capacity exceeded"));
    }
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(stage.path().join("state.json"))?;
    f.write_all(&bytes)?;
    f.sync_all()?;
    stage_dir.sync_all()?;
    let generation = stamp(&f.metadata()?);
    let stage_generation = stamp(&stage_dir.metadata()?);
    let stage_path = stage.keep();
    let check_stage = |path: &Path, relocated: bool| -> io::Result<()> {
        same_directory(&root_dir, root)?;
        same_directory(&stage_dir, path)?;
        let state_path = path.join("state.json");
        let names = fs::read_dir(path)?
            .map(|entry| entry.map(|e| e.file_name()))
            .collect::<io::Result<Vec<_>>>()?;
        let mut observed = stamp(&stage_dir.metadata()?);
        if relocated {
            // The journal helper moves the pinned directory before validation;
            // rename changes ctime. Its inventory, attrs and every other stamp
            // field remain exact under the cooperating catalog root lease.
            observed.9 = stage_generation.9;
            observed.10 = stage_generation.10;
        }
        if names != [std::ffi::OsString::from("state.json")]
            || stage_generation != observed
            || stage_dir.list_xattr()?.next().is_some()
            || generation != stamp(&f.metadata()?)
            || generation != stamp(&fs::symlink_metadata(&state_path)?)
            || read_private(&state_path, MAX_BYTES)? != bytes
        {
            return Err(invalid("Staged spool inventory/state changed"));
        }
        check_restore_catalog(root, &root_dir, &p, &missing)?;
        crate::service::require_component_catalog_ready(root)?;
        absent(&target)
    };
    let publication = (|| -> io::Result<()> {
        before_publish(&stage_path)?;
        check_stage(&stage_path, false)?;
        if !missing.is_empty() {
            let files = p
                .catalog
                .iter()
                .filter(|e| missing.contains(&e.path))
                .collect::<Vec<_>>();
            crate::service::publish_spool_restore(root, &stage_path, &files, |relocated| {
                check_stage(relocated, true)
            })
        } else {
            publish(&stage_path, &target)
        }
    })();
    if let Err(error) = publication {
        if !stage_path.exists() {
            return Err(error);
        }
        return Err(invalid(format!(
            "Spool restore publication not acknowledged; staging preserved at {}. Inspect staging and destination before retry: {error}",
            stage_path.display()
        )));
    }
    root_dir.sync_all().map_err(|e| {
        invalid(format!(
            "Restore published; parent sync uncertain, inspect .spool before retry: {e}"
        ))
    })?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn fixture() -> (tempfile::TempDir, PathBuf, Store, QueueRef, Actor) {
        fixture_catalog(false)
    }
    fn fixture_catalog(canonical: bool) -> (tempfile::TempDir, PathBuf, Store, QueueRef, Actor) {
        fixture_catalog_in(canonical, "QSYS")
    }
    fn fixture_catalog_in(
        canonical: bool,
        library: &str,
    ) -> (tempfile::TempDir, PathBuf, Store, QueueRef, Actor) {
        let base = tempfile::tempdir().unwrap();
        let root = base.path().join("source");
        fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
        fs::create_dir(root.join(library)).unwrap();
        xattr::set(root.join(library), "user.l400.objtype", b"*LIB").unwrap();
        let q = QueueRef {
            object_id: if canonical {
                "00000000000000000000000000000042"
            } else {
                "synthetic-queue-one"
            }
            .into(),
            library: library.into(),
            name: "OUT".into(),
        };
        fs::write(root.join(q.spec()), b"").unwrap();
        xattr::set(root.join(q.spec()), "user.l400.objtype", b"*OUTQ").unwrap();
        xattr::set(
            root.join(q.spec()),
            crate::object::L400_ID_ATTR,
            q.object_id.as_bytes(),
        )
        .unwrap();
        if canonical {
            let context = crate::context::ExecutionContext {
                identity: crate::identity::account_identity(unsafe { libc::geteuid() }, unsafe {
                    libc::getegid()
                })
                .unwrap(),
                root: root.clone(),
                qtemp: root.join(".offline/QTEMP"),
                current_library: library.into(),
                library_list: vec![library.into()],
            };
            crate::context::with_context(&context, || {
                for (name, kind, attr, mode) in [
                    (library.to_owned(), "*LIB", "LIB", 0o700),
                    (q.spec(), "*OUTQ", "OUTQ", 0o600),
                ] {
                    fs::set_permissions(root.join(&name), fs::Permissions::from_mode(mode))
                        .unwrap();
                    crate::object::catalog_object(
                        &root.join(&name),
                        kind,
                        Some(attr),
                        Some("private recovery fixture"),
                    )
                    .unwrap();
                    crate::auth::set_object_authorities(
                        &root.join(&name),
                        &[("*PUBLIC".into(), crate::auth::L400Authority::Exclude)].into(),
                    )
                    .unwrap();
                }
            });
        }
        let actor = Actor {
            uid: unsafe { libc::geteuid() },
            profile: "FIXTURE".into(),
            session: SessionId::try_from("00000000000000000000000000000001".to_owned()).unwrap(),
            job: Some(123),
        };
        let mut s = Store::open(&root.join(".spool")).unwrap();
        let first = s
            .admit(
                q.clone(),
                actor.clone(),
                "delivered",
                "FIRST",
                "private delivered ✓",
                false,
            )
            .unwrap();
        s.configure_writer(
            "W1",
            &q.object_id,
            actor.clone(),
            Destination::Synthetic {
                name: "SINK".into(),
            },
        )
        .unwrap();
        s.start_writer("W1").unwrap();
        let (claim, _) = s.claim("W1").unwrap().unwrap();
        assert_eq!(claim.spool, first.number);
        s.complete_and_stop(
            "W1",
            Receipt {
                writer: "W1".into(),
                claim,
            },
        )
        .unwrap();
        s.admit(
            q.clone(),
            actor.clone(),
            "ready",
            "READY",
            "private pending",
            false,
        )
        .unwrap();
        s.admit(
            q.clone(),
            actor.clone(),
            "held",
            "HELD",
            "private held",
            true,
        )
        .unwrap();
        (base, root, s, q, actor)
    }
    fn target(base: &Path, source: &Path) -> PathBuf {
        let root = base.join("target");
        fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
        let library = if source.join("QGPL").exists() {
            "QGPL"
        } else {
            "QSYS"
        };
        fs::create_dir(root.join(library)).unwrap();
        fs::copy(
            source.join(format!("{library}/OUT")),
            root.join(format!("{library}/OUT")),
        )
        .unwrap();
        for n in [library.to_owned(), format!("{library}/OUT")] {
            fs::set_permissions(
                root.join(&n),
                fs::metadata(source.join(&n)).unwrap().permissions(),
            )
            .unwrap();
            for a in xattr::list(source.join(&n)).unwrap() {
                xattr::set(
                    root.join(&n),
                    &a,
                    &xattr::get(source.join(&n), &a).unwrap().unwrap(),
                )
                .unwrap();
            }
        }
        root
    }
    fn changed(
        base: &Path,
        input: &Path,
        change: impl FnOnce(&mut serde_json::Value),
    ) -> (PathBuf, String) {
        let mut v: serde_json::Value = serde_json::from_slice(&fs::read(input).unwrap()).unwrap();
        change(&mut v);
        let b = serde_json::to_vec(&v).unwrap();
        let p = base.join("changed.json");
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&p)
            .unwrap();
        f.write_all(&b).unwrap();
        (p, digest(&b))
    }
    #[test]
    fn library_opt_in_recovers_only_captured_queues_with_history_and_no_replay() {
        let (base, root, mut store, queue, actor) = fixture_catalog_in(true, "QGPL");
        // A second queue in the same captured library is recovered in the one
        // library Move, including its held pending payload and durable identity.
        let second = QueueRef {
            object_id: "00000000000000000000000000000043".into(),
            name: "TWO".into(),
            ..queue.clone()
        };
        let path = root.join(second.spec());
        fs::write(&path, []).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        for key in xattr::list(root.join(queue.spec())).unwrap() {
            xattr::set(
                &path,
                &key,
                &xattr::get(root.join(queue.spec()), &key).unwrap().unwrap(),
            )
            .unwrap();
        }
        xattr::set(
            &path,
            crate::object::L400_ID_ATTR,
            second.object_id.as_bytes(),
        )
        .unwrap();
        store
            .admit(
                second.clone(),
                actor,
                "second",
                "SECOND",
                "held second queue",
                true,
            )
            .unwrap();
        let original = serde_json::to_value(&store.state).unwrap();
        drop(store);
        // Unreferenced material is deliberately outside a component package.
        fs::write(root.join("QGPL/UNSAVED"), b"not a whole-library backup").unwrap();
        let input = base.path().join("backup.json");
        let info = capture(&root, &input).unwrap();
        let out = base.path().join("target");
        fs::DirBuilder::new().mode(0o700).create(&out).unwrap();
        assert!(restore(&out, &input, &info.sha256).is_err());
        assert!(restore_with_queues(&out, &input, &info.sha256).is_err());
        restore_with_libraries(&out, &input, &info.sha256).unwrap();
        let p = load(&input, &info.sha256).unwrap().0;
        assert_eq!(catalog(&out, &p.state).unwrap(), p.catalog);
        assert!(!out.join("QGPL/UNSAVED").exists());
        assert_eq!(fs::read_dir(out.join("QGPL")).unwrap().count(), 2);
        assert_eq!(
            fs::read(root.join("QGPL/UNSAVED")).unwrap(),
            b"not a whole-library backup"
        );
        let mut restored = Store::open(&out.join(".spool")).unwrap();
        let mut logical = serde_json::to_value(&restored.state).unwrap();
        logical["device"] = original["device"].clone();
        logical["inode"] = original["inode"].clone();
        assert_eq!(logical, original);
        assert_eq!(restored.writers().unwrap()[0].state, WriterState::Stopped);
        restored.start_writer("W1").unwrap();
        let (claim, _) = restored.claim("W1").unwrap().unwrap();
        assert_eq!((claim.spool, claim.number), (2, 2));
        assert_eq!(restored.file(1).unwrap().state, State::Delivered);
        assert_eq!(restored.file(4).unwrap().state, State::Held);
        let record = fs::read_dir(out.join(".catalog-audit"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let record: serde_json::Value = serde_json::from_slice(&fs::read(record).unwrap()).unwrap();
        assert_eq!(record["actions"].as_array().unwrap().len(), 2);
        assert_eq!(record["actions"][0]["to"], "QGPL");
        assert_eq!(record["actions"][1]["to"], ".spool");
        assert!(restore_with_libraries(&out, &input, &info.sha256).is_err());
    }
    #[test]
    fn library_recovery_rejects_qsys_aliases_and_changed_existing_containers() {
        for fault in 0..4 {
            let (base, root, store, _, _) =
                fixture_catalog_in(true, if fault == 0 { "QSYS" } else { "QGPL" });
            drop(store);
            let input = base.path().join("backup.json");
            let info = capture(&root, &input).unwrap();
            let out = base.path().join("empty");
            fs::DirBuilder::new().mode(0o700).create(&out).unwrap();
            let library = out.join("QGPL");
            match fault {
                0 => {}
                1 => {
                    fs::write(out.join("ALIAS"), []).unwrap();
                    xattr::set(
                        out.join("ALIAS"),
                        crate::object::L400_ID_ATTR,
                        &xattr::get(root.join("QGPL"), crate::object::L400_ID_ATTR)
                            .unwrap()
                            .unwrap(),
                    )
                    .unwrap();
                }
                2 => {
                    fs::DirBuilder::new().mode(0o700).create(&library).unwrap();
                    fs::write(library.join("UNIQUE"), b"preserve existing library").unwrap();
                }
                _ => {
                    fs::create_dir(out.join(".catalog-pending")).unwrap();
                    fs::write(out.join(".catalog-pending/marker"), b"pending").unwrap();
                }
            }
            assert!(restore_with_libraries(&out, &input, &info.sha256).is_err());
            assert!(!out.join(".spool").exists());
            if fault == 2 {
                assert_eq!(
                    fs::read(library.join("UNIQUE")).unwrap(),
                    b"preserve existing library"
                );
            } else {
                assert!(!library.exists());
            }
        }
    }
    #[test]
    fn explicit_queue_recovery_preserves_history_identity_and_stopped_writers() {
        let (base, root, store, queue, _) = fixture_catalog(true);
        let original = serde_json::to_value(&store.state).unwrap();
        drop(store);
        let input = base.path().join("backup.json");
        let info = capture(&root, &input).unwrap();
        let out = target(base.path(), &root);
        fs::remove_file(out.join(queue.spec())).unwrap(); // own empty fixture carrier
        assert!(restore(&out, &input, &info.sha256).is_err());
        assert!(!out.join(".spool").exists());
        restore_with_queues(&out, &input, &info.sha256).unwrap();
        assert_eq!(
            catalog(&out, &load(&input, &info.sha256).unwrap().0.state).unwrap(),
            load(&input, &info.sha256).unwrap().0.catalog
        );
        let mut restored = Store::open(&out.join(".spool")).unwrap();
        let mut actual = serde_json::to_value(&restored.state).unwrap();
        actual["device"] = original["device"].clone();
        actual["inode"] = original["inode"].clone();
        assert_eq!(actual, original);
        assert_eq!(restored.writers().unwrap()[0].state, WriterState::Stopped);
        restored.start_writer("W1").unwrap();
        let (claim, _) = restored.claim("W1").unwrap().unwrap();
        assert_eq!((claim.spool, claim.number), (2, 2));
        assert_eq!(restored.file(1).unwrap().state, State::Delivered);
        assert_eq!(restored.file(3).unwrap().state, State::Held);
        assert!(!out.join(".spool/synthetic-output").exists());
        assert!(restore_with_queues(&out, &input, &info.sha256).is_err());
        let audit = fs::read_dir(out.join(".catalog-audit"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let record: serde_json::Value = serde_json::from_slice(&fs::read(audit).unwrap()).unwrap();
        assert_eq!(record["command"], "RSTSPOOL");
        assert_eq!(record["actor_uid"], unsafe { libc::geteuid() });
        assert_eq!(record["actions"].as_array().unwrap().len(), 2);
    }
    #[test]
    fn queue_recovery_requires_matching_libraries_unique_ids_and_no_pending_intent() {
        let (base, root, store, queue, _) = fixture_catalog(true);
        drop(store);
        let input = base.path().join("backup.json");
        let info = capture(&root, &input).unwrap();
        for fault in 0..5 {
            let container = tempfile::tempdir().unwrap();
            let out = target(container.path(), &root);
            fs::remove_file(out.join(queue.spec())).unwrap();
            match fault {
                0 => fs::remove_dir(out.join("QSYS")).unwrap(),
                1 => xattr::set(out.join("QSYS"), "user.l400.text", b"changed").unwrap(),
                2 => {
                    fs::write(out.join("QSYS/ALIAS"), []).unwrap();
                    xattr::set(
                        out.join("QSYS/ALIAS"),
                        crate::object::L400_ID_ATTR,
                        queue.object_id.as_bytes(),
                    )
                    .unwrap();
                }
                3 => {
                    fs::create_dir(out.join(".catalog-pending")).unwrap();
                    fs::write(out.join(".catalog-pending/marker"), b"unique pending").unwrap();
                }
                _ => std::os::unix::fs::symlink(root.join(queue.spec()), out.join(queue.spec()))
                    .unwrap(),
            }
            assert!(restore_with_queues(&out, &input, &info.sha256).is_err());
            assert!(!out.join(".spool").exists());
            if fault < 4 {
                assert!(!out.join(queue.spec()).exists());
            }
            if fault == 3 {
                assert_eq!(
                    fs::read(out.join(".catalog-pending/marker")).unwrap(),
                    b"unique pending"
                );
            }
        }
    }
    #[test]
    fn queue_recovery_rejects_nonprivate_nonempty_or_noncanonical_captured_carriers() {
        let (base, root, store, queue, _) = fixture_catalog(true);
        drop(store);
        let input = base.path().join("backup.json");
        capture(&root, &input).unwrap();
        for fault in 0..4 {
            let container = tempfile::tempdir().unwrap();
            let out = target(container.path(), &root);
            fs::remove_file(out.join(queue.spec())).unwrap();
            let (bad, hash) = changed(base.path(), &input, |v| {
                let e = &mut v["catalog"][1];
                match fault {
                    0 => e["mode"] = 0o644.into(),
                    1 => e["content"] = digest(b"uncaptured bytes").into(),
                    2 => {
                        e["attributes"]
                            .as_object_mut()
                            .unwrap()
                            .remove(crate::object::L400_OWNER_ATTR);
                    }
                    _ => {
                        e["attributes"][crate::object::L400_OBJATTR_ATTR] =
                            serde_json::json!(b"MSGQ".to_vec())
                    }
                }
            });
            assert!(restore_with_queues(&out, &bad, &hash).is_err());
            assert!(!out.join(queue.spec()).exists());
            assert!(!out.join(".spool").exists());
            assert_eq!(
                fs::read_dir(out.join(".catalog-pending"))
                    .map(|v| v.count())
                    .unwrap_or(0),
                0
            );
        }
    }
    #[test]
    fn pending_catalog_blocks_capture_and_restore_without_reconciliation() {
        let (base, root, store, _, _) = fixture();
        drop(store);
        let input = base.path().join("backup.json");
        let info = capture(&root, &input).unwrap();
        let target = target(base.path(), &root);
        let before = fs::read(root.join(".spool/state.json")).unwrap();
        for directory in [&root, &target] {
            fs::create_dir(directory.join(".catalog-pending")).unwrap();
            fs::write(
                directory.join(".catalog-pending/marker"),
                b"preserve pending",
            )
            .unwrap();
        }
        assert!(capture(&root, &base.path().join("blocked.json")).is_err());
        assert!(restore(&target, &input, &info.sha256).is_err());
        assert!(!base.path().join("blocked.json").exists());
        assert!(!target.join(".spool").exists());
        assert_eq!(fs::read(root.join(".spool/state.json")).unwrap(), before);
        for directory in [&root, &target] {
            assert_eq!(
                fs::read(directory.join(".catalog-pending/marker")).unwrap(),
                b"preserve pending"
            );
        }
    }
    #[test]
    fn capture_final_boundary_preserves_changed_backup_replaced_names_pending_and_collision() {
        for fault in 0..5 {
            let (base, root, store, _, _) = fixture();
            drop(store);
            let before = fs::read(root.join(".spool/state.json")).unwrap();
            let output = base.path().join("backup.json");
            let mut temporary = None;
            let result = capture_inner(&root, &output, |stage| {
                temporary = Some(stage.to_path_buf());
                match fault {
                    0 => fs::write(stage, b"preserve changed backup")?,
                    1 => {
                        fs::rename(stage, base.path().join(".held-backup"))?;
                        fs::write(stage, b"preserve replacement")?;
                    }
                    2 => {
                        fs::create_dir(root.join(".catalog-pending"))?;
                        fs::write(root.join(".catalog-pending/marker"), b"pending")?;
                    }
                    3 => fs::write(&output, b"preserve collision")?,
                    _ => {
                        fs::rename(root.join(".spool"), root.join(".held-spool"))?;
                        fs::create_dir(root.join(".spool"))?;
                        fs::write(
                            root.join(".spool/UNIQUE"),
                            b"preserve replacement directory",
                        )?;
                    }
                }
                Ok(())
            });
            assert!(
                result
                    .unwrap_err()
                    .to_string()
                    .contains("staging preserved")
            );
            assert!(temporary.as_ref().unwrap().exists());
            if fault == 3 {
                assert_eq!(fs::read(&output).unwrap(), b"preserve collision");
            } else {
                assert!(!output.exists());
            }
            if fault == 1 {
                assert_eq!(
                    fs::read(temporary.unwrap()).unwrap(),
                    b"preserve replacement"
                );
                assert!(base.path().join(".held-backup").exists());
            }
            let original = if fault == 4 {
                root.join(".held-spool/state.json")
            } else {
                root.join(".spool/state.json")
            };
            assert_eq!(fs::read(original).unwrap(), before);
        }
    }
    #[test]
    fn restore_final_boundary_preserves_payload_intruders_pending_replaced_names_and_collision() {
        let (base, root, store, _, _) = fixture();
        drop(store);
        let input = base.path().join("backup.json");
        let saved = capture(&root, &input).unwrap();
        for fault in 0..7 {
            let out = tempfile::tempdir().unwrap();
            let target = target(out.path(), &root);
            let mut temporary = None;
            let result = restore_inner(&target, &input, &saved.sha256, |stage| {
                temporary = Some(stage.to_path_buf());
                match fault {
                    0 => fs::write(stage.join("state.json"), b"preserve changed state")?,
                    1 => fs::write(stage.join("UNIQUE"), b"preserve intruder")?,
                    2 => {
                        fs::rename(stage.join("state.json"), stage.join(".held-state"))?;
                        fs::write(stage.join("state.json"), b"preserve replacement state")?;
                    }
                    3 => {
                        fs::rename(stage, target.join(".held-restore"))?;
                        fs::create_dir(stage)?;
                        fs::write(stage.join("UNIQUE"), b"preserve replacement stage")?;
                    }
                    4 => xattr::set(
                        target.join("QSYS/OUT"),
                        "user.l400.text",
                        b"changed catalog",
                    )?,
                    5 => {
                        fs::create_dir(target.join(".catalog-pending"))?;
                        fs::write(target.join(".catalog-pending/marker"), b"pending")?;
                    }
                    _ => {
                        fs::create_dir(target.join(".spool"))?;
                        fs::write(target.join(".spool/UNIQUE"), b"preserve destination")?;
                    }
                }
                Ok(())
            });
            assert!(
                result
                    .unwrap_err()
                    .to_string()
                    .contains("staging preserved")
            );
            let stage = temporary.unwrap();
            assert!(stage.exists());
            if fault == 6 {
                assert_eq!(
                    fs::read(target.join(".spool/UNIQUE")).unwrap(),
                    b"preserve destination"
                );
            } else {
                assert!(!target.join(".spool").exists());
            }
            if fault == 1 {
                assert_eq!(
                    fs::read(stage.join("UNIQUE")).unwrap(),
                    b"preserve intruder"
                );
            }
            if fault == 2 {
                assert!(stage.join(".held-state").exists());
            }
            if fault == 3 {
                assert!(target.join(".held-restore/state.json").exists());
            }
        }
    }
    #[test]
    fn valid_but_changed_claim_counter_cannot_publish_under_original_component_summary() {
        let (base, root, store, _, _) = fixture();
        drop(store);
        let output = base.path().join("refused.json");
        let result = capture_inner(&root, &output, |stage| {
            let mut p: Package = serde_json::from_slice(&fs::read(stage)?).map_err(invalid)?;
            p.state.next_claim += 1;
            quiescent(&p.state)?;
            fs::write(stage, serde_json::to_vec(&p).map_err(invalid)?)
        });
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("staging preserved")
        );
        assert!(!output.exists());
        let input = base.path().join("backup.json");
        let saved = capture(&root, &input).unwrap();
        let target = target(base.path(), &root);
        let result = restore_inner(&target, &input, &saved.sha256, |stage| {
            let path = stage.join("state.json");
            let mut state: Snapshot = serde_json::from_slice(&fs::read(&path)?).map_err(invalid)?;
            state.next_claim += 1;
            quiescent(&state)?;
            fs::write(path, serde_json::to_vec(&state).map_err(invalid)?)
        });
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("staging preserved")
        );
        assert!(!target.join(".spool").exists());
    }
    #[test]
    fn quiescent_round_trip_preserves_history_counters_origin_and_no_replay() {
        let (b, root, s, _, _) = fixture();
        let original = fs::read(root.join(".spool/state.json")).unwrap();
        let saved = s.state.clone();
        drop(s);
        let input = b.path().join("backup.json");
        let info = capture(&root, &input).unwrap();
        assert_eq!((info.files, info.writers, info.queues), (3, 1, 1));
        assert_eq!(fs::read(root.join(".spool/state.json")).unwrap(), original);
        verify(&input, &info.sha256).unwrap();
        let target = target(b.path(), &root);
        restore(&target, &input, &info.sha256).unwrap();
        let mut restored = Store::open(&target.join(".spool")).unwrap();
        let mut logical = restored.state.clone();
        assert_ne!(logical.inode, saved.inode);
        logical.inode = saved.inode;
        logical.device = saved.device;
        assert_eq!(
            serde_json::to_value(&logical).unwrap(),
            serde_json::to_value(&saved).unwrap()
        );
        restored.start_writer("W1").unwrap();
        let (claim, _) = restored.claim("W1").unwrap().unwrap();
        assert_eq!((claim.spool, claim.number), (2, 2));
        assert_eq!(restored.file(1).unwrap().state, State::Delivered);
        assert_eq!(restored.file(3).unwrap().state, State::Held);
        assert!(!target.join(".spool/synthetic-output").exists());
        assert!(restore(&target, &input, &info.sha256).is_err());
        assert_eq!(fs::read(root.join(".spool/state.json")).unwrap(), original);
    }
    #[test]
    fn capture_rejects_live_leases_running_or_unknown_claim_without_reconciliation() {
        let (b, root, mut s, _, _) = fixture();
        let input = b.path().join("backup.json");
        assert!(capture(&root, &input).is_err()); // independent spool lease
        s.start_writer("W1").unwrap();
        s.claim("W1").unwrap().unwrap();
        let bytes = fs::read(root.join(".spool/state.json")).unwrap();
        drop(s);
        assert!(capture(&root, &input).is_err());
        assert_eq!(fs::read(root.join(".spool/state.json")).unwrap(), bytes);
        assert!(!input.exists());
        let mut reopened = Store::open(&root.join(".spool")).unwrap();
        assert_eq!(
            reopened.writers().unwrap()[0].state,
            WriterState::Interrupted
        );
        reopened.reconcile("W1", None).unwrap();
        drop(reopened);
        let lease = crate::service::lock_catalog_root(&root).unwrap();
        assert!(capture(&root, &input).is_err());
        drop(lease);
        capture(&root, &input).unwrap();
    }
    #[test]
    fn reviewed_hash_schema_identity_and_catalog_proofs_fail_closed() {
        let (b, root, s, _, _) = fixture();
        drop(s);
        let input = b.path().join("backup.json");
        let info = capture(&root, &input).unwrap();
        assert!(verify(&input, &"0".repeat(64)).is_err());
        let changes: Vec<fn(&mut serde_json::Value)> = vec![
            |v| v["format"] = 2.into(),
            |v| v["extra"] = true.into(),
            |v| v["state"]["next"] = 1.into(),
            |v| v["state"]["files"][0]["content"] = "corrupt".into(),
            |v| v["state"]["writers"][0]["state"] = "Running".into(),
            |v| v["identity"]["boot"] = "foreign".into(),
            |v| v["identity"]["uid_map"] = "0 0 4294967295".into(),
            |v| {
                v["catalog"][1]["attributes"][crate::object::L400_ID_ATTR] =
                    serde_json::json!([98, 97, 100])
            },
            |v| v["catalog"][1]["path"] = "../../outside".into(),
        ];
        for change in changes {
            let (p, hash) = changed(b.path(), &input, change);
            assert!(verify(&p, &hash).is_err());
        }
        let target = target(b.path(), &root);
        xattr::set(target.join("QSYS/OUT"), "user.l400.auth", b"changed").unwrap();
        assert!(restore(&target, &input, &info.sha256).is_err());
        assert!(!target.join(".spool").exists());
        assert!(!fs::read_dir(&target).unwrap().any(|e| {
            e.unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".spool-restore-")
        }));
    }
    #[test]
    fn unsafe_files_and_existing_targets_never_overwrite_history() {
        let (b, root, s, _, _) = fixture();
        drop(s);
        let input = b.path().join("backup.json");
        let info = capture(&root, &input).unwrap();
        let bytes = fs::read(&input).unwrap();
        assert!(capture(&root, &input).is_err());
        assert_eq!(fs::read(&input).unwrap(), bytes);
        let linked = b.path().join("link.json");
        fs::hard_link(&input, &linked).unwrap();
        assert!(verify(&input, &info.sha256).is_err());
        fs::remove_file(linked).unwrap();
        fs::set_permissions(&input, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(verify(&input, &info.sha256).is_err());
        fs::set_permissions(&input, fs::Permissions::from_mode(0o600)).unwrap();
        let target = target(b.path(), &root);
        std::os::unix::fs::symlink(root.join(".spool"), target.join(".spool")).unwrap();
        assert!(restore(&target, &input, &info.sha256).is_err());
        assert_eq!(
            fs::read(root.join(".spool/state.json")).unwrap(),
            serde_json::to_vec(
                &serde_json::from_slice::<Snapshot>(
                    &fs::read(root.join(".spool/state.json")).unwrap()
                )
                .unwrap()
            )
            .unwrap()
        );
        fs::remove_file(target.join(".spool")).unwrap();
        let lease = crate::service::lock_catalog_root(&target).unwrap();
        assert!(restore(&target, &input, &info.sha256).is_err());
        drop(lease);
        restore(&target, &input, &info.sha256).unwrap();
        let before = fs::read(target.join(".spool/state.json")).unwrap();
        assert!(restore(&target, &input, &info.sha256).is_err());
        assert_eq!(fs::read(target.join(".spool/state.json")).unwrap(), before);
    }
    #[test]
    fn ordinary_copied_snapshot_still_rejects_foreign_physical_anchor() {
        let (b, root, s, _, _) = fixture();
        drop(s);
        let target = target(b.path(), &root);
        fs::DirBuilder::new()
            .mode(0o700)
            .create(target.join(".spool"))
            .unwrap();
        fs::copy(
            root.join(".spool/state.json"),
            target.join(".spool/state.json"),
        )
        .unwrap();
        assert!(Store::open(&target.join(".spool")).is_err());
    }
    #[test]
    fn no_replace_publication_preserves_competing_unique_target() {
        let b = tempfile::tempdir().unwrap();
        let a = b.path().join("stage");
        let t = b.path().join("target");
        fs::create_dir(&a).unwrap();
        fs::create_dir(&t).unwrap();
        fs::write(t.join("unique"), "preserve").unwrap();
        assert!(publish(&a, &t).is_err());
        assert!(a.is_dir());
        assert_eq!(fs::read(t.join("unique")).unwrap(), b"preserve");
    }
    #[test]
    fn catalog_authority_acl_numeric_subjects_and_unbound_profiles_are_observed() {
        let (b, root, s, _, _) = fixture();
        drop(s);
        xattr::set(
            root.join("QSYS/OUT"),
            crate::auth::L400_AUTH_ATTR,
            b"UID:0:*USE,GID:0:*USE,UNBOUNDXYZ:*USE",
        )
        .unwrap();
        let input = b.path().join("backup.json");
        let info = capture(&root, &input).unwrap();
        let (mut p, _) = load(&input, &info.sha256).unwrap();
        let (uids, gids, profiles) = catalog_subjects(&p.catalog).unwrap();
        assert!(uids.contains(&0) && gids.contains(&0) && profiles.contains("UNBOUNDXYZ"));
        assert!(p.profile_bindings.contains(&("UNBOUNDXYZ".into(), None)));
        let observed = serde_json::to_value(&p.identity).unwrap();
        assert!(
            observed["users"]
                .as_array()
                .unwrap()
                .iter()
                .any(|u| u["uid"] == 0)
        );
        assert!(
            observed["groups"]
                .as_array()
                .unwrap()
                .iter()
                .any(|g| g[0] == 0)
        );
        let (bad, hash) = changed(b.path(), &input, |v| {
            v["profile_bindings"] = serde_json::json!([])
        });
        assert!(verify(&bad, &hash).is_err());
        // Pure byte-format ACL fixture, not a real foreign-UID filesystem test.
        let mut acl = 2u32.to_le_bytes().to_vec();
        for (tag, id) in [(2u16, 10001u32), (8, 10002)] {
            acl.extend(tag.to_le_bytes());
            acl.extend(4u16.to_le_bytes());
            acl.extend(id.to_le_bytes());
        }
        p.catalog[0]
            .attributes
            .insert("system.posix_acl_access".into(), acl);
        let (uids, gids, _) = catalog_subjects(&p.catalog).unwrap();
        assert!(uids.contains(&10001) && gids.contains(&10002));
        p.catalog[0]
            .attributes
            .insert("system.posix_acl_access".into(), vec![1]);
        assert!(catalog_subjects(&p.catalog).is_err());
    }
}
