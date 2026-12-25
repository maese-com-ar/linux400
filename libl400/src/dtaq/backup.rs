//! One quiescent sled DTAQ with its allocator. Offline callers take the root
//! lease. The service holds that lease and fences the catalog during selection.
//! Neither path replays entries or attempts to snapshot other databases.
pub(crate) mod online;
use crate::component_backup::{CatalogEntry, ProfileBindings, observed_identity};
use crate::postgres::backup::Identity;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::CString,
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{
            ffi::OsStrExt,
            fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
        },
    },
    path::{Path, PathBuf},
};
use xattr::FileExt;

const MAGIC: &[u8; 8] = b"L4DTAQ1\n";
const MAX_MANIFEST: u64 = 1024 * 1024;
const MAX_PHYSICAL: u64 = 64 * 1024 * 1024;
const MAX_FILES: usize = 128;
const MAX_ENTRIES: usize = 4096;
const MAX_LOGICAL: u64 = 8 * 1024 * 1024;
const CONFIG: &[u8] = b"segment_size: 524288\nuse_compression: false\nversion: 0.34\n";
// CRC32 of the single supported prefix, serialized little-endian by sled.
// Sled0.34.7 itself only warns on a configuration CRC mismatch.
const CONFIG_CRC: &[u8; 4] = &[0x76, 0x19, 0x51, 0xc1];

