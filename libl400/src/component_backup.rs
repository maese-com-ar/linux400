//! Shared identity observations for offline component snapshots. No remapping.
use crate::postgres::backup::{Identity, identity};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    os::unix::fs::PermissionsExt,
};

/// Create the directory private from the first syscall. A caller's normal
/// umask (002 or 022) must never expose temporary records or credentials.
pub(crate) fn private_stage() -> tempfile::Builder<'static, 'static> {
    let mut builder = tempfile::Builder::new();
    builder.permissions(std::fs::Permissions::from_mode(0o700));
    builder
}

fn invalid(s: impl ToString) -> io::Error {
    io::Error::other(s.to_string())
}
fn name(s: &str) -> io::Result<()> {
    crate::object::validate_object_name(s).map_err(invalid)
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CatalogEntry {
    pub(crate) path: String,
    pub(crate) directory: bool,
    pub(crate) uid: u32,
    pub(crate) gid: u32,
    pub(crate) mode: u32,
    pub(crate) attributes: BTreeMap<String, Vec<u8>>,
    pub(crate) content: Option<String>,
}
pub(crate) type ProfileBindings = Vec<(String, Option<(u32, u32)>)>;
type Subjects = (BTreeSet<u32>, BTreeSet<u32>, BTreeSet<String>);
pub(crate) fn catalog_subjects(c: &[CatalogEntry]) -> io::Result<Subjects> {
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
pub(crate) fn observed_identity(
    c: &[CatalogEntry],
    additional_uids: &[u32],
) -> io::Result<(Identity, ProfileBindings)> {
    let (mut uids, mut gids, profiles) = catalog_subjects(c)?;
    uids.insert(unsafe { libc::geteuid() });
    gids.insert(unsafe { libc::getegid() });
    uids.extend(additional_uids);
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

/// Offline caller holds the root lease. Expected paths are allowed exactly once;
/// None means an identity must be absent. Never follow catalog links or descend
/// into object internals, and bound the review to8192catalog entries.
pub(crate) fn require_unique_catalog_ids(
    root: &std::fs::File,
    expected: &BTreeMap<Vec<u8>, Option<String>>,
) -> io::Result<()> {
    use std::{
        ffi::CString,
        fs::{self, File},
        os::{
            fd::{AsRawFd, FromRawFd},
            unix::{ffi::OsStrExt, fs::MetadataExt},
        },
    };
    use xattr::FileExt;
    fn alias(file: &File) -> std::path::PathBuf {
        format!("/proc/self/fd/{}", file.as_raw_fd()).into()
    }
    fn open(parent: &File, entry: &fs::DirEntry) -> io::Result<File> {
        let kind = entry.file_type()?;
        if !kind.is_dir() && !kind.is_file() {
            return Err(invalid("Unsafe catalog entry during identity review"));
        }
        let name = CString::new(entry.file_name().as_bytes()).map_err(invalid)?;
        let fd = unsafe {
            libc::openat(
                parent.as_raw_fd(),
                name.as_ptr(),
                libc::O_RDONLY
                    | libc::O_NOFOLLOW
                    | libc::O_CLOEXEC
                    | libc::O_NONBLOCK
                    | if kind.is_dir() { libc::O_DIRECTORY } else { 0 },
            )
        };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let file = unsafe { File::from_raw_fd(fd) };
        let meta = file.metadata()?;
        if meta.is_dir() != kind.is_dir()
            || (!meta.is_dir() && (!meta.is_file() || meta.nlink() != 1))
        {
            return Err(invalid("Catalog identity carrier changed or linked"));
        }
        Ok(file)
    }
    let mut seen = BTreeSet::new();
    let mut count = 0;
    let mut check = |file: &File, path: String| -> io::Result<()> {
        count += 1;
        if count > 8192 {
            return Err(invalid("Catalog identity review capacity exceeded"));
        }
        if let Some(id) = file.get_xattr(crate::object::L400_ID_ATTR)?
            && let Some(allowed) = expected.get(&id)
            && (allowed.as_deref() != Some(path.as_str()) || !seen.insert(id))
        {
            return Err(invalid(
                "Captured identity already exists at another catalog path",
            ));
        }
        Ok(())
    };
    for entry in fs::read_dir(alias(root))? {
        let entry = entry?;
        if entry.file_name().as_bytes().starts_with(b".") {
            continue;
        }
        let name = entry
            .file_name()
            .to_str()
            .ok_or_else(|| invalid("NonUTF8 catalog name"))?
            .to_owned();
        let file = open(root, &entry)?;
        check(&file, name.clone())?;
        if file.metadata()?.is_dir()
            && file.get_xattr("user.l400.objtype")?.as_deref() == Some(b"*LIB")
        {
            for child in fs::read_dir(alias(&file))? {
                let child = child?;
                if child.file_name().as_bytes().starts_with(b".") {
                    continue;
                }
                let child_name = child
                    .file_name()
                    .to_str()
                    .ok_or_else(|| invalid("NonUTF8 catalog name"))?
                    .to_owned();
                let object = open(&file, &child)?;
                check(&object, format!("{name}/{child_name}"))?;
            }
        }
    }
    for (id, path) in expected {
        if path.is_some() && !seen.contains(id) {
            return Err(invalid("Expected catalog identity is absent"));
        }
    }
    Ok(())
}
