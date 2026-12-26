//! Only the live interactive owner can retire its own QTEMP publications.
//! Disconnects, Drop, batch and restart never acquire this authority.
mod publications;
pub(super) use publications::{prepare, with_owner};

use super::{Session, invalid};
use rustix::fs::{self, AtFlags, Dir, Mode, OFlags, RenameFlags, ResolveFlags};
use std::fs::File;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::sync::{Arc, RwLock};
use std::time::Duration;
use xattr::FileExt;

pub(super) struct Namespace {
    root: File,
    jobs: File,
    job: File,
    temp: File,
    id: String,
    library_id: Vec<u8>,
    issued: std::sync::Mutex<publications::Inventory>,
}

fn child(parent: &File, name: &str) -> io::Result<File> {
    let directory: File = fs::openat2(
        parent,
        name,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC | OFlags::NOFOLLOW,
        Mode::empty(),
        ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_XDEV,
    )?
    .into();
    let meta = directory.metadata()?;
    if meta.uid() != parent.metadata()?.uid() || meta.mode() & 0o077 != 0 {
        return Err(invalid("Job directory is not private"));
    }
    Ok(directory)
}

fn same(expected: &File, actual: &File) -> io::Result<()> {
    let a = expected.metadata()?;
    let b = actual.metadata()?;
    if a.nlink() == 0 || (a.dev(), a.ino()) != (b.dev(), b.ino()) {
        return Err(invalid("Job directory identity changed"));
    }
    Ok(())
}

fn only(directory: &File, permitted: Option<&[u8]>) -> io::Result<()> {
    let mut found = false;
    for entry in Dir::read_from(directory)? {
        let entry = entry?;
        let name = entry.file_name().to_bytes();
        if matches!(name, b"." | b"..") {
            continue;
        }
        if Some(name) != permitted || found {
            return Err(invalid("Private job storage requires retention"));
        }
        found = true;
    }
    if found != permitted.is_some() {
        return Err(invalid("Job directory contents changed"));
    }
    Ok(())
}

fn library_id(temp: &File) -> io::Result<Vec<u8>> {
    if temp.get_xattr(crate::zfs::L400_OBJTYPE_ATTR)?.as_deref() != Some(b"*LIB") {
        return Err(invalid("QTEMP library tag changed"));
    }
    temp.get_xattr(crate::object::L400_ID_ATTR)?
        .filter(|id| id.len() == 32 && id.iter().all(u8::is_ascii_hexdigit))
        .ok_or_else(|| invalid("QTEMP library identity missing"))
}

impl Namespace {
    pub(super) fn capture(session: &Session) -> io::Result<Arc<Self>> {
        let id = session.job_id.clone();
        if !session.owns_directory || id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(invalid("Missing original job directory"));
        }
        let jobs = child(session.lifetime.root_directory()?, ".jobs")?;
        let job = child(&jobs, &id)?;
        let meta = job.metadata()?;
        if session.directory_identity != Some((meta.dev(), meta.ino())) {
            return Err(invalid("Job directory was replaced"));
        }
        let temp = child(&job, "QTEMP")?;
        let library_id = library_id(&temp)?;
        let captured = Self {
            root: session.lifetime.root_directory()?.try_clone()?,
            jobs,
            job,
            temp,
            id,
            library_id,
            issued: Default::default(),
        };
        captured.verify(session, &captured.id)?;
        Ok(Arc::new(captured))
    }

    fn verify(&self, session: &Session, name: &str) -> io::Result<()> {
        session.lifetime.check_root(&session.context.root)?;
        if self.id != session.job_id
            || session.directory != session.context.root.join(".jobs").join(&self.id)
            || session.context.qtemp != session.directory.join("QTEMP")
            || !session.owns_directory
            || session.control.is_some()
            || session.call_depth != 0
            || session.end_cleanup_claimed
            || session.interactive_history_failed
        {
            return Err(invalid("Job no longer owns this temporary library"));
        }
        if let Some(guard) = &session.kernel_guard {
            guard.check()?;
        }
        same(
            &self.jobs,
            &child(session.lifetime.root_directory()?, ".jobs")?,
        )?;
        same(&self.job, &child(&self.jobs, name)?)?;
        same(&self.temp, &child(&self.job, "QTEMP")?)?;
        if self.library_id != library_id(&self.temp)? {
            return Err(invalid("QTEMP library identity changed"));
        }
        only(&self.job, Some(b"QTEMP"))?;
        self.inventory()?.check(&self.temp, false)
    }

    fn remove(self, session: &Session) -> io::Result<()> {
        self.verify(session, &self.id)?;
        // Never unlink the public name. Isolate the original without replacing
        // any entry, then recheck its identity through all held descriptors.
        let private = format!(".signoff-{}", self.id);
        fs::renameat_with(
            &self.jobs,
            self.id.as_str(),
            &self.jobs,
            private.as_str(),
            RenameFlags::NOREPLACE,
        )?;
        self.verify(session, &private)?;
        self.inventory()?.check(&self.temp, true)?;
        only(&self.temp, None)?;
        fs::unlinkat(&self.job, "QTEMP", AtFlags::REMOVEDIR)?;
        self.job.sync_all()?;
        same(&self.job, &child(&self.jobs, &private)?)?;
        fs::unlinkat(&self.jobs, private.as_str(), AtFlags::REMOVEDIR)?;
        self.jobs.sync_all()
    }
}

pub(super) fn retire(session: &mut Session, catalog: &RwLock<()>) -> io::Result<()> {
    if let Some(manager) = &session.messages {
        manager.stop_spool_session_checked(&session.job_id)?;
        if manager.has_session_writers(&session.job_id)? {
            return Err(invalid("Active writers require retention"));
        }
    }
    let _catalog = super::catalog_write_before_effect(catalog, Duration::from_secs(2))
        .map_err(|(_, message)| invalid(message))?;
    let original = session
        .terminal_namespace
        .take()
        .and_then(Arc::into_inner)
        .ok_or_else(|| invalid("Temporary library is still borrowed"))?;
    if super::filesystem::pending(&session.context.root)? {
        return Err(invalid("Unresolved catalog change requires retention"));
    }
    original.verify(session, &original.id)?;
    if let Some(job) = session.database.as_mut() {
        job.sign_off(&session.job_id, session.peer.uid)
            .map_err(io::Error::other)?;
        drop(session.database.take());
    }
    original.remove(session)
}