fn invalid(s: impl ToString) -> io::Error {
    io::Error::other(s.to_string())
}
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn digest_valid(s: &str) -> bool {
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
        if cfg!(target_endian = "little") {
            "le"
        } else {
            "be"
        }
    )
}
fn qualified(value: &str) -> io::Result<(&str, &str)> {
    let (library, queue) = value
        .split_once('/')
        .ok_or_else(|| invalid("Qualified LIB/DTAQ required"))?;
    for part in [library, queue] {
        crate::object::validate_object_name(part).map_err(invalid)?;
        if part != part.to_ascii_uppercase() {
            return Err(invalid("Canonical uppercase qualified DTAQ required"));
        }
    }
    Ok((library, queue))
}
fn fd_path(file: &File) -> PathBuf {
    PathBuf::from(format!("/proc/self/fd/{}", file.as_raw_fd()))
}
fn child(dir: &File, name: &str, directory: bool) -> io::Result<File> {
    if name.is_empty() || name.contains('/') || matches!(name, "." | "..") {
        return Err(invalid("Plain component name required"));
    }
    let name = CString::new(name).map_err(invalid)?;
    let flags = libc::O_RDONLY
        | libc::O_CLOEXEC
        | libc::O_NONBLOCK
        | libc::O_NOFOLLOW
        | if directory { libc::O_DIRECTORY } else { 0 };
    let fd = unsafe { libc::openat(dir.as_raw_fd(), name.as_ptr(), flags) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    let f = unsafe { File::from_raw_fd(fd) };
    let m = f.metadata()?;
    if m.is_dir() != directory || (!directory && (!m.is_file() || m.nlink() != 1)) {
        return Err(invalid("Unsafe component file type or link"));
    }
    Ok(f)
}
fn private_dir(path: &Path) -> io::Result<File> {
    let f = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let m = f.metadata()?;
    if m.uid() != unsafe { libc::geteuid() } || m.mode() & 0o077 != 0 {
        return Err(invalid(
            "Private operator-owned component directory required",
        ));
    }
    Ok(f)
}
fn attributes(f: &File) -> io::Result<BTreeMap<String, Vec<u8>>> {
    let mut result = BTreeMap::new();
    let mut total = 0usize;
    for name in f.list_xattr()? {
        let name = name
            .to_str()
            .ok_or_else(|| invalid("Non-UTF8 component attribute"))?;
        let value = f
            .get_xattr(name)?
            .ok_or_else(|| invalid("Component attribute changed"))?;
        total += name.len() + value.len();
        if name == crate::auth::L400_AUTH_LIST_ATTR {
            return Err(invalid(
                "A linked queue requires a coordinated catalog backup",
            ));
        }
        if total > MAX_MANIFEST as usize || result.len() >= 128 {
            return Err(invalid("Component attribute capacity exceeded"));
        }
        result.insert(name.into(), value);
    }
    Ok(result)
}
fn catalog_entry(f: &File, path: String, expected: &[u8]) -> io::Result<CatalogEntry> {
    let m = f.metadata()?;
    let attrs = attributes(f)?;
    if !m.is_dir()
        || m.mode() & 0o7000 != 0
        || attrs.get("user.l400.objtype").map(Vec::as_slice) != Some(expected)
    {
        return Err(invalid("Component catalog directory type or mode differs"));
    }
    Ok(CatalogEntry {
        path,
        directory: true,
        uid: m.uid(),
        gid: m.gid(),
        mode: m.mode() & 0o7777,
        attributes: attrs,
        content: None,
    })
}
fn queue_layout(c: &CatalogEntry) -> io::Result<Option<usize>> {
    let attr = |key| c.attributes.get(key).map(Vec::as_slice);
    if attr(crate::storage::L400_STORAGE_BACKEND_ATTR) != Some(b"sled".as_slice()) {
        return Err(invalid("Only explicitly cataloged sled DTAQ supported"));
    }
    let id = attr(crate::object::L400_ID_ATTR).ok_or_else(|| invalid("Missing DTAQ object ID"))?;
    if id.len() != 32
        || !id
            .iter()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b))
    {
        return Err(invalid("Invalid DTAQ object ID"));
    }
    let length = attr(super::keyed::KEY_LENGTH)
        .map(|raw| -> io::Result<usize> {
            let text = std::str::from_utf8(raw).map_err(invalid)?;
            let n = text.parse::<usize>().map_err(invalid)?;
            if !(1..=256).contains(&n) || text != n.to_string() {
                return Err(invalid("Invalid canonical DTAQ key length"));
            }
            Ok(n)
        })
        .transpose()?;
    if attr(crate::storage::L400_DATA_FORMAT_VERSION_ATTR)
        != Some(if length.is_some() { b"2" } else { b"1" }.as_slice())
    {
        return Err(invalid("Only FIFO1/keyed2 DTAQ layout supported"));
    }
    super::limits::decode(attr(super::limits::ATTRIBUTE)).map_err(invalid)?;
    let capacity = super::capacity::decode(attr(super::capacity::ATTRIBUTE)).map_err(invalid)?;
    super::byte_capacity::decode(attr(super::byte_capacity::ATTRIBUTE), capacity)
        .map_err(invalid)?;
    Ok(length)
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Physical {
    path: String,
    directory: bool,
    mode: u32,
    bytes: u64,
    sha256: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
struct Stamp {
    dev: u64,
    ino: u64,
    len: u64,
    mode: u32,
    uid: u32,
    gid: u32,
    modified: (i64, i64),
    changed: (i64, i64),
}
fn stamp(m: &fs::Metadata) -> Stamp {
    Stamp {
        dev: m.dev(),
        ino: m.ino(),
        len: m.len(),
        mode: m.mode(),
        uid: m.uid(),
        gid: m.gid(),
        modified: (m.mtime(), m.mtime_nsec()),
        changed: (m.ctime(), m.ctime_nsec()),
    }
}
fn physical_file(dir: &File, path: &str, directory: bool) -> io::Result<File> {
    if let Some(name) = path.strip_prefix("blobs/") {
        child(&child(dir, "blobs", true)?, name, false)
    } else {
        child(dir, path, directory)
    }
}
fn physical_name(path: &str, directory: bool) -> bool {
    if directory {
        return path == "blobs";
    }
    if matches!(path, "db" | "conf") {
        return true;
    }
    if let Some(n) = path.strip_prefix("blobs/") {
        return n.parse::<i64>().is_ok_and(|v| v >= 0 && v.to_string() == n);
    }
    path.strip_prefix("snap.").is_some_and(|n| {
        n.len() == 16
            && n.bytes()
                .all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(&b))
    })
}
fn stream_hash(mut input: impl Read, mut output: impl Write, bytes: u64) -> io::Result<String> {
    let mut hash = Sha256::new();
    let mut remaining = bytes;
    let mut b = [0u8; 65536];
    while remaining > 0 {
        let take = usize::try_from(remaining.min(b.len() as u64)).unwrap();
        input.read_exact(&mut b[..take])?;
        hash.update(&b[..take]);
        output.write_all(&b[..take])?;
        remaining -= take as u64;
    }
    Ok(hex(&hash.finalize()))
}
fn inventory(dir: &File) -> io::Result<Vec<(Physical, Stamp)>> {
    let mut paths = BTreeMap::new();
    for entry in fs::read_dir(fd_path(dir))? {
        let name = entry?
            .file_name()
            .into_string()
            .map_err(|_| invalid("Non-UTF8 physical DTAQ path"))?;
        let directory = name == "blobs";
        if !physical_name(&name, directory) {
            return Err(invalid("Unknown or in-progress physical DTAQ file"));
        }
        paths.insert(name.clone(), directory);
        if directory {
            let blobs = child(dir, &name, true)?;
            for entry in fs::read_dir(fd_path(&blobs))? {
                let n = entry?
                    .file_name()
                    .into_string()
                    .map_err(|_| invalid("Non-UTF8 blob name"))?;
                let path = format!("blobs/{n}");
                if !physical_name(&path, false) {
                    return Err(invalid("Invalid physical blob name"));
                }
                paths.insert(path, false);
                if paths.len() > MAX_FILES {
                    return Err(invalid("DTAQ physical file capacity exceeded"));
                }
            }
        }
        if paths.len() > MAX_FILES {
            return Err(invalid("DTAQ physical file capacity exceeded"));
        }
    }
    if !["db", "conf", "blobs"]
        .iter()
        .all(|p| paths.contains_key(*p))
    {
        return Err(invalid("Incomplete physical DTAQ inventory"));
    }
    let mut result = vec![];
    let mut total = 0u64;
    for (path, directory) in paths {
        let mut f = physical_file(dir, &path, directory)?;
        let before = stamp(&f.metadata()?);
        if before.uid != unsafe { libc::geteuid() }
            || before.gid != unsafe { libc::getegid() }
            || before.mode & 0o7000 != 0
            || f.list_xattr()?.next().is_some()
        {
            return Err(invalid(
                "Unsupported physical file ownership, mode or attributes",
            ));
        }
        let bytes = if directory { 0 } else { before.len };
        total = total
            .checked_add(bytes)
            .ok_or_else(|| invalid("Physical byte overflow"))?;
        if total > MAX_PHYSICAL {
            return Err(invalid("DTAQ physical byte capacity exceeded"));
        }
        let sha256 = if directory {
            None
        } else {
            Some(stream_hash(&mut f, io::sink(), bytes)?)
        };
        if stamp(&f.metadata()?) != before {
            return Err(invalid("Physical file changed during read"));
        }
        result.push((
            Physical {
                path,
                directory,
                mode: before.mode & 0o777,
                bytes,
                sha256,
            },
            before,
        ));
    }
    Ok(result)
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Logical {
    key_length: Option<usize>,
    entries: usize,
    payload_bytes: u64,
    sha256: String,
}
fn logical(
    path: &Path,
    key_length: Option<usize>,
    maximum: Option<usize>,
    capacity: Option<usize>,
    byte_capacity: Option<usize>,
) -> io::Result<Logical> {
    let conf = fs::read(path.join("conf"))?;
    if conf.len() != CONFIG.len() + 4 || !conf.starts_with(CONFIG) {
        return Err(invalid(
            "Unsupported nondefault sled physical configuration",
        ));
    }
    if &conf[CONFIG.len()..] != CONFIG_CRC {
        return Err(invalid(
            "DTAQ physical configuration CRC differs; no repair",
        ));
    }
    let db = sled::Config::default()
        .path(path)
        .cache_capacity(8 * 1024 * 1024)
        .flush_every_ms(None)
        .open()
        .map_err(invalid)?;
    let mut names = db
        .tree_names()
        .iter()
        .map(|n| n.to_vec())
        .collect::<Vec<_>>();
    names.sort();
    let mut expected = vec![b"DTAQ".to_vec(), b"__sled__default".to_vec()];
    expected.sort();
    if names != expected || !db.is_empty() {
        return Err(invalid("Unexpected DTAQ physical tree inventory"));
    }
    let tree = db.open_tree("DTAQ").map_err(invalid)?;
    let mut entries = 0;
    let mut payload_bytes = 0u64;
    let mut live_payload_bytes = 0usize;
    let mut hash = Sha256::new();
    let mut sequences = BTreeSet::new();
    for row in tree.iter() {
        let (key, value) = row.map_err(invalid)?;
        let prefix = key_length.unwrap_or(0);
        if key.len() != prefix + 8
            || value.len() > 1024 * 1024
            || maximum.is_some_and(|n| value.len() > n)
            || (key_length.is_some() && (value.is_empty() || value.len() > 64512))
        {
            return Err(invalid("Corrupt or oversized DTAQ entry"));
        }
        let sequence = u64::from_be_bytes(key[prefix..].try_into().unwrap());
        if !sequences.insert(sequence) {
            return Err(invalid("Duplicate physical DTAQ sequence"));
        }
        entries += 1;
        live_payload_bytes = live_payload_bytes
            .checked_add(value.len())
            .ok_or_else(|| invalid("Live payload byte overflow"))?;
        payload_bytes = payload_bytes
            .checked_add((key.len() + value.len()) as u64)
            .ok_or_else(|| invalid("Logical byte overflow"))?;
        if entries > MAX_ENTRIES
            || capacity.is_some_and(|n| entries > n)
            || byte_capacity.is_some_and(|n| live_payload_bytes > n)
            || payload_bytes > MAX_LOGICAL
        {
            return Err(invalid("DTAQ logical validation capacity exceeded"));
        }
        hash.update((key.len() as u64).to_be_bytes());
        hash.update(&key);
        hash.update((value.len() as u64).to_be_bytes());
        hash.update(&value);
    }
    // Advancing only a private validation copy is safer than importing a
    // counter that could overwrite a retained FIFO or keyed sequence.
    let next = db.generate_id().map_err(invalid)?;
    if sequences.last().is_some_and(|last| *last >= next) {
        return Err(invalid(
            "DTAQ allocator could reuse a retained sequence; no repair",
        ));
    }
    db.flush().map_err(invalid)?;
    drop(tree);
    drop(db);
    Ok(Logical {
        key_length,
        entries,
        payload_bytes,
        sha256: hex(&hash.finalize()),
    })
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    format: u32,
    engine: String,
    platform: String,
    queue: String,
    identity: Identity,
    profile_bindings: ProfileBindings,
    catalog: Vec<CatalogEntry>,
    files: Vec<Physical>,
    logical: Logical,
}
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Summary {
    pub sha256: String,
    pub queue: String,
    pub files: usize,
    pub physical_bytes: u64,
    pub entries: usize,
    pub logical_bytes: u64,
    pub key_length: Option<usize>,
    pub logical_sha256: String,
}
fn summary(m: &Manifest, sha256: String) -> Summary {
    Summary {
        sha256,
        queue: m.queue.clone(),
        files: m.files.iter().filter(|f| !f.directory).count(),
        physical_bytes: m.files.iter().map(|f| f.bytes).sum(),
        entries: m.logical.entries,
        logical_bytes: m.logical.payload_bytes,
        key_length: m.logical.key_length,
        logical_sha256: m.logical.sha256.clone(),
    }
}
fn validate(m: &Manifest) -> io::Result<()> {
    let (library, _) = qualified(&m.queue)?;
    if m.format != 1 || m.engine != "sled-0.34.7-default" || m.platform != platform() {
        return Err(invalid("Unsupported DTAQ component format/engine/platform"));
    }
    if m.catalog.len() != 2 {
        return Err(invalid("DTAQ catalog inventory differs"));
    }
    let mut attrs = 0usize;
    for (entry, path, kind) in [
        (&m.catalog[0], library, b"*LIB".as_slice()),
        (&m.catalog[1], m.queue.as_str(), b"*DTAQ".as_slice()),
    ] {
        if entry.path != path
            || !entry.directory
            || entry.content.is_some()
            || entry.mode & !0o777 != 0
            || entry.attributes.len() > 128
            || entry.attributes.get("user.l400.objtype").map(Vec::as_slice) != Some(kind)
        {
            return Err(invalid("Invalid DTAQ catalog entry"));
        }
        for (n, v) in &entry.attributes {
            attrs += n.len() + v.len();
            if n.is_empty()
                || n.len() > 255
                || n.contains('\0')
                || v.len() > 65536
                || attrs > MAX_MANIFEST as usize
            {
                return Err(invalid("Invalid DTAQ catalog attributes"));
            }
        }
    }
    if m.catalog[1].uid != unsafe { libc::geteuid() }
        || m.catalog[1].gid != unsafe { libc::getegid() }
    {
        return Err(invalid(
            "DTAQ restore requires current physical operator identity",
        ));
    }
    if queue_layout(&m.catalog[1])? != m.logical.key_length {
        return Err(invalid("DTAQ logical layout differs"));
    }
    if m.files.len() > MAX_FILES
        || !m.files.windows(2).all(|p| p[0].path < p[1].path)
        || !["db", "conf", "blobs"]
            .iter()
            .all(|p| m.files.iter().any(|f| f.path == *p))
    {
        return Err(invalid("Invalid DTAQ physical inventory"));
    }
    let mut bytes = 0u64;
    for f in &m.files {
        bytes = bytes
            .checked_add(f.bytes)
            .ok_or_else(|| invalid("Physical size overflow"))?;
        if !physical_name(&f.path, f.directory)
            || f.mode & !0o777 != 0
            || (f.directory && (f.bytes != 0 || f.sha256.is_some()))
            || (!f.directory && !f.sha256.as_deref().is_some_and(digest_valid))
            || bytes > MAX_PHYSICAL
        {
            return Err(invalid("Invalid DTAQ physical entry"));
        }
        if matches!(f.path.as_str(), "db" | "conf") && (f.directory || f.bytes == 0) {
            return Err(invalid("Missing physical DTAQ content"));
        }
    }
    if m.logical.entries > MAX_ENTRIES
        || m.logical.payload_bytes > MAX_LOGICAL
        || !digest_valid(&m.logical.sha256)
    {
        return Err(invalid("Invalid DTAQ logical summary"));
    }
    let (identity, bindings) = observed_identity(&m.catalog, &[])?;
    if identity != m.identity || bindings != m.profile_bindings {
        return Err(invalid("DTAQ identity/NSS domain differs; no remapping"));
    }
    Ok(())
}
fn create_files(
    stage: &Path,
    files: &[Physical],
    mut copy: impl FnMut(&Physical, &mut File) -> io::Result<()>,
) -> io::Result<()> {
    for entry in files {
        let target = stage.join(&entry.path);
        if entry.directory {
            fs::create_dir(&target)?;
            fs::set_permissions(&target, fs::Permissions::from_mode(0o700))?;
        } else {
            let mut f = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&target)?;
            copy(entry, &mut f)?;
            f.sync_all()?;
        }
    }
    Ok(())
}
fn copy_source(source: &File, stage: &Path, files: &[Physical]) -> io::Result<()> {
    create_files(stage, files, |entry, out| {
        let file = physical_file(source, &entry.path, false)?;
        if stream_hash(file, out, entry.bytes)? != *entry.sha256.as_ref().unwrap() {
            return Err(invalid("Source physical digest changed"));
        }
        Ok(())
    })
}
fn publish(parent: &File, staged: &Path, target: &std::ffi::OsStr) -> io::Result<()> {
    let staged = CString::new(
        staged
            .file_name()
            .ok_or_else(|| invalid("Staged name required"))?
            .as_bytes(),
    )
    .map_err(invalid)?;
    let target = CString::new(target.as_bytes()).map_err(invalid)?;
    if unsafe {
        crate::util::renameat2(
            parent.as_raw_fd(),
            staged.as_ptr(),
            parent.as_raw_fd(),
            target.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    } != 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
fn lock_db(dir: &File) -> io::Result<File> {
    let f = child(dir, "db", false)?;
    if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        let error = io::Error::last_os_error();
        return Err(io::Error::new(
            error.kind(),
            format!("DTAQ db is in use; stop users: {error}"),
        ));
    }
    Ok(f)
}

/// Our private validation copy may retain sled's descriptor briefly after drop.
/// Never use this wait for a source queue or after publication.
fn lock_validated_stage(dir: &File) -> io::Result<File> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    loop {
        match lock_db(dir) {
            Ok(lock) => return Ok(lock),
            Err(error)
                if error.kind() == io::ErrorKind::WouldBlock
                    && std::time::Instant::now() < deadline =>
            {
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            Err(error) => {
                return Err(invalid(format!(
                    "Private validation stage did not quiesce; no queue published: {error}"
                )));
            }
        }
    }
}

pub fn capture(root: &Path, queue: &str, output: &Path) -> io::Result<Summary> {
    let _lease = crate::service::lock_catalog_root(root)?;
    capture_locked(root, queue, output, |_, _| Ok(()))
}

fn capture_locked(
    root: &Path,
    queue: &str,
    output: &Path,
    before_publish: impl FnOnce(&File, &Manifest) -> io::Result<()>,
) -> io::Result<Summary> {
    let (library, name) = qualified(queue)?;
    let root_dir = private_dir(root)?;
    crate::service::require_component_catalog_ready(root)?;
    let lib = child(&root_dir, library, true)?;
    let source = child(&lib, name, true)?;
    let catalog = vec![
        catalog_entry(&lib, library.into(), b"*LIB")?,
        catalog_entry(&source, queue.into(), b"*DTAQ")?,
    ];
    let key_length = queue_layout(&catalog[1])?;
    // Canonical cache paths used by queue clients, not the descriptor alias.
    let queue_path = fs::canonicalize(root)?.join(queue);
    let _health = crate::storage::quiesce_sled_for_backup(&queue_path).map_err(invalid)?;
    let _db_lock = lock_db(&source)?;
    let original = inventory(&source)?;
    let files = original.iter().map(|(f, _)| f.clone()).collect::<Vec<_>>();
    let parent = private_dir(
        output
            .parent()
            .ok_or_else(|| invalid("Backup parent required"))?,
    )?;
    let checked = crate::component_backup::private_stage()
        .prefix(".dtaq-check-")
        .tempdir_in(fd_path(&parent))?;
    copy_source(&source, checked.path(), &files)?;
    let maximum = super::limits::decode(
        catalog[1]
            .attributes
            .get(super::limits::ATTRIBUTE)
            .map(Vec::as_slice),
    )
    .map_err(invalid)?;
    let capacity = super::capacity::decode(
        catalog[1]
            .attributes
            .get(super::capacity::ATTRIBUTE)
            .map(Vec::as_slice),
    )
    .map_err(invalid)?;
    let byte_capacity = super::byte_capacity::decode(
        catalog[1]
            .attributes
            .get(super::byte_capacity::ATTRIBUTE)
            .map(Vec::as_slice),
        capacity,
    )
    .map_err(invalid)?;
    let logical = logical(checked.path(), key_length, maximum, capacity, byte_capacity)?;
    let _validation_lock = lock_validated_stage(&private_dir(checked.path())?)?;
    let (identity, profile_bindings) = observed_identity(&catalog, &[])?;
    let manifest = Manifest {
        format: 1,
        engine: "sled-0.34.7-default".into(),
        platform: platform(),
        queue: queue.into(),
        identity,
        profile_bindings,
        catalog,
        files,
        logical,
    };
    validate(&manifest)?;
    let bytes = serde_json::to_vec(&manifest).map_err(invalid)?;
    if bytes.len() as u64 > MAX_MANIFEST {
        return Err(invalid("DTAQ manifest capacity exceeded"));
    }
    let mut staged = tempfile::NamedTempFile::new_in(fd_path(&parent))?;
    staged.write_all(MAGIC)?;
    staged.write_all(&(bytes.len() as u64).to_be_bytes())?;
    staged.write_all(&bytes)?;
    for entry in manifest.files.iter().filter(|f| !f.directory) {
        let f = physical_file(&source, &entry.path, false)?;
        if stream_hash(f, &mut staged, entry.bytes)? != *entry.sha256.as_ref().unwrap() {
            return Err(invalid("Source changed during package write"));
        }
    }
    staged.as_file().sync_all()?;
    if inventory(&source)? != original
        || catalog_entry(&lib, library.into(), b"*LIB")? != manifest.catalog[0]
        || catalog_entry(&source, queue.into(), b"*DTAQ")? != manifest.catalog[1]
    {
        return Err(invalid("DTAQ source/catalog changed before publication"));
    }
    validate(&manifest)?;
    let size = staged.as_file().metadata()?.len();
    staged.as_file_mut().seek(SeekFrom::Start(0))?;
    let sha256 = stream_hash(staged.as_file_mut(), io::sink(), size)?;
    before_publish(&root_dir, &manifest)?;
    same_root(&root_dir, root)?;
    same_root(&lib, &root.join(library))?;
    same_root(&source, &root.join(queue))?;
    same_root(
        &parent,
        output
            .parent()
            .ok_or_else(|| invalid("Missing backup directory"))?,
    )?;
    publish(
        &parent,
        staged.path(),
        output
            .file_name()
            .ok_or_else(|| invalid("Backup filename required"))?,
    )?;
    parent.sync_all().map_err(|e| {
        invalid(format!(
            "Backup published; parent sync uncertain, inspect target before retry: {e}"
        ))
    })?;
    Ok(summary(&manifest, sha256))
}
struct Loaded {
    file: File,
    manifest: Manifest,
    payload: u64,
    summary: Summary,
    parent: File,
}
fn load(input: &Path, expected: &str) -> io::Result<Loaded> {
    load_with(input, expected, |_| Ok(()))
}

fn load_with(
    input: &Path,
    expected: &str,
    validate_identity: impl FnOnce(&mut Manifest) -> io::Result<()>,
) -> io::Result<Loaded> {
    if !digest_valid(expected) {
        return Err(invalid(
            "Explicit lowercase SHA256 of reviewed component required",
        ));
    }
    let parent = private_dir(
        input
            .parent()
            .ok_or_else(|| invalid("Backup parent required"))?,
    )?;
    let name = input
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| invalid("Backup filename required"))?;
    let mut file = child(&parent, name, false)?;
    let before = stamp(&file.metadata()?);
    if before.uid != unsafe { libc::geteuid() }
        || before.mode & 0o077 != 0
        || before.len > 16 + MAX_MANIFEST + MAX_PHYSICAL
    {
        return Err(invalid("Unsafe or oversized private DTAQ package"));
    }
    if stream_hash(&mut file, io::sink(), before.len)? != expected {
        return Err(invalid("DTAQ package SHA256 differs"));
    }
    file.seek(SeekFrom::Start(0))?;
    let mut magic = [0; 8];
    file.read_exact(&mut magic)?;
    if &magic != MAGIC {
        return Err(invalid("Unsupported DTAQ package magic"));
    }
    let mut length = [0; 8];
    file.read_exact(&mut length)?;
    let length = u64::from_be_bytes(length);
    if length == 0 || length > MAX_MANIFEST || before.len < 16 + length {
        return Err(invalid("DTAQ manifest length invalid"));
    }
    let mut bytes = vec![0; length as usize];
    file.read_exact(&mut bytes)?;
    let mut manifest: Manifest = serde_json::from_slice(&bytes).map_err(invalid)?;
    if serde_json::to_vec(&manifest).map_err(invalid)? != bytes {
        return Err(invalid("Canonical DTAQ manifest required"));
    }
    // Only the interactive interface can authorize an explicit, checked
    // identity transition. The original bytes and trusted digest are unchanged.
    validate_identity(&mut manifest)?;
    validate(&manifest)?;
    let payload = 16 + length;
    let total = manifest.files.iter().map(|f| f.bytes).sum::<u64>();
    if before.len != payload + total {
        return Err(invalid("DTAQ payload length/trailing content differs"));
    }
    for entry in manifest.files.iter().filter(|f| !f.directory) {
        if stream_hash(&mut file, io::sink(), entry.bytes)? != *entry.sha256.as_ref().unwrap() {
            return Err(invalid("DTAQ payload file digest differs"));
        }
    }
    if stamp(&file.metadata()?) != before {
        return Err(invalid("DTAQ package changed during verification"));
    }
    let summary = summary(&manifest, expected.into());
    Ok(Loaded {
        file,
        manifest,
        payload,
        summary,
        parent,
    })
}
fn materialize(loaded: &mut Loaded, stage: &Path) -> io::Result<()> {
    loaded.file.seek(SeekFrom::Start(loaded.payload))?;
    create_files(stage, &loaded.manifest.files, |entry, out| {
        if stream_hash(&mut loaded.file, out, entry.bytes)? != *entry.sha256.as_ref().unwrap() {
            return Err(invalid("DTAQ input changed while staging"));
        }
        Ok(())
    })?;
    let maximum = super::limits::decode(
        loaded.manifest.catalog[1]
            .attributes
            .get(super::limits::ATTRIBUTE)
            .map(Vec::as_slice),
    )
    .map_err(invalid)?;
    let capacity = super::capacity::decode(
        loaded.manifest.catalog[1]
            .attributes
            .get(super::capacity::ATTRIBUTE)
            .map(Vec::as_slice),
    )
    .map_err(invalid)?;
    let byte_capacity = super::byte_capacity::decode(
        loaded.manifest.catalog[1]
            .attributes
            .get(super::byte_capacity::ATTRIBUTE)
            .map(Vec::as_slice),
        capacity,
    )
    .map_err(invalid)?;
    if logical(
        stage,
        loaded.manifest.logical.key_length,
        maximum,
        capacity,
        byte_capacity,
    )? != loaded.manifest.logical
    {
        return Err(invalid("DTAQ logical content differs"));
    }
    Ok(())
}
pub fn verify(input: &Path, expected: &str) -> io::Result<Summary> {
    verify_loaded(load(input, expected)?)
}

