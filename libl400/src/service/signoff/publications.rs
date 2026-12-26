//! Short-lived publication evidence. Never infer ownership from a directory
//! listing, a job name, an xattr or a journal on disk.
use super::{Namespace, Session, invalid, same};
use rustix::fs::{self, AtFlags, Dir, OFlags, ResolveFlags};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs::{File, Metadata};
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::sync::{Arc, MutexGuard};
use xattr::FileExt;

type Key = (u64, u64);
const LIMIT: usize = 64;
const RESOLVE: ResolveFlags = ResolveFlags::BENEATH
    .union(ResolveFlags::NO_SYMLINKS)
    .union(ResolveFlags::NO_XDEV);

thread_local! {
    static OWNER: RefCell<Option<Arc<Namespace>>> = const { RefCell::new(None) };
}

struct Scope(Option<Arc<Namespace>>);
impl Drop for Scope {
    fn drop(&mut self) {
        OWNER.replace(self.0.take());
    }
}

pub(in crate::service) fn with_owner<T>(
    session: &mut Session,
    f: impl FnOnce(&mut Session) -> T,
) -> T {
    let owner = if session.owns_directory && session.control.is_none() {
        session.terminal_namespace.clone()
    } else {
        None
    };
    let _scope = Scope(OWNER.replace(owner));
    f(session)
}

fn key(meta: &Metadata) -> Key {
    (meta.dev(), meta.ino())
}

fn retain() -> io::Error {
    invalid("Unverified temporary object requires retention")
}

#[derive(PartialEq, Eq)]
enum Kind {
    Area(Vec<u8>),
    Messages(Vec<u8>),
    Source(Vec<u8>),
    Member,
}

impl Kind {
    fn read(file: &File, member: bool) -> io::Result<Self> {
        let meta = file.metadata()?;
        if meta.uid() != unsafe { libc::geteuid() }
            || meta.mode() & 0o7022 != 0
            || file.get_xattr(crate::auth::L400_AUTH_LIST_ATTR)?.is_some()
            || (!meta.is_dir() && (!meta.is_file() || meta.nlink() != 1))
        {
            return Err(retain());
        }
        let tag = file.get_xattr(crate::zfs::L400_OBJTYPE_ATTR)?;
        let id = file.get_xattr(crate::object::L400_ID_ATTR)?;
        if member {
            return if meta.is_file()
                && id.is_none()
                && tag.is_none()
                && file.get_xattr("user.l400.srctype")?.is_some()
            {
                Ok(Self::Member)
            } else {
                Err(retain())
            };
        }
        let id = id
            .filter(|b| b.len() == 32 && b.iter().all(u8::is_ascii_hexdigit))
            .ok_or_else(retain)?;
        match tag.as_deref() {
            Some(b"*DTAARA") if meta.is_file() && meta.len() == 0 => Ok(Self::Area(id)),
            Some(b"*MSGF") if meta.is_file() && meta.len() == 0 => Ok(Self::Messages(id)),
            Some(b"*FILE")
                if meta.is_dir()
                    && file.get_xattr(crate::object::L400_OBJATTR_ATTR)?.as_deref()
                        == Some(b"SRC") =>
            {
                Ok(Self::Source(id))
            }
            _ => Err(retain()),
        }
    }
}

struct Witness {
    parent: Key,
    name: Vec<u8>,
    file: File,
    kind: Kind,
    stamp: (i64, i64),
}

impl Witness {
    fn check(&self, member: bool) -> io::Result<()> {
        let meta = self.file.metadata()?;
        // Publishing or removing a member changes the containing directory.
        // Each member has its own, independently retained file descriptor.
        if (!meta.is_dir() && (meta.ctime(), meta.ctime_nsec()) != self.stamp)
            || self.kind != Kind::read(&self.file, member)?
        {
            return Err(retain());
        }
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct Inventory(BTreeMap<Key, Witness>);

impl Namespace {
    pub(super) fn inventory(&self) -> io::Result<MutexGuard<'_, Inventory>> {
        self.issued.lock().map_err(|_| retain())
    }
}

impl Inventory {
    pub(super) fn check(&self, temp: &File, remove: bool) -> io::Result<()> {
        self.visit(temp, false, remove)
    }

