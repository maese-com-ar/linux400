//! Quiescent spool component backup. No filesystem checkpoint, external effect
//! backup, identity remapping, writer replay or coordinated database recovery.
use super::*;
use crate::postgres::backup::{Identity, identity};
use std::{collections::BTreeMap, ffi::CString, io::Write, os::unix::ffi::OsStrExt};
use xattr::FileExt;

const MAX_PACKAGE: u64 = 24 * 1024 * 1024;
const MAX_ATTRIBUTES: usize = 1024 * 1024;

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CatalogEntry {
    path: String,
    directory: bool,
    uid: u32,
    gid: u32,
    mode: u32,
    attributes: BTreeMap<String, Vec<u8>>,
    content: Option<String>,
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
    crate::persistence::read_bounded(f, limit)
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
    let mut result = vec![];
    let mut total = 0;
    for (path, directory) in paths(s) {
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
type ProfileBindings = Vec<(String, Option<(u32, u32)>)>;
type Subjects = (BTreeSet<u32>, BTreeSet<u32>, BTreeSet<String>);
fn catalog_subjects(c: &[CatalogEntry]) -> io::Result<Subjects> {
    let mut uids = BTreeSet::new();
    let mut gids = BTreeSet::new();
    let mut profiles = BTreeSet::new();
    for e in c {
        uids.insert(e.uid);
        gids.insert(e.gid);
        if let Some(raw) = e.attributes.get(crate::object::L400_OWNER_UID_ATTR) {
            uids.insert(
                std::str::from_utf8(raw)
                    .map_err(invalid)?
                    .parse()
                    .map_err(invalid)?,
            );
        }
        if let Some(raw) = e.attributes.get(crate::object::L400_OWNER_ATTR) {
            let profile = std::str::from_utf8(raw).map_err(invalid)?;
            name(profile)?;
            profiles.insert(profile.into());
        }
        if let Some(raw) = e.attributes.get(crate::auth::L400_AUTH_ATTR) {
            let text = std::str::from_utf8(raw).map_err(invalid)?;
            for entry in text.split(',').filter(|v| !v.is_empty()) {
                let (subject, permission) = entry
                    .rsplit_once(':')
                    .ok_or_else(|| invalid("Invalid catalog authority projection"))?;
                permission
                    .parse::<crate::auth::L400Authority>()
                    .map_err(invalid)?;
                if let Some(uid) = subject.strip_prefix("UID:") {
                    uids.insert(uid.parse().map_err(invalid)?);
                } else if let Some(gid) = subject.strip_prefix("GID:") {
                    gids.insert(gid.parse().map_err(invalid)?);
                } else if subject != "*PUBLIC" {
                    name(subject)?;
                    profiles.insert(subject.into());
                }
            }
        }
        for key in ["system.posix_acl_access", "system.posix_acl_default"] {
            if let Some(raw) = e.attributes.get(key) {
                if raw.len() < 4 || (raw.len() - 4) % 8 != 0 || raw[..4] != 2u32.to_le_bytes() {
                    return Err(invalid("Unsupported POSIX ACL identity encoding"));
                }
                for entry in raw[4..].as_chunks::<8>().0 {
                    let tag = u16::from_le_bytes(entry[..2].try_into().unwrap());
                    let permission = u16::from_le_bytes(entry[2..4].try_into().unwrap());
                    let id = u32::from_le_bytes(entry[4..].try_into().unwrap());
                    if permission > 7 {
                        return Err(invalid("Invalid POSIX ACL permissions"));
                    }
                    match tag {
                        2 if id != u32::MAX => {
                            uids.insert(id);
                        }
                        8 if id != u32::MAX => {
                            gids.insert(id);
                        }
                        1 | 4 | 16 | 32 if id == u32::MAX => {}
                        _ => return Err(invalid("Invalid POSIX ACL subject")),
                    }
                }
            }
        }
    }
    if uids.len() > 4096 || gids.len() > 4096 || profiles.len() > 4096 {
        return Err(invalid("Component authority identity capacity exceeded"));
    }
    Ok((uids, gids, profiles))
}
fn observed_identity(s: &Snapshot, c: &[CatalogEntry]) -> io::Result<(Identity, ProfileBindings)> {
    let (mut uids, mut gids, profiles) = catalog_subjects(c)?;
    uids.insert(unsafe { libc::geteuid() });
    gids.insert(unsafe { libc::getegid() });
    for f in &s.files {
        uids.insert(f.source.uid);
    }
    for w in &s.writers {
        uids.insert(w.owner.uid);
    }
    let mut bindings = vec![];
    for profile in profiles {
        let account = crate::identity::named_account(&profile)?;
        if let Some((uid, gid)) = account {
            uids.insert(uid);
            gids.insert(gid);
        }
        bindings.push((profile, account));
    }
    Ok((
        identity(
            &uids.into_iter().collect::<Vec<_>>(),
            &gids.into_iter().collect::<Vec<_>>(),
        )
        .map_err(invalid)?,
        bindings,
    ))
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
    let _root_dir = private_dir(root)?;
    let _root_lease = crate::service::lock_catalog_root(root)?;
    let dir = root.join(".spool");
    private_dir(&dir)?;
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
    let mut staged = tempfile::NamedTempFile::new_in(parent)?;
    staged.write_all(&b)?;
    staged.as_file().sync_all()?;
    if read_private(&dir.join("state.json"), MAX_BYTES)? != original
        || catalog(root, &p.state)? != p.catalog
        || !identity_matches(&p)?
    {
        return Err(invalid("Source changed before component publication"));
    }
    publish(staged.path(), output)?;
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
        libc::renameat2(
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
/// strict. Catalog/history/identities are never manufactured or overwritten.
pub fn restore(root: &Path, input: &Path, expected: &str) -> io::Result<Summary> {
    let (mut p, result) = load(input, expected)?;
    let root_dir = private_dir(root)?;
    let _root_lease = crate::service::lock_catalog_root(root)?;
    let target = root.join(".spool");
    match fs::symlink_metadata(&target) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        _ => {
            return Err(invalid(
                "Restore requires absent .spool; never overwrite or adopt history",
            ));
        }
    }
    if catalog(root, &p.state)? != p.catalog {
        return Err(invalid(
            "Restore requires independently restored identical OUTQ/library catalog",
        ));
    }
    let stage = tempfile::Builder::new()
        .prefix(".spool-restore-")
        .tempdir_in(root)?;
    let m = stage.path().metadata()?;
    p.state.device = m.dev();
    p.state.inode = m.ino();
    Store::validate_anchored(&p.state, m.dev(), m.ino())?;
    let bytes = serde_json::to_vec(&p.state).map_err(invalid)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(invalid("Restored spool snapshot capacity exceeded"));
    }
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(stage.path().join("state.json"))?;
    f.write_all(&bytes)?;
    f.sync_all()?;
    private_dir(stage.path())?.sync_all()?;
    if catalog(root, &p.state)? != p.catalog || !identity_matches(&p)? {
        return Err(invalid(
            "Restore catalog/identity changed before publication",
        ));
    }
    publish(stage.path(), &target)?;
    // TempDir's original path no longer exists. Forget its cleanup obligation:
    // the now-published target is unique durable state, even on sync failure.
    let _published = stage.keep();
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
        let base = tempfile::tempdir().unwrap();
        let root = base.path().join("source");
        fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
        fs::create_dir(root.join("QSYS")).unwrap();
        xattr::set(root.join("QSYS"), "user.l400.objtype", b"*LIB").unwrap();
        let q = QueueRef {
            object_id: "synthetic-queue-one".into(),
            library: "QSYS".into(),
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
        fs::create_dir(root.join("QSYS")).unwrap();
        fs::copy(source.join("QSYS/OUT"), root.join("QSYS/OUT")).unwrap();
        for n in ["QSYS", "QSYS/OUT"] {
            fs::set_permissions(
                root.join(n),
                fs::metadata(source.join(n)).unwrap().permissions(),
            )
            .unwrap();
            for a in xattr::list(source.join(n)).unwrap() {
                xattr::set(
                    root.join(n),
                    &a,
                    &xattr::get(source.join(n), &a).unwrap().unwrap(),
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