fn verify_loaded(mut loaded: Loaded) -> io::Result<Summary> {
    let stage = crate::component_backup::private_stage()
        .prefix(".dtaq-verify-")
        .tempdir_in(fd_path(&loaded.parent))?;
    materialize(&mut loaded, stage.path())?;
    let _validation_lock = lock_validated_stage(&private_dir(stage.path())?)?;
    validate(&loaded.manifest)?;
    Ok(loaded.summary)
}

fn same_root(file: &File, path: &Path) -> io::Result<()> {
    let current = fs::symlink_metadata(path)?;
    let pinned = file.metadata()?;
    if !current.is_dir()
        || current.file_type().is_symlink()
        || (
            current.dev(),
            current.ino(),
            current.uid(),
            current.gid(),
            current.mode(),
        ) != (
            pinned.dev(),
            pinned.ino(),
            pinned.uid(),
            pinned.gid(),
            pinned.mode(),
        )
    {
        return Err(invalid("Component root changed before library publication"));
    }
    Ok(())
}
fn missing_library_eligible(entry: &CatalogEntry) -> io::Result<()> {
    if ["QSYS", "QTEMP"].contains(&entry.path.as_str())
        || entry.mode != 0o700
        || entry.uid != unsafe { libc::geteuid() }
        || entry.gid != unsafe { libc::getegid() }
        || entry
            .attributes
            .keys()
            .any(|key| key == crate::auth::L400_AUTH_LIST_ATTR || !key.starts_with("user.l400."))
    {
        return Err(invalid(
            "Missing library requires private0700 current UID/GID and user.l400 metadata; QSYS/QTEMP independent",
        ));
    }
    Ok(())
}
fn no_identity_alias(root: &File, manifest: &Manifest) -> io::Result<()> {
    let ids = manifest
        .catalog
        .iter()
        .map(|entry| {
            let id = entry
                .attributes
                .get(crate::object::L400_ID_ATTR)
                .ok_or_else(|| invalid("Missing captured catalog identity"))?;
            if id.len() != 32
                || !id
                    .iter()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            {
                return Err(invalid("Durable lowerhex catalog identity required"));
            }
            Ok(id.as_slice())
        })
        .collect::<io::Result<Vec<_>>>()?;
    if ids[0] == ids[1] {
        return Err(invalid("Ambiguous captured library/queue identities"));
    }
    let expected = ids.into_iter().map(|id| (id.to_vec(), None)).collect();
    crate::component_backup::require_unique_catalog_ids(root, &expected)
}
pub fn restore(root: &Path, input: &Path, expected: &str) -> io::Result<Summary> {
    restore_inner(root, input, expected, false, |_| Ok(()))
}
/// Opt-in recovery of one captured missing private library shell and its DTAQ.
/// Existing libraries still require an exact match. No QSYS or uncaptured objects.
pub fn restore_with_library(root: &Path, input: &Path, expected: &str) -> io::Result<Summary> {
    restore_inner(root, input, expected, true, |_| Ok(()))
}
fn restore_inner(
    root: &Path,
    input: &Path,
    expected: &str,
    restore_library: bool,
    before_library_publish: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<Summary> {
    let loaded = load(input, expected)?;
    let _lease = crate::service::lock_catalog_root(root)?;
    restore_locked(
        root,
        loaded,
        restore_library,
        before_library_publish,
        |_, _| Ok(()),
    )
}

fn restore_locked(
    root: &Path,
    mut loaded: Loaded,
    restore_library: bool,
    before_library_publish: impl FnOnce(&Path) -> io::Result<()>,
    before_queue_publish: impl FnOnce(&File, &Manifest) -> io::Result<()>,
) -> io::Result<Summary> {
    let (library, name) = qualified(&loaded.manifest.queue)?;
    let library = library.to_owned();
    let name = name.to_owned();
    let root_dir = private_dir(root)?;
    crate::service::require_component_catalog_ready(root)?;
    let mut new_library = None;
    let lib = match child(&root_dir, &library, true) {
        Ok(file) => file,
        Err(error) if restore_library && error.kind() == io::ErrorKind::NotFound => {
            crate::service::require_component_catalog_ready(root)?;
            missing_library_eligible(&loaded.manifest.catalog[0])?;
            no_identity_alias(&root_dir, &loaded.manifest)?;
            let stage = crate::component_backup::private_stage()
                .prefix(".dtaq-library-restore-")
                .tempdir_in(fd_path(&root_dir))?;
            let file = private_dir(stage.path())?;
            for (key, value) in &loaded.manifest.catalog[0].attributes {
                file.set_xattr(key, value)?;
            }
            // Reuse current canonical authority decoding/projection. Archive SHA is
            // integrity, not permission to install inconsistent grants or map users.
            let grants = crate::auth::get_object_authorities(stage.path()).map_err(invalid)?;
            for (key, value) in
                crate::auth::authority_attributes(stage.path(), &grants).map_err(invalid)?
            {
                if file.get_xattr(&key)?.as_ref() != Some(&value) {
                    return Err(invalid("Restored library authority projection differs"));
                }
            }
            let identity = crate::identity::account_identity(unsafe { libc::geteuid() }, unsafe {
                libc::getegid()
            })?;
            if !crate::auth::check_authority_for_identity(
                stage.path(),
                &identity,
                crate::auth::L400Authority::All,
            )
            .map_err(invalid)?
            {
                return Err(invalid("Restored library requires current operator *ALL"));
            }
            new_library = Some(stage);
            file
        }
        Err(error) => return Err(error),
    };
    let absent = || -> io::Result<()> {
        match fs::symlink_metadata(fd_path(&lib).join(&name)) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            _ => Err(invalid(
                "Restore requires absent DTAQ target; never overwrite or adopt",
            )),
        }
    };
    absent()?;
    if catalog_entry(&lib, library.clone(), b"*LIB")? != loaded.manifest.catalog[0] {
        return Err(invalid(
            "Independently restored identical library catalog required",
        ));
    }
    let target = fs::canonicalize(root)?.join(&loaded.manifest.queue);
    let _health = crate::storage::quiesce_sled_for_backup(&target).map_err(invalid)?;
    let stage = crate::component_backup::private_stage()
        .prefix(".dtaq-restore-")
        .tempdir_in(fd_path(&lib))?;
    materialize(&mut loaded, stage.path())?;
    // Sled recovery may create a fresh snapshot; validate and sync the resulting
    // physical state, including its preserved/recovered monotonic allocator.
    let stage_dir = private_dir(stage.path())?;
    let _db_lock = lock_validated_stage(&stage_dir)?;
    let staged = inventory(&stage_dir)?;
    for (entry, _) in &staged {
        let f = physical_file(&stage_dir, &entry.path, entry.directory)?;
        let mode = loaded
            .manifest
            .files
            .iter()
            .find(|x| x.path == entry.path)
            .map_or(entry.mode, |x| x.mode);
        f.set_permissions(fs::Permissions::from_mode(mode))?;
        f.sync_all()?;
    }
    let queue = &loaded.manifest.catalog[1];
    for (n, v) in &queue.attributes {
        stage_dir.set_xattr(n, v)?;
    }
    stage_dir.set_permissions(fs::Permissions::from_mode(queue.mode))?;
    if catalog_entry(&stage_dir, loaded.manifest.queue.clone(), b"*DTAQ")? != *queue {
        return Err(invalid("Restored DTAQ attributes/permissions differ"));
    }
    stage_dir.sync_all()?;
    let final_inventory = if new_library.is_some() {
        Some(inventory(&stage_dir)?)
    } else {
        None
    };
    if catalog_entry(&lib, library.clone(), b"*LIB")? != loaded.manifest.catalog[0] {
        return Err(invalid("Library changed before DTAQ publication"));
    }
    validate(&loaded.manifest)?;
    crate::service::require_component_catalog_ready(root)?;
    absent()?;
    if new_library.is_some() {
        crate::service::require_component_catalog_ready(root)?;
        no_identity_alias(&root_dir, &loaded.manifest)?;
        same_root(&root_dir, root)?;
    } else {
        before_queue_publish(&root_dir, &loaded.manifest)?;
        same_root(&root_dir, root)?;
        same_root(&lib, &root.join(&library))?;
    }
    publish(&lib, stage.path(), std::ffi::OsStr::new(&name))?;
    let _published = stage.keep();
    lib.sync_all().map_err(|e| if new_library.is_some() {
        invalid(format!("Imported DTAQ staging sync failed; library not published: {e}"))
    } else { invalid(format!("DTAQ restore published; directory sync uncertain, preserve target and inspect before retry: {e}")) })?;
    if let Some(library_stage) = new_library {
        // One visible publication, after revalidating names, physical bytes and
        // descriptor/path bindings. Preserve unexpected staging on boundary errors.
        let publication = (|| -> io::Result<()> {
            before_library_publish(&fd_path(&lib))?;
            same_root(&lib, library_stage.path())?;
            same_root(&stage_dir, &fd_path(&lib).join(&name))?;
            if inventory(&stage_dir)? != *final_inventory.as_ref().expect("new library inventory")
                || catalog_entry(&stage_dir, loaded.manifest.queue.clone(), b"*DTAQ")?
                    != loaded.manifest.catalog[1]
            {
                return Err(invalid("Staged DTAQ changed before library publication"));
            }
            let names = fs::read_dir(fd_path(&lib))?
                .map(|e| e.map(|e| e.file_name()))
                .collect::<io::Result<Vec<_>>>()?;
            if names != [std::ffi::OsString::from(&name)]
                || catalog_entry(&lib, library.clone(), b"*LIB")? != loaded.manifest.catalog[0]
            {
                return Err(invalid("Staged library inventory or attributes changed"));
            }
            validate(&loaded.manifest)?;
            crate::service::require_component_catalog_ready(root)?;
            no_identity_alias(&root_dir, &loaded.manifest)?;
            same_root(&root_dir, root)?;
            publish(
                &root_dir,
                library_stage.path(),
                std::ffi::OsStr::new(&library),
            )
        })();
        if let Err(error) = publication {
            let retained = library_stage.keep();
            return Err(invalid(format!(
                "DTAQ/library publication not acknowledged; staging preserved at {}. Inspect staging and destination before retry: {error}",
                retained.display()
            )));
        }
        let _published_library = library_stage.keep();
        root_dir.sync_all().map_err(|e|invalid(format!("DTAQ/library restore published; root sync uncertain, preserve target and inspect before retry: {e}")))?;
    }
    Ok(loaded.summary)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dtaq::{DataQueue, crtdtaq, crtdtaq_keyed};

    fn fixture(keyed: bool) -> (tempfile::TempDir, PathBuf, DataQueue) {
        let base = tempfile::tempdir().unwrap();
        let root = base.path().join("source");
        fs::create_dir(&root).unwrap();
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
        let lib = crate::object::create_library(&root, "QGPL").unwrap();
        let q = if keyed {
            crtdtaq_keyed(&lib, "QUEUE", 2)
        } else {
            crtdtaq(&lib, "QUEUE")
        }
        .unwrap();
        (base, root, q)
    }
    fn target(base: &Path, root: &Path, name: &str) -> PathBuf {
        let target = base.join(name);
        fs::create_dir(&target).unwrap();
        fs::set_permissions(&target, fs::Permissions::from_mode(0o700)).unwrap();
        fs::create_dir(target.join("QGPL")).unwrap();
        let source = File::open(root.join("QGPL")).unwrap();
        let dest = File::open(target.join("QGPL")).unwrap();
        for (n, v) in attributes(&source).unwrap() {
            dest.set_xattr(n, &v).unwrap();
        }
        dest.set_permissions(source.metadata().unwrap().permissions())
            .unwrap();
        target
    }
    fn changed(package: &Path, output: &Path, change: impl FnOnce(&mut Manifest)) -> String {
        let bytes = fs::read(package).unwrap();
        let length = u64::from_be_bytes(bytes[8..16].try_into().unwrap()) as usize;
        let mut m: Manifest = serde_json::from_slice(&bytes[16..16 + length]).unwrap();
        change(&mut m);
        let json = serde_json::to_vec(&m).unwrap();
        let mut out = MAGIC.to_vec();
        out.extend_from_slice(&(json.len() as u64).to_be_bytes());
        out.extend_from_slice(&json);
        out.extend_from_slice(&bytes[16 + length..]);
        fs::write(output, &out).unwrap();
        fs::set_permissions(output, fs::Permissions::from_mode(0o600)).unwrap();
        hex(&Sha256::digest(out))
    }
    fn empty_target(base: &Path, name: &str) -> PathBuf {
        let path = base.join(name);
        fs::create_dir(&path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        path
    }
    #[test]
    fn missing_library_opt_in_restores_only_captured_fifo_or_keyed_and_allocator() {
        for keyed in [false, true] {
            let (base, root, q) = fixture(keyed);
            fs::set_permissions(root.join("QGPL"), fs::Permissions::from_mode(0o700)).unwrap();
            fs::write(root.join("QGPL/UNCAPTURED"), b"not queue content").unwrap();
            if keyed {
                q.send_keyed(b"AA", b"\0\xff").unwrap();
            } else {
                q.snddtaq(b"\0\xff").unwrap();
            }
            drop(q);
            let package = base.path().join("component");
            let captured = capture(&root, "QGPL/QUEUE", &package).unwrap();
            let target = empty_target(base.path(), "empty");
            let unrelated = crate::object::create_library(&target, "OTHER").unwrap();
            fs::write(unrelated.join("UNRELATED"), b"preserve").unwrap();
            assert!(restore(&target, &package, &captured.sha256).is_err());
            assert!(!target.join("QGPL").exists());
            assert_eq!(
                restore_with_library(&target, &package, &captured.sha256).unwrap(),
                captured
            );
            assert_eq!(
                catalog_entry(
                    &File::open(target.join("QGPL")).unwrap(),
                    "QGPL".into(),
                    b"*LIB"
                )
                .unwrap(),
                catalog_entry(
                    &File::open(root.join("QGPL")).unwrap(),
                    "QGPL".into(),
                    b"*LIB"
                )
                .unwrap()
            );
            assert!(!target.join("QGPL/UNCAPTURED").exists());
            let q = DataQueue::open(&target.join("QGPL/QUEUE")).unwrap();
            if keyed {
                let row = q
                    .read_keyed_bounded(b"AA", super::super::KeyOrder::Eq, 1, 2)
                    .unwrap();
                assert_eq!(row[0].data, b"\0\xff");
                q.send_keyed(b"AA", b"later").unwrap();
            } else {
                assert_eq!(q.rcvdtaq(0).unwrap(), b"\0\xff");
                q.snddtaq(b"later").unwrap();
            }
            drop(q);
            assert!(restore_with_library(&target, &package, &captured.sha256).is_err());
            assert_eq!(verify(&package, &captured.sha256).unwrap(), captured);
        }
    }
    #[test]
    fn missing_library_rejects_unsafe_captured_shell_and_catalog_identity_alias() {
        let (base, root, q) = fixture(false);
        drop(q);
        fs::set_permissions(root.join("QGPL"), fs::Permissions::from_mode(0o700)).unwrap();
        let package = base.path().join("component");
        let captured = capture(&root, "QGPL/QUEUE", &package).unwrap();
        for index in 0..4 {
            let variant = base.path().join(format!("bad{index}"));
            let sha = changed(&package, &variant, |m| match index {
                0 => m.catalog[0].mode = 0o755,
                1 => {
                    m.catalog[0]
                        .attributes
                        .insert("user.unapproved".into(), b"foreign metadata".to_vec());
                }
                2 => {
                    m.catalog[0]
                        .attributes
                        .insert(crate::object::L400_ID_ATTR.into(), b"FS:1:2".to_vec());
                }
                _ => {
                    let id = m.catalog[1].attributes[crate::object::L400_ID_ATTR].clone();
                    m.catalog[0]
                        .attributes
                        .insert(crate::object::L400_ID_ATTR.into(), id);
                }
            });
            let target = empty_target(base.path(), &format!("badtarget{index}"));
            assert!(restore_with_library(&target, &variant, &sha).is_err());
            assert!(!target.join("QGPL").exists());
        }
        for queue_alias in [false, true] {
            let target = target(
                base.path(),
                &root,
                if queue_alias {
                    "queuealias"
                } else {
                    "libalias"
                },
            );
            fs::rename(target.join("QGPL"), target.join("OTHER")).unwrap();
            if queue_alias {
                let file = File::open(target.join("OTHER")).unwrap();
                file.set_xattr(
                    crate::object::L400_ID_ATTR,
                    b"0123456789abcdef0123456789abcdef",
                )
                .unwrap();
                let alias = target.join("OTHER/ALIAS");
                fs::write(&alias, b"preserve").unwrap();
                let id = xattr::get(root.join("QGPL/QUEUE"), crate::object::L400_ID_ATTR)
                    .unwrap()
                    .unwrap();
                xattr::set(&alias, crate::object::L400_ID_ATTR, &id).unwrap();
            }
            assert!(restore_with_library(&target, &package, &captured.sha256).is_err());
            assert!(!target.join("QGPL").exists());
            assert!(target.join("OTHER").exists());
        }
    }
    #[test]
    fn missing_library_final_boundary_rejects_stray_physical_mutation_collision_or_pending() {
        let (base, root, q) = fixture(false);
        q.snddtaq(b"source").unwrap();
        drop(q);
        fs::set_permissions(root.join("QGPL"), fs::Permissions::from_mode(0o700)).unwrap();
        let package = base.path().join("component");
        let captured = capture(&root, "QGPL/QUEUE", &package).unwrap();
        for fault in 0..5 {
            let target = empty_target(base.path(), &format!("fault{fault}"));
            let result = restore_inner(&target, &package, &captured.sha256, true, |staged| {
                match fault {
                    0 => fs::write(staged.join("STRAY"), b"foreign")?,
                    1 => fs::write(staged.join("QUEUE/conf"), b"corrupt")?,
                    2 => {
                        fs::create_dir(target.join("QGPL"))?;
                        fs::write(target.join("QGPL/FOREIGN"), b"untouched")?;
                    }
                    3 => {
                        fs::create_dir(target.join(".catalog-pending"))?;
                        fs::write(target.join(".catalog-pending/fault"), b"pending")?;
                    }
                    _ => {
                        let original = fs::read_dir(&target)?
                            .find_map(|entry| {
                                let entry = entry.ok()?;
                                entry
                                    .file_name()
                                    .as_bytes()
                                    .starts_with(b".dtaq-library-restore-")
                                    .then(|| entry.path())
                            })
                            .unwrap();
                        fs::rename(&original, target.join(".held-import"))?;
                        fs::create_dir(&original)?;
                        fs::write(original.join("UNIQUE"), b"preserve replacement")?;
                    }
                }
                Ok(())
            });
            assert!(result.is_err(), "fault{fault}");
            if fault == 2 {
                assert_eq!(fs::read(target.join("QGPL/FOREIGN")).unwrap(), b"untouched");
            } else {
                assert!(!target.join("QGPL").exists());
            }
            assert!(
                result
                    .unwrap_err()
                    .to_string()
                    .contains("staging preserved")
            );
            let retained = fs::read_dir(&target)
                .unwrap()
                .find_map(|entry| {
                    let entry = entry.ok()?;
                    entry
                        .file_name()
                        .as_bytes()
                        .starts_with(b".dtaq-library-restore-")
                        .then(|| entry.path())
                })
                .unwrap();
            if fault == 0 {
                assert_eq!(fs::read(retained.join("STRAY")).unwrap(), b"foreign");
            }
            if fault == 4 {
                assert_eq!(
                    fs::read(retained.join("UNIQUE")).unwrap(),
                    b"preserve replacement"
                );
                assert!(target.join(".held-import/QUEUE/db").exists());
            }
            assert_eq!(verify(&package, &captured.sha256).unwrap(), captured);
        }
    }
    #[test]
    fn pending_catalog_blocks_capture_and_both_restore_forms_with_existing_library() {
        let (base, root, q) = fixture(false);
        drop(q);
        let package = base.path().join("component");
        let captured = capture(&root, "QGPL/QUEUE", &package).unwrap();
        let target = target(base.path(), &root, "pendingtarget");
        for path in [&target, &root] {
            fs::create_dir(path.join(".catalog-pending")).unwrap();
            fs::write(path.join(".catalog-pending/untouched"), b"pending").unwrap();
        }
        assert!(restore(&target, &package, &captured.sha256).is_err());
        assert!(restore_with_library(&target, &package, &captured.sha256).is_err());
        assert!(!target.join("QGPL/QUEUE").exists());
        let output = base.path().join("blocked");
        assert!(capture(&root, "QGPL/QUEUE", &output).is_err());
        assert!(!output.exists());
        assert_eq!(
            fs::read(target.join(".catalog-pending/untouched")).unwrap(),
            b"pending"
        );
        assert_eq!(verify(&package, &captured.sha256).unwrap(), captured);
    }

    fn exclusive_catalog_guard(
        gate: &std::sync::RwLock<()>,
    ) -> std::sync::RwLockWriteGuard<'_, ()> {
        let guard = gate.try_write().expect("uncontended catalog");
        assert!(gate.try_read().is_err());
        guard
    }

    #[test]
    fn service_save_requires_quiescence_and_rechecks_before_publishing() {
        let (base, root, queue) = fixture(false);
        let path = root.join("QGPL/QUEUE");
        for dir in [base.path(), &root.join("QGPL"), &path] {
            fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).unwrap();
        }
        let file = base.path().join("queue.savf");
        let _lease = crate::service::lock_catalog_root(&root).unwrap();
        let gate = std::sync::RwLock::new(());
        let guard = exclusive_catalog_guard(&gate);
        queue.snddtaq(b"one\0two").unwrap();
        assert!(online::capture(&root, "QGPL/QUEUE", &file, &guard, || Ok(())).is_err());
        assert!(!file.exists());
        drop(queue);
        // A service request must not recursively acquire or bypass the
        // offline lease. A denied final check must leave no new save.
        assert!(capture(&root, "QGPL/QUEUE", &file).is_err());
        let refused = online::capture(&root, "QGPL/QUEUE", &file, &guard, || {
            Err(invalid("cancelled"))
        });
        assert_eq!(refused.unwrap_err().to_string(), "cancelled");
        assert!(!file.exists());
        let saved = online::capture(&root, "QGPL/QUEUE", &file, &guard, || Ok(())).unwrap();
        assert!(online::is_queue(&file).unwrap());
        let read = || {
            online::Selected::open(&file, &saved.sha256, &guard, false, |_, _, _| Ok(())).unwrap()
        };
        assert_eq!(read().verify().unwrap(), saved);
        assert!(read().restore(&root, || Ok(())).is_err());
        fs::rename(&path, root.join("QGPL/OTHER")).unwrap();
        assert!(read().restore(&root, || Ok(())).is_err());
        assert!(!path.exists());
        fs::rename(root.join("QGPL/OTHER"), base.path().join("previous")).unwrap();
        assert!(
            read()
                .restore(&root, || Err(invalid("authority changed")))
                .is_err()
        );
        assert!(!path.exists());
        assert_eq!(read().restore(&root, || Ok(())).unwrap(), saved);
        let reopened = DataQueue::open(&path).unwrap();
        assert_eq!(reopened.read_all().unwrap()[0].1, b"one\0two");
    }

    #[test]
    fn interactive_queue_revalidation_is_explicit_and_cannot_change_identity_maps() {
        let (base, root, queue) = fixture(true);
        for dir in [base.path(), &root.join("QGPL"), &root.join("QGPL/QUEUE")] {
            fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).unwrap();
        }
        queue.send_keyed(b"AA", b"saved").unwrap();
        drop(queue);
        let file = base.path().join("keyed.savf");
        capture(&root, "QGPL/QUEUE", &file).unwrap();
        let gate = std::sync::RwLock::new(());
        let guard = exclusive_catalog_guard(&gate);
        for field in ["boot", "namespace", "uid_map", "gid_map", "linked", "owner"] {
            let edited = base.path().join(format!("altered-{field}"));
            let pin = changed(&file, &edited, |m| match field {
                "linked" => {
                    m.catalog[1].attributes.insert(
                        crate::auth::L400_AUTH_LIST_ATTR.into(),
                        b"QGPL/LIST".to_vec(),
                    );
                }
                "owner" => {
                    m.catalog[1].mode = 0o777;
                }
                _ => {
                    let mut raw = serde_json::to_value(&m.identity).unwrap();
                    raw[field] = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee\n".into();
                    m.identity = serde_json::from_value(raw).unwrap();
                }
            });
            let open = |revalidate| {
                online::Selected::open(&edited, &pin, &guard, revalidate, |_, _, _| Ok(()))
            };
            assert!(open(false).is_err(), "{field}");
            assert_eq!(
                open(true).and_then(|q| q.verify()).is_ok(),
                field == "boot",
                "{field}"
            );
        }
    }

    #[test]
    fn physical_fifo_and_keyed_round_trip_preserves_binary_sequence_and_allocator_without_replay() {
        for keyed in [false, true] {
            let (base, root, q) = fixture(keyed);
            if keyed {
                q.send_keyed(b"BB", b"b\0b").unwrap();
                q.send_keyed(b"AA", b"a\xffa").unwrap();
                q.send_keyed(b"BB", b"second").unwrap();
            } else {
                q.snddtaq(b"a\0\xff").unwrap();
                q.snddtaq(b"").unwrap();
            }
            let before: Vec<(u64, Vec<u8>)> = if keyed {
                q.read_keyed_bounded(b"\0\0", super::super::KeyOrder::Ge, 10, 1024)
                    .unwrap()
                    .iter()
                    .map(|v| (v.sequence, v.data.clone()))
                    .collect()
            } else {
                q.read_all().unwrap()
            };
            let high = before.iter().map(|(n, _)| *n).max().unwrap();
            drop(q);
            let package = base.path().join("queue.bin");
            let captured = capture(&root, "QGPL/QUEUE", &package).unwrap();
            assert_eq!(verify(&package, &captured.sha256).unwrap(), captured);
            let target = target(base.path(), &root, "target");
            assert_eq!(
                restore(&target, &package, &captured.sha256).unwrap(),
                captured
            );
            let q = DataQueue::open(&target.join("QGPL/QUEUE")).unwrap();
            let after: Vec<(u64, Vec<u8>)> = if keyed {
                q.read_keyed_bounded(b"\0\0", super::super::KeyOrder::Ge, 10, 1024)
                    .unwrap()
                    .iter()
                    .map(|v| (v.sequence, v.data.clone()))
                    .collect()
            } else {
                q.read_all().unwrap()
            };
            assert_eq!(before, after);
            if keyed {
                q.send_keyed(b"ZZ", b"new").unwrap();
                assert!(q.read_keyed_eq_bounded(b"ZZ", 10, 1024).unwrap()[0].0 > high);
            } else {
                q.snddtaq(b"new").unwrap();
                assert!(q.read_all().unwrap().last().unwrap().0 > high);
            }
            assert!(restore(&target, &package, &captured.sha256).is_err());
        }
    }
    #[test]
    fn drained_empty_queue_retains_high_allocator_instead_of_reusing_zero() {
        let (base, root, q) = fixture(false);
        let super::super::DataQueueStorage::Sled { db, .. } = &q.storage else {
            panic!("sled")
        };
        for _ in 0..1100 {
            db.generate_id().unwrap();
        }
        q.snddtaq(b"last").unwrap();
        let high = q.read_all().unwrap()[0].0;
        q.rcvdtaq(0).unwrap();
        drop(q);
        let p = base.path().join("empty.bin");
        let summary = capture(&root, "QGPL/QUEUE", &p).unwrap();
        assert_eq!(summary.entries, 0);
        let dest = target(base.path(), &root, "target");
        restore(&dest, &p, &summary.sha256).unwrap();
        let q = DataQueue::open(&dest.join("QGPL/QUEUE")).unwrap();
        assert!(q.read_all().unwrap().is_empty());
        q.snddtaq(b"next").unwrap();
        assert!(q.read_all().unwrap()[0].0 > high);
    }
    #[test]
    fn live_handles_raw_sled_lock_and_root_lease_refuse_capture_without_publication() {
        let (base, root, q) = fixture(false);
        let p = base.path().join("queue.bin");
        assert!(capture(&root, "QGPL/QUEUE", &p).is_err());
        assert!(!p.exists());
        drop(q);
        crate::storage::close_sled_under(&root).unwrap();
        let db = sled::open(root.join("QGPL/QUEUE")).unwrap();
        assert!(
            capture(&root, "QGPL/QUEUE", &p)
                .unwrap_err()
                .to_string()
                .contains("in use")
        );
        assert!(!p.exists());
        drop(db);
        let lease = crate::service::lock_catalog_root(&root).unwrap();
        assert!(
            capture(&root, "QGPL/QUEUE", &p)
                .unwrap_err()
                .to_string()
                .contains("in use")
        );
        drop(lease);
        assert!(!p.exists());
        capture(&root, "QGPL/QUEUE", &p).unwrap();
        let original = fs::read(&p).unwrap();
        assert!(capture(&root, "QGPL/QUEUE", &p).is_err());
        assert_eq!(fs::read(&p).unwrap(), original);
    }
    #[test]
    fn malformed_inventory_layout_domain_and_hash_never_publish_or_escape() {
        let (base, root, q) = fixture(true);
        q.send_keyed(b"AA", b"once").unwrap();
        drop(q);
        let p = base.path().join("queue.bin");
        let s = capture(&root, "QGPL/QUEUE", &p).unwrap();
        let dest = target(base.path(), &root, "target");
        let bad = base.path().join("bad.bin");
        assert!(verify(&p, &"0".repeat(64)).is_err());
        for mode in 0..6 {
            let hash = changed(&p, &bad, |m| match mode {
                0 => m.files[1].path = "../escaped".into(),
                1 => m.files[1].bytes = MAX_PHYSICAL + 1,
                2 => m.logical.key_length = Some(3),
                3 => m.platform = "foreign-synthetic".into(),
                4 => m.profile_bindings.push(("SYNTHETIC".into(), None)),
                _ => m.files.push(m.files[0].clone()),
            });
            assert!(restore(&dest, &bad, &hash).is_err(), "mode{mode}");
            assert!(!dest.join("QGPL/QUEUE").exists());
            assert!(!base.path().join("escaped").exists());
        }
        xattr::set(dest.join("QGPL"), "user.l400.text", b"changed").unwrap();
        assert!(restore(&dest, &p, &s.sha256).is_err());
        assert!(!dest.join("QGPL/QUEUE").exists());
    }
    #[test]
    fn unsafe_physical_entries_and_packages_preserve_existing_state() {
        use std::os::unix::fs::symlink;
        let (base, root, q) = fixture(false);
        drop(q);
        crate::storage::close_sled_under(&root).unwrap();
        let dir = root.join("QGPL/QUEUE");
        let p = base.path().join("queue.bin");
        symlink("conf", dir.join("unexpected")).unwrap();
        assert!(capture(&root, "QGPL/QUEUE", &p).is_err());
        fs::remove_file(dir.join("unexpected")).unwrap();
        fs::hard_link(dir.join("conf"), base.path().join("conf-link")).unwrap();
        assert!(capture(&root, "QGPL/QUEUE", &p).is_err());
        fs::remove_file(base.path().join("conf-link")).unwrap();
        let conf = fs::read(dir.join("conf")).unwrap();
        let mut corrupt = conf.clone();
        *corrupt.last_mut().unwrap() ^= 1;
        fs::write(dir.join("conf"), &corrupt).unwrap();
        assert!(
            capture(&root, "QGPL/QUEUE", &p)
                .unwrap_err()
                .to_string()
                .contains("CRC")
        );
        assert!(!p.exists());
        assert_eq!(fs::read(dir.join("conf")).unwrap(), corrupt);
        fs::write(dir.join("conf"), conf).unwrap();
        let s = capture(&root, "QGPL/QUEUE", &p).unwrap();
        fs::hard_link(&p, base.path().join("package-link")).unwrap();
        assert!(verify(&p, &s.sha256).is_err());
        fs::remove_file(base.path().join("package-link")).unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(verify(&p, &s.sha256).is_err());
        fs::set_permissions(&p, fs::Permissions::from_mode(0o600)).unwrap();
        let dest = target(base.path(), &root, "target");
        symlink(base.path(), dest.join("QGPL/QUEUE")).unwrap();
        assert!(restore(&dest, &p, &s.sha256).is_err());
        assert!(dest.join("QGPL/QUEUE").is_symlink());
    }
    #[test]
    fn inconsistent_allocator_and_retained_sequence_are_rejected_without_source_repair() {
        let (base, root, q) = fixture(false);
        let super::super::DataQueueStorage::Sled { db, tree } = &q.storage else {
            panic!("sled")
        };
        tree.insert(u64::MAX.to_be_bytes(), b"synthetic future sequence")
            .unwrap();
        db.flush().unwrap();
        drop(q);
        let output = base.path().join("invalid-counter.bin");
        assert!(
            capture(&root, "QGPL/QUEUE", &output)
                .unwrap_err()
                .to_string()
                .contains("allocator")
        );
        assert!(!output.exists());
        let q = DataQueue::open(&root.join("QGPL/QUEUE")).unwrap();
        assert_eq!(
            q.read_all().unwrap(),
            [(u64::MAX, b"synthetic future sequence".to_vec())]
        );
    }
    #[test]
    fn physical_blob_payload_round_trip_and_logical_capacity_failure_preserve_source() {
        let (base, root, q) = fixture(false);
        let payload = (0..256 * 1024).map(|i| (i % 256) as u8).collect::<Vec<_>>();
        q.snddtaq(&payload).unwrap();
        drop(q);
        let package = base.path().join("blob.bin");
        let captured = capture(&root, "QGPL/QUEUE", &package).unwrap();
        assert!(
            load(&package, &captured.sha256)
                .unwrap()
                .manifest
                .files
                .iter()
                .any(|f| f.path.starts_with("blobs/"))
        );
        let dest = target(base.path(), &root, "target");
        restore(&dest, &package, &captured.sha256).unwrap();
        let q = DataQueue::open(&dest.join("QGPL/QUEUE")).unwrap();
        assert_eq!(q.rcvdtaq(0).unwrap(), payload);
        drop(q);
        let q = DataQueue::open(&root.join("QGPL/QUEUE")).unwrap();
        q.snddtaq(&vec![0; 1024 * 1024 + 1]).unwrap();
        let before = q.read_all().unwrap();
        drop(q);
        let oversized = base.path().join("too-large.bin");
        assert!(capture(&root, "QGPL/QUEUE", &oversized).is_err());
        assert!(!oversized.exists());
        let q = DataQueue::open(&root.join("QGPL/QUEUE")).unwrap();
        assert_eq!(q.read_all().unwrap(), before);
    }
}
