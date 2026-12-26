//! One typed area and its captured private library. Offline callers acquire
//! the root lease. Interactive commands also require a catalog writer guard.
pub(in crate::service) mod commands;
mod files;
pub(in crate::service) mod mixed;
mod remap;
use super::{Area, Kind, VALUE_ATTR, catalog};
use crate::{
    component_backup::{CatalogEntry, ProfileBindings, observed_identity},
    postgres::backup::Identity,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    ffi::CString,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::{
        fd::AsRawFd,
        unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    },
    path::Path,
};
use xattr::FileExt;
const LIMIT: u64 = 1024 * 1024;
const EMPTY: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
fn bad(s: impl std::fmt::Display) -> io::Error {
    io::Error::other(s.to_string())
}
fn digest(b: &[u8]) -> String {
    Sha256::digest(b)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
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
fn qualified(s: &str) -> io::Result<(&str, &str)> {
    let (lib, name) = s
        .split_once('/')
        .ok_or_else(|| bad("Qualified LIB/AREA required"))?;
    for part in [lib, name] {
        crate::object::validate_object_name(part).map_err(bad)?;
        if part != part.to_ascii_uppercase() {
            return Err(bad("Canonical uppercase LIB/AREA required"));
        }
    }
    if lib == "QTEMP" {
        return Err(bad("Cold component requires persistent library, not QTEMP"));
    }
    Ok((lib, name))
}
fn private_dir(p: &Path) -> io::Result<File> {
    let f = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(p)?;
    let m = f.metadata()?;
    if m.uid() != unsafe { libc::geteuid() } || m.mode() & 0o7777 != 0o700 {
        return Err(bad("Private operator-owned mode0700 directory required"));
    }
    Ok(f)
}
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
fn same_dir(f: &File, p: &Path) -> io::Result<()> {
    let a = f.metadata()?;
    let b = fs::symlink_metadata(p)?;
    if !b.is_dir()
        || b.file_type().is_symlink()
        || (a.dev(), a.ino(), a.uid(), a.gid(), a.mode())
            != (b.dev(), b.ino(), b.uid(), b.gid(), b.mode())
    {
        return Err(bad("Component directory identity changed"));
    }
    Ok(())
}
fn attributes(f: &File) -> io::Result<BTreeMap<String, Vec<u8>>> {
    let mut out = BTreeMap::new();
    let mut total = 0;
    for name in f.list_xattr()? {
        let name = name
            .to_str()
            .ok_or_else(|| bad("NonUTF8 attribute"))?
            .to_string();
        let value = f
            .get_xattr(&name)?
            .ok_or_else(|| bad("Attribute disappeared"))?;
        total += name.len() + value.len();
        if name == crate::auth::L400_AUTH_LIST_ATTR
            || !name.starts_with("user.l400.")
            || name.len() > 255
            || value.len() > 65536
            || total > 128 * 1024
            || out.len() >= 128
        {
            return Err(bad("Unsupported or excessive component attributes"));
        }
        out.insert(name, value);
    }
    Ok(out)
}
fn entry(f: &File, path: String, directory: bool) -> io::Result<CatalogEntry> {
    let m = f.metadata()?;
    if m.is_dir() != directory || (!directory && (!m.is_file() || m.nlink() != 1 || m.len() != 0)) {
        return Err(bad("Data area requires empty regular single-link carrier"));
    }
    Ok(CatalogEntry {
        path,
        directory,
        uid: m.uid(),
        gid: m.gid(),
        mode: m.mode() & 0o7777,
        attributes: attributes(f)?,
        content: if directory { None } else { Some(EMPTY.into()) },
    })
}
fn context(root: &Path, lib: &str) -> io::Result<crate::context::ExecutionContext> {
    Ok(crate::context::ExecutionContext {
        identity: crate::identity::account_identity(unsafe { libc::geteuid() }, unsafe {
            libc::getegid()
        })?,
        root: root.to_path_buf(),
        qtemp: root.join("QTEMP"),
        current_library: lib.into(),
        library_list: vec![lib.into(), "QSYS".into()],
    })
}
fn observe(root: &Path, area: &str, actual: Option<&Path>) -> io::Result<Vec<CatalogEntry>> {
    let (lib, _) = qualified(area)?;
    let ctx = context(root, lib)?;
    let libpath = root.join(lib);
    let path = actual
        .map(Path::to_path_buf)
        .unwrap_or_else(|| root.join(area));
    let rootfd = private_dir(root)?;
    let library = private_dir(&libpath)?;
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(&path)?;
    let before = stamp(&file.metadata()?);
    let lib_before = stamp(&library.metadata()?);
    let result = vec![
        entry(&library, lib.into(), true)?,
        entry(&file, area.into(), false)?,
    ];
    crate::context::with_context(&ctx, || -> io::Result<()> {
        for (path, pinned) in [(&libpath, &library), (&path, &file)] {
            if !crate::auth::check_authority_for_identity(
                path,
                &ctx.identity,
                crate::auth::L400Authority::All,
            )
            .map_err(bad)?
            {
                return Err(bad(
                    "Component capture/restore requires library and area *ALL",
                ));
            }
            // Owner *ALL alone does not certify a canonical persisted manifest.
            // Recheck both the library and the area projection without repair.
            let grants = crate::auth::get_object_authorities(path).map_err(bad)?;
            for (key, value) in crate::auth::authority_attributes(path, &grants).map_err(bad)? {
                if pinned.get_xattr(&key)?.as_ref() != Some(&value) {
                    return Err(bad("Component library/area authority projection differs"));
                }
            }
        }
        let snapshot = catalog::snapshot(&path).map_err(bad)?;
        if result[1].attributes.get(VALUE_ATTR) != Some(&snapshot.payload) {
            return Err(bad("Observed data-area generation changed"));
        }
        Ok(())
    })?;
    same_dir(&rootfd, root)?;
    same_dir(&library, &libpath)?;
    if before != stamp(&file.metadata()?)
        || before != stamp(&fs::symlink_metadata(&path)?)
        || lib_before != stamp(&library.metadata()?)
    {
        return Err(bad("Data-area catalog changed during capture"));
    }
    Ok(result)
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Package {
    format: u32,
    platform: String,
    area: String,
    identity: Identity,
    profile_bindings: ProfileBindings,
    catalog: Vec<CatalogEntry>,
}
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Summary {
    pub sha256: String,
    pub area: String,
    pub data_type: String,
    pub value_bytes: usize,
    pub precision: Option<u8>,
    pub scale: Option<u8>,
}
fn id(e: &CatalogEntry) -> io::Result<Vec<u8>> {
    let id = e
        .attributes
        .get(crate::object::L400_ID_ATTR)
        .ok_or_else(|| bad("Durable catalog identity required"))?;
    if id.len() != 32
        || !id
            .iter()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    {
        return Err(bad("Durable lowerhex catalog identity required"));
    }
    Ok(id.clone())
}
fn shape(p: &Package) -> io::Result<Area> {
    let (lib, _) = qualified(&p.area)?;
    if p.format != 1 || p.platform != platform() || p.catalog.len() != 2 {
        return Err(bad("Unsupported typed data-area component format/platform"));
    }
    for (e, path, kind, directory) in [
        (&p.catalog[0], lib, b"*LIB".as_slice(), true),
        (&p.catalog[1], p.area.as_str(), b"*DTAARA".as_slice(), false),
    ] {
        if e.path != path
            || e.directory != directory
            || e.mode != if directory { 0o700 } else { 0o600 }
            || e.uid != unsafe { libc::geteuid() }
            || e.gid != unsafe { libc::getegid() }
            || e.content.as_deref() != if directory { None } else { Some(EMPTY) }
            || e.attributes.get("user.l400.objtype").map(Vec::as_slice) != Some(kind)
            || e.attributes.len() > 128
        {
            return Err(bad("Invalid private typed data-area catalog envelope"));
        }
        let mut total = 0;
        for (key, value) in &e.attributes {
            total += key.len() + value.len();
            if key == crate::auth::L400_AUTH_LIST_ATTR
                || !key.starts_with("user.l400.")
                || key.len() > 255
                || key.contains('\0')
                || value.len() > 65536
                || total > 128 * 1024
            {
                return Err(bad("Invalid component attributes"));
            }
        }
    }
    if id(&p.catalog[0])? == id(&p.catalog[1])? {
        return Err(bad("Ambiguous library/area identities"));
    }
    let raw = p.catalog[1]
        .attributes
        .get(VALUE_ATTR)
        .ok_or_else(|| bad("Missing typed area payload"))?;
    let area = Area::decode(raw).map_err(bad)?;
    if area.encode() != *raw {
        return Err(bad("Noncanonical typed area payload"));
    }
    let (identity, bindings) = observed_identity(&p.catalog, &[])?;
    if identity != p.identity || bindings != p.profile_bindings {
        return Err(bad(
            "Component NSS/identity/boot domain differs; no remapping",
        ));
    }
    Ok(area)
}
fn summary(p: &Package, sha256: String) -> io::Result<Summary> {
    let area = shape(p)?;
    let (precision, scale) = match area.1 {
        Kind::Decimal(spec) => (Some(spec.precision), Some(spec.scale)),
        _ => (None, None),
    };
    Ok(Summary {
        sha256,
        area: p.area.clone(),
        data_type: area.type_name().into(),
        value_bytes: area.0.len(),
        precision,
        scale,
    })
}
fn set_attrs(f: &File, entry: &CatalogEntry) -> io::Result<()> {
    for (key, value) in &entry.attributes {
        f.set_xattr(key, value)?;
    }
    f.set_permissions(fs::Permissions::from_mode(entry.mode))?;
    Ok(())
}
fn validate(p: &Package) -> io::Result<()> {
    shape(p)?;
    let temp = crate::component_backup::private_stage()
        .prefix("l400-dtaara-validate-")
        .tempdir()?;
    let root = temp.path();
    let (lib, _) = qualified(&p.area)?;
    fs::create_dir(root.join(lib))?;
    fs::set_permissions(root.join(lib), fs::Permissions::from_mode(0o700))?;
    let library = private_dir(&root.join(lib))?;
    set_attrs(&library, &p.catalog[0])?;
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(root.join(&p.area))?;
    set_attrs(&file, &p.catalog[1])?;
    if observe(root, &p.area, None)? != p.catalog {
        return Err(bad(
            "Materialized component metadata or canonical value differs",
        ));
    }
    Ok(())
}
fn load(input: &Path, expected: &str) -> io::Result<(Package, String)> {
    let bytes = read_verified(input, expected, LIMIT)?;
    Ok((decode(&bytes, false)?, expected.into()))
}

fn read_verified(input: &Path, expected: &str, limit: u64) -> io::Result<Vec<u8>> {
    if expected.len() != 64
        || !expected
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    {
        return Err(bad("Expected lowercase SHA256 required"));
    }
    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(input)?;
    let before = file.metadata()?;
    if !before.is_file()
        || before.nlink() != 1
        || before.uid() != unsafe { libc::geteuid() }
        || before.mode() & 0o7777 != 0o600
        || before.len() == 0
        || before.len() > limit
    {
        return Err(bad("Private single-link bounded component file required"));
    }
    let mut bytes = Vec::new();
    Read::by_ref(&mut file)
        .take(limit + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit
        || stamp(&before) != stamp(&file.metadata()?)
        || stamp(&before) != stamp(&fs::symlink_metadata(input)?)
    {
        return Err(bad("Component file changed during read"));
    }
    let hash = digest(&bytes);
    if hash != expected {
        return Err(bad("Component SHA256 differs"));
    }
    Ok(bytes)
}

fn decode(bytes: &[u8], revalidate: bool) -> io::Result<Package> {
    decode_authorized(bytes, revalidate, None)
}

fn decode_authorized(
    bytes: &[u8],
    revalidate: bool,
    mapping: Option<&remap::Mapping>,
) -> io::Result<Package> {
    if bytes.len() as u64 > LIMIT {
        return Err(bad("Oversized data-area save"));
    }
    let mut p: Package = serde_json::from_slice(bytes).map_err(bad)?;
    if serde_json::to_vec(&p).map_err(bad)? != bytes {
        return Err(bad("Noncanonical or ambiguous component JSON"));
    }
    if let Some(mapping) = mapping {
        mapping.object(&mut p.catalog, &mut p.identity, &mut p.profile_bindings)?;
    }
    if revalidate {
        let (live, _) = observed_identity(&p.catalog, &[])?;
        if !p.identity.matches_for_save(&live, true) {
            return Err(bad("Current identity mapping differs"));
        }
        p.identity = live;
    }
    validate(&p)?;
    Ok(p)
}
/// Snapshot one cold area, including its canonical CHAR/LGL/DEC payload in xattrs.
pub fn capture(root: &Path, area: &str, output: &Path) -> io::Result<Summary> {
    let pinned = private_dir(root)?;
    let root = fs::canonicalize(root)?;
    same_dir(&pinned, &root)?;
    let _lease = crate::service::lock_catalog_root(&root)?;
    same_dir(&pinned, &root)?;
    capture_locked(&root, area, output)
}

fn capture_locked(root: &Path, area: &str, output: &Path) -> io::Result<Summary> {
    let pinned = private_dir(root)?;
    let root = fs::canonicalize(root)?;
    same_dir(&pinned, &root)?;
    crate::service::require_component_catalog_ready(&root)?;
    let catalog = observe(&root, area, None)?;
    let (identity, profile_bindings) = observed_identity(&catalog, &[])?;
    let p = Package {
        format: 1,
        platform: platform(),
        area: area.into(),
        identity,
        profile_bindings,
        catalog,
    };
    validate(&p)?;
    let bytes = serde_json::to_vec(&p).map_err(bad)?;
    if bytes.len() as u64 > LIMIT {
        return Err(bad("Typed component exceeds1MiB"));
    }
    let parent = output
        .parent()
        .ok_or_else(|| bad("Private output parent required"))?;
    let parentfd = private_dir(parent)?;
    let mut staged = tempfile::NamedTempFile::new_in(parent)?;
    staged
        .as_file()
        .set_permissions(fs::Permissions::from_mode(0o600))?;
    staged.write_all(&bytes)?;
    staged.as_file().sync_all()?;
    if observe(&root, area, None)? != p.catalog {
        return Err(bad("Source catalog changed before backup publication"));
    }
    shape(&p)?;
    crate::service::require_component_catalog_ready(&root)?;
    same_dir(&pinned, &root)?;
    same_dir(&parentfd, parent)?;
    staged.persist_noclobber(output).map_err(bad)?;
    parentfd.sync_all().map_err(|e| {
        bad(format!(
            "Component published; parent sync uncertain, preserve output and inspect: {e}"
        ))
    })?;
    summary(&p, digest(&bytes))
}
pub fn verify(input: &Path, expected: &str) -> io::Result<Summary> {
    let (p, hash) = load(input, expected)?;
    summary(&p, hash)
}
fn absent(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        _ => Err(bad(
            "Area restore requires absent target; never overwrite or adopt",
        )),
    }
}
fn ids(root: &File, p: &Package) -> io::Result<()> {
    let (lib, _) = qualified(&p.area)?;
    crate::component_backup::require_unique_catalog_ids(
        root,
        &BTreeMap::from([
            (id(&p.catalog[0])?, Some(lib.into())),
            (id(&p.catalog[1])?, None),
        ]),
    )
}
fn publish(parent: &File, stage: &File, name: &str) -> io::Result<()> {
    publish_from(parent, stage, "object", name)
}
fn publish_from(parent: &File, stage: &File, source: &str, name: &str) -> io::Result<()> {
    let name = CString::new(name).map_err(bad)?;
    let source = CString::new(source).map_err(bad)?;
    if unsafe {
        crate::util::renameat2(
            stage.as_raw_fd(),
            source.as_ptr(),
            parent.as_raw_fd(),
            name.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    } != 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
/// Restore only an absent area; the matching captured library must exist already.
pub fn restore(root: &Path, input: &Path, expected: &str) -> io::Result<Summary> {
    restore_inner(root, input, expected, |_| Ok(()))
}
/// Opt-in recovery of one absent private library and its one captured typed area.
/// Existing libraries still require an exact match. No QSYS or uncaptured objects.
pub fn restore_with_library(root: &Path, input: &Path, expected: &str) -> io::Result<Summary> {
    restore_selected(root, input, expected, true, |_| Ok(()))
}
fn restore_inner(
    root: &Path,
    input: &Path,
    expected: &str,
    before_publish: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<Summary> {
    restore_selected(root, input, expected, false, before_publish)
}
fn restore_selected(
    root: &Path,
    input: &Path,
    expected: &str,
    restore_library: bool,
    before_publish: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<Summary> {
    let (p, hash) = load(input, expected)?;
    let rootfd = private_dir(root)?;
    let root = fs::canonicalize(root)?;
    same_dir(&rootfd, &root)?;
    let _lease = crate::service::lock_catalog_root(&root)?;
    same_dir(&rootfd, &root)?;
    restore_locked(&root, p, hash, restore_library, before_publish)
}

fn restore_locked(
    root: &Path,
    p: Package,
    hash: String,
    restore_library: bool,
    before_publish: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<Summary> {
    let (lib, name) = qualified(&p.area)?;
    let rootfd = private_dir(root)?;
    let root = fs::canonicalize(root)?;
    same_dir(&rootfd, &root)?;
    crate::service::require_component_catalog_ready(&root)?;
    let libpath = root.join(lib);
    let library = match private_dir(&libpath) {
        Ok(file) => file,
        Err(error) if restore_library && error.kind() == io::ErrorKind::NotFound => {
            return restore_missing_library(&root, &rootfd, &p, hash, before_publish);
        }
        Err(error) => return Err(error),
    };
    if entry(&library, lib.into(), true)? != p.catalog[0] {
        return Err(bad("Independently restored identical library required"));
    }
    let target = root.join(&p.area);
    absent(&target)?;
    ids(&rootfd, &p)?;
    let staged = crate::component_backup::private_stage()
        .prefix(".dtaara-restore-")
        .tempdir_in(&libpath)?;
    let staged_dir = private_dir(staged.path())?;
    let path = staged.path().join("object");
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(&path)?;
    set_attrs(&file, &p.catalog[1])?;
    file.sync_all()?;
    staged_dir.sync_all()?;
    let generation = stamp(&file.metadata()?);
    let publication = (|| -> io::Result<()> {
        before_publish(staged.path())?;
        same_dir(&rootfd, &root)?;
        same_dir(&library, &libpath)?;
        same_dir(&staged_dir, staged.path())?;
        if generation != stamp(&file.metadata()?)
            || generation != stamp(&fs::symlink_metadata(&path)?)
        {
            return Err(bad("Staged area identity or generation changed"));
        }
        let names = fs::read_dir(staged.path())?
            .map(|e| e.map(|e| e.file_name()))
            .collect::<io::Result<Vec<_>>>()?;
        if names != [std::ffi::OsString::from("object")] {
            return Err(bad("Unexpected data-area staged inventory"));
        }
        if observe(&root, &p.area, Some(&path))? != p.catalog {
            return Err(bad("Restored typed generation or library differs"));
        }
        shape(&p)?;
        crate::service::require_component_catalog_ready(&root)?;
        ids(&rootfd, &p)?;
        absent(&target)?;
        publish(&library, &staged_dir, name)
    })();
    if let Err(error) = publication {
        let retained = staged.keep();
        return Err(bad(format!(
            "Area publication not acknowledged; staging preserved at {}. Inspect staging and destination before retry: {error}",
            retained.display()
        )));
    }
    library.sync_all().map_err(|e| {
        bad(format!(
            "Area restore published; directory sync uncertain, preserve target and inspect: {e}"
        ))
    })?;
    summary(&p, hash)
}

fn one_child(path: &Path, name: &str) -> io::Result<()> {
    let names = fs::read_dir(path)?
        .map(|e| e.map(|e| e.file_name()))
        .collect::<io::Result<Vec<_>>>()?;
    if names != [std::ffi::OsString::from(name)] {
        return Err(bad("Unexpected staged library/area inventory"));
    }
    Ok(())
}
fn absent_ids(root: &File, p: &Package) -> io::Result<()> {
    crate::component_backup::require_unique_catalog_ids(
        root,
        &BTreeMap::from([(id(&p.catalog[0])?, None), (id(&p.catalog[1])?, None)]),
    )
}
fn restore_missing_library(
    root: &Path,
    rootfd: &File,
    p: &Package,
    hash: String,
    before_publish: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<Summary> {
    let (lib, name) = qualified(&p.area)?;
    if lib == "QSYS" {
        return Err(bad(
            "QSYS requires independent recovery; no library shell import",
        ));
    }
    absent(&root.join(lib))?;
    absent_ids(rootfd, p)?;
    let staged = crate::component_backup::private_stage()
        .prefix(".dtaara-library-restore-")
        .tempdir_in(root)?;
    let stagefd = private_dir(staged.path())?;
    let libpath = staged.path().join(lib);
    fs::create_dir(&libpath)?;
    fs::set_permissions(&libpath, fs::Permissions::from_mode(0o700))?;
    let library = private_dir(&libpath)?;
    set_attrs(&library, &p.catalog[0])?;
    let path = libpath.join(name);
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(&path)?;
    set_attrs(&file, &p.catalog[1])?;
    file.sync_all()?;
    library.sync_all()?;
    stagefd.sync_all()?;
    let generation = stamp(&file.metadata()?);
    let lib_generation = stamp(&library.metadata()?);
    let publication = (|| -> io::Result<()> {
        before_publish(&libpath)?;
        same_dir(rootfd, root)?;
        same_dir(&stagefd, staged.path())?;
        same_dir(&library, &libpath)?;
        if generation != stamp(&file.metadata()?)
            || generation != stamp(&fs::symlink_metadata(&path)?)
            || lib_generation != stamp(&library.metadata()?)
            || lib_generation != stamp(&fs::symlink_metadata(&libpath)?)
        {
            return Err(bad("Staged library/area identity or generation changed"));
        }
        one_child(staged.path(), lib)?;
        one_child(&libpath, name)?;
        if observe(staged.path(), &p.area, None)? != p.catalog {
            return Err(bad("Restored library/typed area metadata differs"));
        }
        shape(p)?;
        crate::service::require_component_catalog_ready(root)?;
        absent_ids(rootfd, p)?;
        absent(&root.join(lib))?;
        publish_from(rootfd, &stagefd, lib, lib)
    })();
    if let Err(error) = publication {
        let retained = staged.keep();
        return Err(bad(format!(
            "Area/library publication not acknowledged; staging preserved at {}. Inspect staging and destination before retry: {error}",
            retained.display()
        )));
    }
    rootfd.sync_all().map_err(|e| {
        bad(format!(
            "Area/library restore published; root sync uncertain, preserve target and inspect: {e}"
        ))
    })?;
    summary(p, hash)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::ffi::OsStrExt;
    #[test]
    fn explicit_ipl_revalidation_still_requires_the_same_principals_and_maps() {
        let root = fixture("TYPE(*DEC) LEN(8 2) VALUE(123.45)");
        let saves = tempfile::tempdir().unwrap();
        let file = saves.path().join("area");
        capture(root.path(), "QGPL/AREA", &file).unwrap();
        let mut package = serde_json::from_slice::<Package>(&fs::read(&file).unwrap()).unwrap();
        let mut identity = serde_json::to_value(&package.identity).unwrap();
        identity["boot"] = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee\n".into();
        package.identity = serde_json::from_value(identity.clone()).unwrap();
        let different = serde_json::to_vec(&package).unwrap();
        assert!(decode(&different, false).is_err());
        assert!(decode(&different, true).is_ok());
        for field in ["uid_map", "gid_map", "namespace", "boot"] {
            let mut altered = identity.clone();
            altered[field] = "different".into();
            package.identity = serde_json::from_value(altered).unwrap();
            assert!(decode(&serde_json::to_vec(&package).unwrap(), true).is_err());
        }
        identity["users"] = serde_json::json!([]);
        package.identity = serde_json::from_value(identity).unwrap();
        assert!(decode(&serde_json::to_vec(&package).unwrap(), true).is_err());
    }

    fn fixture(definition: &str) -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        let ctx = context(root.path(), "QGPL").unwrap();
        crate::context::with_context(&ctx, || {
            super::super::super::filesystem::recover(root.path()).unwrap();
            fs::create_dir(root.path().join("QGPL")).unwrap();
            fs::set_permissions(root.path().join("QGPL"), fs::Permissions::from_mode(0o700))
                .unwrap();
            crate::object::catalog_object(&root.path().join("QGPL"), "*LIB", None, None).unwrap();
            super::super::execute(
                None,
                "CRTDTAARA",
                &format!("DTAARA(QGPL/AREA) {definition}"),
            )
            .unwrap();
        });
        root
    }
    fn target(p: &Package) -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("QGPL")).unwrap();
        fs::set_permissions(root.path().join("QGPL"), fs::Permissions::from_mode(0o700)).unwrap();
        set_attrs(
            &File::open(root.path().join("QGPL")).unwrap(),
            &p.catalog[0],
        )
        .unwrap();
        root
    }
    #[test]
    fn missing_library_opt_in_recovers_only_captured_area_and_preserves_existing_mode() {
        for definition in [
            "TYPE(*CHAR) LEN(8) VALUE(ORIGINAL)",
            "TYPE(*LGL) LEN(1) VALUE(1)",
            "TYPE(*DEC) LEN(18 2) VALUE(-9007199254740992.03)",
        ] {
            let source = fixture(definition);
            fs::write(source.path().join("QGPL/UNSAVED"), b"source only").unwrap();
            let out = tempfile::tempdir().unwrap();
            let package = out.path().join("component");
            let saved = capture(source.path(), "QGPL/AREA", &package).unwrap();
            let (p, _) = load(&package, &saved.sha256).unwrap();
            let missing = tempfile::tempdir().unwrap();
            fs::write(missing.path().join("OTHER"), b"unrelated target").unwrap();
            assert!(restore(missing.path(), &package, &saved.sha256).is_err());
            assert!(!missing.path().join("QGPL").exists());
            assert_eq!(
                restore_with_library(missing.path(), &package, &saved.sha256).unwrap(),
                saved
            );
            assert_eq!(
                observe(missing.path(), "QGPL/AREA", None).unwrap(),
                p.catalog
            );
            one_child(&missing.path().join("QGPL"), "AREA").unwrap();
            assert_eq!(
                fs::read(missing.path().join("OTHER")).unwrap(),
                b"unrelated target"
            );
            assert_eq!(
                fs::read(source.path().join("QGPL/UNSAVED")).unwrap(),
                b"source only"
            );
            let inode = fs::metadata(missing.path().join("QGPL/AREA"))
                .unwrap()
                .ino();
            assert!(restore_with_library(missing.path(), &package, &saved.sha256).is_err());
            assert_eq!(
                fs::metadata(missing.path().join("QGPL/AREA"))
                    .unwrap()
                    .ino(),
                inode
            );
            let existing = target(&p);
            assert_eq!(
                restore_with_library(existing.path(), &package, &saved.sha256).unwrap(),
                saved
            );
        }
    }
    #[test]
    fn missing_library_rejects_identity_aliases_pending_and_qsys_without_adoption() {
        let source = fixture("TYPE(*CHAR) LEN(4) VALUE(TEST)");
        let out = tempfile::tempdir().unwrap();
        let package = out.path().join("component");
        let saved = capture(source.path(), "QGPL/AREA", &package).unwrap();
        let (mut p, _) = load(&package, &saved.sha256).unwrap();
        for identity in [id(&p.catalog[0]).unwrap(), id(&p.catalog[1]).unwrap()] {
            let root = tempfile::tempdir().unwrap();
            let alias = root.path().join("ALIAS");
            fs::write(&alias, b"preserve alias").unwrap();
            xattr::set(&alias, crate::object::L400_ID_ATTR, &identity).unwrap();
            assert!(restore_with_library(root.path(), &package, &saved.sha256).is_err());
            assert!(!root.path().join("QGPL").exists());
            assert_eq!(fs::read(&alias).unwrap(), b"preserve alias");
        }
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join(".catalog-pending")).unwrap();
        fs::write(
            root.path().join(".catalog-pending/marker"),
            b"preserve pending",
        )
        .unwrap();
        assert!(restore_with_library(root.path(), &package, &saved.sha256).is_err());
        assert!(!root.path().join("QGPL").exists());
        assert_eq!(
            fs::read(root.path().join(".catalog-pending/marker")).unwrap(),
            b"preserve pending"
        );
        p.area = "QSYS/AREA".into();
        p.catalog[0].path = "QSYS".into();
        p.catalog[1].path = p.area.clone();
        validate(&p).unwrap();
        let bytes = serde_json::to_vec(&p).unwrap();
        let qsys = out.path().join("qsys");
        fs::write(&qsys, &bytes).unwrap();
        fs::set_permissions(&qsys, fs::Permissions::from_mode(0o600)).unwrap();
        let root = tempfile::tempdir().unwrap();
        assert!(restore_with_library(root.path(), &qsys, &digest(&bytes)).is_err());
        assert!(!root.path().join("QSYS").exists());
    }
    #[test]
    fn new_library_final_boundary_preserves_intruders_changes_collisions_and_replaced_names() {
        let source = fixture("TYPE(*CHAR) LEN(4) VALUE(TEST)");
        let out = tempfile::tempdir().unwrap();
        let package = out.path().join("component");
        let saved = capture(source.path(), "QGPL/AREA", &package).unwrap();
        for fault in 0..7 {
            let root = tempfile::tempdir().unwrap();
            let result = restore_selected(root.path(), &package, &saved.sha256, true, |lib| {
                match fault {
                    0 => xattr::set(lib.join("AREA"), VALUE_ATTR, b"bad")?,
                    1 => fs::write(lib.join("UNIQUE"), b"preserve intruder")?,
                    2 => {
                        fs::create_dir(root.path().join("QGPL"))?;
                        fs::write(root.path().join("QGPL/UNIQUE"), b"preserve target")?;
                    }
                    3 => {
                        fs::create_dir(root.path().join(".catalog-pending"))?;
                        fs::write(root.path().join(".catalog-pending/marker"), b"pending")?;
                    }
                    4 => {
                        fs::rename(lib, lib.parent().unwrap().join(".held-library"))?;
                        fs::create_dir(lib)?;
                        fs::write(lib.join("UNIQUE"), b"preserve replacement library")?;
                    }
                    5 => {
                        fs::rename(lib.join("AREA"), lib.join(".held-area"))?;
                        fs::write(lib.join("AREA"), b"preserve replacement area")?;
                    }
                    _ => xattr::set(lib, crate::auth::L400_AUTH_MANIFEST_ATTR, b"invalid")?,
                }
                Ok(())
            });
            assert!(
                result
                    .unwrap_err()
                    .to_string()
                    .contains("staging preserved")
            );
            if fault == 2 {
                assert_eq!(
                    fs::read(root.path().join("QGPL/UNIQUE")).unwrap(),
                    b"preserve target"
                );
            } else {
                assert!(!root.path().join("QGPL").exists());
            }
            let stage = fs::read_dir(root.path())
                .unwrap()
                .map(|e| e.unwrap().path())
                .find(|p| {
                    p.file_name()
                        .unwrap()
                        .as_bytes()
                        .starts_with(b".dtaara-library-restore-")
                })
                .unwrap();
            assert!(stage.exists());
            if fault == 1 {
                assert_eq!(
                    fs::read(stage.join("QGPL/UNIQUE")).unwrap(),
                    b"preserve intruder"
                );
            }
            if fault == 4 {
                assert!(stage.join(".held-library/AREA").exists());
            }
            if fault == 5 {
                assert!(stage.join("QGPL/.held-area").exists());
            }
        }
    }
    #[test]
    fn canonical_character_logical_decimal_components_restore_exactly_and_do_not_overwrite() {
        for definition in [
            "TYPE(*CHAR) LEN(8) VALUE(ORIGINAL)",
            "TYPE(*LGL) LEN(1) VALUE(1)",
            "TYPE(*DEC) LEN(18 2) VALUE(-9007199254740992.03)",
        ] {
            let source = fixture(definition);
            let output = tempfile::tempdir().unwrap();
            let path = output.path().join("snapshot");
            let captured = capture(source.path(), "QGPL/AREA", &path).unwrap();
            let (p, _) = load(&path, &captured.sha256).unwrap();
            assert_eq!(verify(&path, &captured.sha256).unwrap(), captured);
            let target = target(&p);
            assert_eq!(
                restore(target.path(), &path, &captured.sha256).unwrap(),
                captured
            );
            assert_eq!(
                observe(target.path(), "QGPL/AREA", None).unwrap(),
                p.catalog
            );
            assert_eq!(
                observe(source.path(), "QGPL/AREA", None).unwrap(),
                p.catalog
            );
            let before = stamp(&fs::metadata(target.path().join("QGPL/AREA")).unwrap());
            assert!(restore(target.path(), &path, &captured.sha256).is_err());
            assert_eq!(
                stamp(&fs::metadata(target.path().join("QGPL/AREA")).unwrap()),
                before
            );
        }
    }
    #[test]
    fn corrupt_source_value_or_metadata_is_never_repaired_or_captured() {
        let source = fixture("TYPE(*CHAR) LEN(4) VALUE(TEST)");
        let path = source.path().join("QGPL/AREA");
        let raw = xattr::get(&path, VALUE_ATTR).unwrap().unwrap();
        let output = tempfile::tempdir().unwrap();
        for (i, bytes) in [
            b"bad".as_slice(),
            b"L4A1\0\x04\xc3\xa9xx",
            b"L4A2L\0\x012",
            b"L4A3D\x04\x02\0\x05-0.00",
        ]
        .iter()
        .enumerate()
        {
            xattr::set(&path, VALUE_ATTR, bytes).unwrap();
            let target = output.path().join(format!("bad{i}"));
            assert!(capture(source.path(), "QGPL/AREA", &target).is_err());
            assert!(!target.exists());
            assert_eq!(xattr::get(&path, VALUE_ATTR).unwrap().unwrap(), *bytes);
        }
        xattr::set(&path, VALUE_ATTR, &raw).unwrap();
        xattr::set(&path, "user.l400.size", b"1").unwrap();
        assert!(capture(source.path(), "QGPL/AREA", &output.path().join("metadata")).is_err());
        assert_eq!(xattr::get(&path, "user.l400.size").unwrap().unwrap(), b"1");
    }
    #[test]
    fn self_consistent_invalid_archives_and_pending_sources_or_targets_refuse_without_publication()
    {
        let source = fixture("TYPE(*CHAR) LEN(4) VALUE(TEST)");
        let output = tempfile::tempdir().unwrap();
        let package = output.path().join("snapshot");
        let captured = capture(source.path(), "QGPL/AREA", &package).unwrap();
        for variant in 0..6 {
            let (mut p, _) = load(&package, &captured.sha256).unwrap();
            let target = target(&p);
            match variant {
                0 => p.format = 99,
                1 => p.catalog[1].mode = 0o755,
                2 => {
                    p.catalog[1]
                        .attributes
                        .insert(VALUE_ATTR.into(), b"invalid".to_vec());
                }
                3 => {
                    let identity = p.catalog[0].attributes[crate::object::L400_ID_ATTR].clone();
                    p.catalog[1]
                        .attributes
                        .insert(crate::object::L400_ID_ATTR.into(), identity);
                }
                4 => p.platform = "foreign".into(),
                _ => {
                    p.catalog[0].attributes.insert(
                        crate::auth::L400_AUTH_MANIFEST_ATTR.into(),
                        b"corrupt".to_vec(),
                    );
                }
            }
            let bytes = serde_json::to_vec(&p).unwrap();
            let path = output.path().join(format!("variant{variant}"));
            fs::write(&path, &bytes).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
            assert!(verify(&path, &digest(&bytes)).is_err());
            assert!(restore(target.path(), &path, &digest(&bytes)).is_err());
            assert!(!target.path().join("QGPL/AREA").exists());
        }
        let (p, _) = load(&package, &captured.sha256).unwrap();
        let target = target(&p);
        for root in [source.path(), target.path()] {
            fs::create_dir_all(root.join(".catalog-pending")).unwrap();
            fs::write(root.join(".catalog-pending/marker"), b"pending").unwrap();
        }
        assert!(capture(source.path(), "QGPL/AREA", &output.path().join("blocked")).is_err());
        assert!(restore(target.path(), &package, &captured.sha256).is_err());
        assert_eq!(
            fs::read(target.path().join(".catalog-pending/marker")).unwrap(),
            b"pending"
        );
    }
    #[test]
    fn final_boundary_preserves_changed_staging_collisions_pending_and_replaced_names() {
        let source = fixture("TYPE(*CHAR) LEN(4) VALUE(TEST)");
        let output = tempfile::tempdir().unwrap();
        let package = output.path().join("snapshot");
        let captured = capture(source.path(), "QGPL/AREA", &package).unwrap();
        let (p, _) = load(&package, &captured.sha256).unwrap();
        for fault in 0..5 {
            let target = target(&p);
            let lib = target.path().join("QGPL");
            let result = restore_inner(target.path(), &package, &captured.sha256, |stage| {
                match fault {
                    0 => {
                        xattr::set(
                            stage.join("object"),
                            VALUE_ATTR,
                            &Area::new(4, "EVIL").map_err(bad)?.encode(),
                        )?;
                    }
                    1 => fs::write(stage.join("UNIQUE"), b"preserve intruder")?,
                    2 => fs::write(lib.join("AREA"), b"preserve destination")?,
                    3 => {
                        fs::create_dir(target.path().join(".catalog-pending"))?;
                        fs::write(target.path().join(".catalog-pending/marker"), b"pending")?;
                    }
                    _ => {
                        fs::rename(stage, lib.join(".held-import"))?;
                        fs::create_dir(stage)?;
                        fs::write(stage.join("UNIQUE"), b"preserve replacement")?;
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
            if fault == 2 {
                assert_eq!(fs::read(lib.join("AREA")).unwrap(), b"preserve destination");
            } else {
                assert!(!lib.join("AREA").exists());
            }
            let retained = fs::read_dir(&lib)
                .unwrap()
                .find_map(|x| {
                    let x = x.ok()?;
                    x.file_name()
                        .as_bytes()
                        .starts_with(b".dtaara-restore-")
                        .then(|| x.path())
                })
                .unwrap();
            if fault == 1 {
                assert_eq!(
                    fs::read(retained.join("UNIQUE")).unwrap(),
                    b"preserve intruder"
                );
            }
            if fault == 4 {
                assert_eq!(
                    fs::read(retained.join("UNIQUE")).unwrap(),
                    b"preserve replacement"
                );
                assert!(lib.join(".held-import/object").exists());
            }
            assert_eq!(verify(&package, &captured.sha256).unwrap(), captured);
        }
    }
}