    fn visit(&self, directory: &File, member: bool, remove: bool) -> io::Result<()> {
        // Finish the directory stream before removing any entry. Directory
        // offsets need not remain valid after a namespace change.
        let mut names = Vec::new();
        for entry in Dir::read_from(directory)? {
            let entry = entry?;
            let name = entry.file_name();
            if matches!(name.to_bytes(), b"." | b"..") {
                continue;
            }
            if names.len() >= LIMIT {
                return Err(retain());
            }
            names.push(name.to_owned());
        }
        for name in &names {
            let name = name.as_c_str();
            let current = || -> io::Result<File> {
                Ok(fs::openat2(
                    directory,
                    name,
                    OFlags::PATH | OFlags::CLOEXEC,
                    fs::Mode::empty(),
                    RESOLVE,
                )?
                .into())
            };
            let file = current()?;
            let object = self.0.get(&key(&file.metadata()?)).ok_or_else(retain)?;
            if object.parent != key(&directory.metadata()?) || object.name != name.to_bytes() {
                return Err(retain());
            }
            object.check(member)?;
            let flags = if matches!(object.kind, Kind::Source(_)) {
                self.visit(&object.file, true, remove)?;
                AtFlags::REMOVEDIR
            } else {
                AtFlags::empty()
            };
            if remove {
                same(&object.file, &current()?)?;
                object.check(member)?;
                fs::unlinkat(directory, name, flags)?;
            }
        }
        if remove {
            directory.sync_all()?;
        }
        Ok(())
    }
}

pub(in crate::service) struct Publication {
    owner: Arc<Namespace>,
    parent: Key,
    name: Vec<u8>,
    file: File,
    kind: Kind,
}

/// An unrecordable publication remains usable but must be retained at exit.
pub(in crate::service) fn prepare(
    job: &str,
    from: &Path,
    to: &Path,
    identity: Key,
    staged: bool,
) -> Option<Publication> {
    if !to.starts_with(".jobs") {
        return None;
    }
    let owner = OWNER.with(|cell| cell.borrow().clone())?;
    if owner.id != job {
        return None;
    }
    let base = Path::new(".jobs").join(job).join("QTEMP");
    let member = match to.strip_prefix(&base).ok()?.components().count() {
        1 => false,
        2 => true,
        _ => return None,
    };
    if !staged {
        // Only an already issued inode can move or refresh its change time.
        from.strip_prefix(&base).ok()?;
        owner
            .inventory()
            .ok()?
            .0
            .get(&identity)?
            .check(member)
            .ok()?;
    }
    let file: File = fs::openat2(
        &owner.root,
        from,
        OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK,
        fs::Mode::empty(),
        RESOLVE,
    )
    .ok()?
    .into();
    if key(&file.metadata().ok()?) != identity {
        return None;
    }
    let kind = Kind::read(&file, member).ok()?;
    let parent: File = fs::openat2(
        &owner.root,
        to.parent()?,
        OFlags::DIRECTORY | OFlags::PATH | OFlags::CLOEXEC,
        fs::Mode::empty(),
        RESOLVE,
    )
    .ok()?
    .into();
    Some(Publication {
        owner,
        file,
        kind,
        parent: key(&parent.metadata().ok()?),
        name: to.file_name()?.as_encoded_bytes().to_vec(),
    })
}

impl Publication {
    pub(in crate::service) fn complete(self) {
        let Self {
            owner,
            file,
            kind,
            parent,
            name,
        } = self;
        let Ok(mut inventory) = owner.inventory() else {
            return;
        };
        let Ok(meta) = file.metadata() else { return };
        if inventory.0.len() >= LIMIT {
            inventory
                .0
                .retain(|_, entry| entry.file.metadata().is_ok_and(|m| m.nlink() != 0));
        }
        let identity = key(&meta);
        if inventory.0.len() < LIMIT || inventory.0.contains_key(&identity) {
            let stamp = (meta.ctime(), meta.ctime_nsec());
            inventory.0.insert(
                identity,
                Witness {
                    file,
                    kind,
                    stamp,
                    parent,
                    name,
                },
            );
        }
    }
}
