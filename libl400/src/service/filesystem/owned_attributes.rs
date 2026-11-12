//! One real CHGOBJD producer. No replay, authority import or namespace retirement.
mod contract;
mod inspect;
mod provenance;
use super::*;
pub(super) use inspect::historical_text;
pub(crate) use inspect::inspect_retained_attributes;
#[cfg(test)]
pub(crate) use inspect::{
    Attribute, CatalogIdentity, Decision, Delivery, DispositionBlocker, Inspection, Location,
    Match, Provenance, RecordedIdentity, Relation, Sample, Snapshot, Status,
};
pub(in crate::service) use provenance::PublicationRegistry;
use std::{
    ffi::{CStr, CString, OsStr, OsString},
    io::Write,
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::ffi::OsStringExt,
    },
};
use xattr::FileExt;

fn denied(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, message)
}
fn open(path: &Path, directory: bool) -> io::Result<File> {
    fs::OpenOptions::new()
        .read(true)
        .custom_flags(
            libc::O_NOFOLLOW
                | libc::O_NONBLOCK
                | libc::O_CLOEXEC
                | if directory { libc::O_DIRECTORY } else { 0 },
        )
        .open(path)
}
fn same_file(file: &File, path: &Path) -> io::Result<()> {
    let held = file.metadata()?;
    let current = fs::symlink_metadata(path)?;
    if current.file_type().is_symlink()
        || (held.dev(), held.ino()) != (current.dev(), current.ino())
    {
        return Err(denied("Original attribute resource changed"));
    }
    Ok(())
}
fn file_id(file: &File) -> io::Result<String> {
    match file.get_xattr(ID_ATTR)? {
        Some(bytes) => String::from_utf8(bytes).map_err(|_| invalid("Invalid original object ID")),
        None => {
            let m = file.metadata()?;
            Ok(format!("FS:{}:{}", m.dev(), m.ino()))
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Access {
    Mutation,
    ReadOnly,
}

struct Guard {
    access: Access,
    object: File,
    library: File,
    pending: File,
    audit: File,
    root: PathBuf,
    path: PathBuf,
    library_path: PathBuf,
    logical_library: String,
    library_id: String,
    expected_id: String,
    object_type: Vec<u8>,
    context: crate::context::ExecutionContext,
    // Genuine original authority outlives every descriptor and journal value.
    lifetime: crate::service::lifetime::Lease,
}
impl Guard {
    fn capture(root: &Path, path: &Path, expected_id: &str, library: &str) -> io::Result<Self> {
        Self::capture_as(root, path, expected_id, library, Access::Mutation)
    }
    fn capture_as(
        root: &Path,
        path: &Path,
        expected_id: &str,
        library: &str,
        access: Access,
    ) -> io::Result<Self> {
        let lifetime = crate::storage::runtime_lifetime()
            .ok_or_else(|| denied("Original runtime scope required for CHGOBJD"))?;
        lifetime.check_root(root)?;
        lifetime.check_catalog_origins()?;
        let context =
            crate::context::current().ok_or_else(|| denied("Authenticated context required"))?;
        let relative_path = relative(root, path)?;
        let path = resolve(root, &relative_path)?;
        let library_path = crate::object::resolve_library_path(root, library).map_err(invalid)?;
        // QSYS is the logical authorization library for a *LIB object.
        let object = open(&path, false)?;
        let metadata = object.metadata()?;
        if (!metadata.is_file() && !metadata.is_dir())
            || (metadata.is_file() && metadata.nlink() != 1)
        {
            return Err(denied("Unsupported or aliased attribute resource"));
        }
        let object_type = object
            .get_xattr("user.l400.objtype")?
            .ok_or_else(|| denied("Object type required"))?;
        if object_type == b"*LIB" {
            if library != "QSYS" || path.parent() != Some(root) {
                return Err(denied("Library origin mismatch"));
            }
        } else if path.parent() != Some(library_path.as_path()) {
            return Err(denied("Object library origin mismatch"));
        }
        let logical_library = library.to_owned();
        let library = open(&library_path, true)?;
        let library_id = file_id(&library)?;
        let pending = lifetime.original_catalog_directory(false)?.try_clone()?;
        let audit = lifetime.original_catalog_directory(true)?.try_clone()?;
        let guard = Self {
            access,
            object,
            library,
            pending,
            audit,
            root: root.into(),
            path,
            library_path,
            logical_library,
            library_id,
            expected_id: expected_id.into(),
            object_type,
            context,
            lifetime,
        };
        guard.check()?;
        Ok(guard)
    }
    fn check(&self) -> io::Result<()> {
        self.lifetime.check_root(&self.root)?;
        self.lifetime.check_catalog_origins()?;
        let caller =
            crate::storage::runtime_lifetime().ok_or_else(|| denied("Original scope lost"))?;
        if !self.lifetime.same_original(&caller) {
            return Err(denied("Foreign original scope"));
        }
        let current =
            crate::context::current().ok_or_else(|| denied("Authenticated context lost"))?;
        if current.root != self.root
            || current.qtemp != self.context.qtemp
            || current.identity.profile != self.context.identity.profile
            || current.identity.uid != self.context.identity.uid
            || current.identity.owner != self.context.identity.owner
            || current.identity.group_ids != self.context.identity.group_ids
            || current.identity.groups != self.context.identity.groups
        {
            return Err(denied("Attribute caller changed"));
        }
        same_file(&self.object, &self.path)?;
        let metadata = self.object.metadata()?;
        if metadata.is_file() && metadata.nlink() != 1 {
            return Err(denied("Original attribute resource gained aliases"));
        }
        same_file(&self.library, &self.library_path)?;
        if file_id(&self.library)? != self.library_id
            || file_id(&self.object)? != self.expected_id
            || self.object.get_xattr("user.l400.objtype")?.as_deref()
                != Some(self.object_type.as_slice())
            || self.library.get_xattr("user.l400.objtype")?.as_deref() != Some(b"*LIB")
        {
            return Err(denied("Original attribute catalog binding changed"));
        }
        let (object_authority, library_authority) = match self.access {
            Access::Mutation => (
                crate::auth::L400Authority::All,
                crate::auth::L400Authority::Change,
            ),
            Access::ReadOnly => (
                crate::auth::L400Authority::Use,
                crate::auth::L400Authority::Use,
            ),
        };
        for (path, required) in [
            (&self.path, object_authority),
            (&self.library_path, library_authority),
        ] {
            if !crate::auth::check_authority_for_identity(path, &self.context.identity, required)
                .map_err(invalid)?
            {
                return Err(denied("Attribute authority revoked"));
            }
        }
        same_file(&self.object, &self.path)?;
        same_file(&self.library, &self.library_path)?;
        self.lifetime.check_catalog_origins()
    }
    fn first_pending_name(&self) -> io::Result<Option<OsString>> {
        self.check()?;
        // A fresh open description avoids a shared directory-stream offset.
        let fd = unsafe {
            libc::openat(
                self.pending.as_raw_fd(),
                c".".as_ptr(),
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            )
        };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let directory = unsafe { libc::fdopendir(fd) };
        if directory.is_null() {
            let error = io::Error::last_os_error();
            unsafe {
                libc::close(fd);
            }
            return Err(error);
        }
        struct Close(*mut libc::DIR);
        impl Drop for Close {
            fn drop(&mut self) {
                unsafe {
                    libc::closedir(self.0);
                }
            }
        }
        let _close = Close(directory);
        loop {
            unsafe {
                *libc::__errno_location() = 0;
            }
            let entry = unsafe { libc::readdir(directory) };
            if entry.is_null() {
                let error = io::Error::last_os_error();
                if error.raw_os_error() != Some(0) {
                    return Err(error);
                }
                self.check()?;
                return Ok(None);
            }
            let name = unsafe { CStr::from_ptr((*entry).d_name.as_ptr()) }.to_bytes();
            if name != b"." && name != b".." {
                self.check()?;
                return Ok(Some(OsString::from_vec(name.to_vec())));
            }
        }
    }

    fn publish(&self, audit: bool, id: &str, payload: &[u8]) -> io::Result<File> {
        if self.access != Access::Mutation {
            return Err(denied("Read-only origin cannot publish"));
        }
        self.check()?;
        let directory = if audit { &self.audit } else { &self.pending };
        let temporary = CString::new(format!(".l400-owned-{id}.tmp")).map_err(invalid)?;
        let name = CString::new(format!("{id}.json")).map_err(invalid)?;
        let fd = unsafe {
            libc::openat(
                directory.as_raw_fd(),
                temporary.as_ptr(),
                libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_CLOEXEC,
                0o600,
            )
        };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let mut file = unsafe { File::from_raw_fd(fd) };
        // Any error retains even a partial temporary. Never reset uncertain IO.
        self.check()?;
        file.write_all(payload)?;
        file.sync_all()?;
        observe(if audit {
            "audit_before_rename"
        } else {
            "intent_before_rename"
        })?;
        self.check()?;
        self.verify_named_record(directory, &temporary, &file, payload)?;
        if unsafe {
            libc::renameat2(
                directory.as_raw_fd(),
                temporary.as_ptr(),
                directory.as_raw_fd(),
                name.as_ptr(),
                libc::RENAME_NOREPLACE,
            )
        } != 0
        {
            return Err(io::Error::last_os_error());
        }
        observe(if audit {
            "audit_after_rename"
        } else {
            "intent_after_rename"
        })?;
        self.verify_record(audit, id, &file, payload)?;
        directory.sync_all()?;
        self.verify_record(audit, id, &file, payload)?;
        self.check()?;
        observe("publication_validated")?;
        self.check()?;
        // No fallible producer step follows advisory issuance.
        provenance::issue(self, audit, id, &file, payload);
        Ok(file)
    }
    fn verify_record(
        &self,
        audit: bool,
        id: &str,
        original: &File,
        payload: &[u8],
    ) -> io::Result<()> {
        let directory = if audit { &self.audit } else { &self.pending };
        let name = CString::new(format!("{id}.json")).map_err(invalid)?;
        self.verify_named_record(directory, &name, original, payload)
    }
    fn verify_named_record(
        &self,
        directory: &File,
        name: &CString,
        original: &File,
        payload: &[u8],
    ) -> io::Result<()> {
        self.check()?;
        let fd = unsafe {
            libc::openat(
                directory.as_raw_fd(),
                name.as_ptr(),
                libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC,
            )
        };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let observed = unsafe { File::from_raw_fd(fd) };
        let a = original.metadata()?;
        let b = observed.metadata()?;
        if !b.is_file()
            || b.nlink() != 1
            || b.uid() != a.uid()
            || b.mode() & 0o077 != 0
            || (a.dev(), a.ino()) != (b.dev(), b.ino())
        {
            return Err(denied("Original catalog record replaced; retained"));
        }
        if crate::persistence::read_bounded(observed, 1_000_000)? != payload {
            return Err(invalid(
                "Original catalog record contents changed; retained",
            ));
        }
        self.check()
    }
    fn remove_own_intent(&self, id: &str, original: &File, payload: &[u8]) -> io::Result<()> {
        if self.access != Access::Mutation {
            return Err(denied("Read-only origin cannot remove an intent"));
        }
        self.verify_record(false, id, original, payload)?;
        let name = CString::new(format!("{id}.json")).map_err(invalid)?;

        // Only this invocation's checked transient, after a complete audit copy.
        // The checks and unlink are not atomic against non-cooperating actors.
        if unsafe { libc::unlinkat(self.pending.as_raw_fd(), name.as_ptr(), 0) } != 0 {
            return Err(io::Error::last_os_error());
        }
        self.pending.sync_all()?;
        self.check()
    }
}

pub(crate) fn change_text_as_original(
    root: &Path,
    path: &Path,
    expected_id: &str,
    library: &str,
    text: &str,
) -> io::Result<()> {
    if text.chars().count() > 256 || text.contains('\0') {
        return Err(invalid("Invalid object text"));
    }
    let guard = Guard::capture(root, path, expected_id, library)?;
    let _exclusive = guard
        .lifetime
        .original_catalog_text_gate()?
        .try_lock()
        .map_err(|error| match error {
            std::sync::TryLockError::WouldBlock => io::Error::new(
                io::ErrorKind::WouldBlock,
                "Original attribute producer busy; no effect",
            ),
            std::sync::TryLockError::Poisoned(_) => {
                denied("Original attribute producer unwound; inspect retained state")
            }
        })?;
    guard.check()?;

    if let Some(name) = guard.first_pending_name()? {
        // Inspection cannot clear the refusal, even when it observes absence.
        let observation =
            super::inspect_retained_attributes(root, path, expected_id, library, &name)?;
        return Err(invalid(format!(
            "Catalog evidence retained; {}",
            observation.summary()
        )));
    }

    let mut values: BTreeMap<String, Option<Vec<u8>>> = BTreeMap::from([
        (
            crate::object::L400_TEXT_ATTR.into(),
            Some(text.as_bytes().to_vec()),
        ),
        (
            crate::object::L400_CHANGED_ATTR.into(),
            Some(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_err(invalid)?
                    .as_secs()
                    .to_string()
                    .into_bytes(),
            ),
        ),
    ]);
    if guard.object.get_xattr(ID_ATTR)?.is_none() {
        values.insert(ID_ATTR.into(), Some(guard.expected_id.as_bytes().to_vec()));
    }
    let before = values
        .keys()
        .map(|name| Ok((name.clone(), guard.object.get_xattr(name)?)))
        .collect::<io::Result<_>>()?;
    observe("before_origin_capture")?;
    let origin = contract::Origin::capture(&guard)?;
    let mut operation = Operation {
        version: 2,
        id: random_id()?,
        actor_uid: guard.context.identity.uid,
        profile: guard.context.identity.profile.clone(),
        job: guard
            .context
            .qtemp
            .parent()
            .and_then(Path::file_name)
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .into(),
        command: "CHGOBJD".into(),
        recorded_at: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(invalid)?
            .as_secs(),
        next: 0,
        actions: vec![Action::Attributes {
            path: relative(root, &guard.path)?,
            identity: {
                let m = guard.object.metadata()?;
                Identity {
                    device: m.dev(),
                    inode: m.ino(),
                }
            },
            before,
            values,
        }],
    };
    if operation.job.len() != 32 || !operation.job.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(invalid("Original session namespace required"));
    }
    let payload = contract::encode(&operation, &origin)?;
    if payload.len() > 1_000_000 {
        return Err(invalid("Catalog change exceeds journal limit"));
    }
    observe("prepared")?;
    guard.check()?;
    let intent = guard.publish(false, &operation.id, &payload)?;
    observe("intent_published")?;
    guard.verify_record(false, &operation.id, &intent, &payload)?;
    let Action::Attributes { values, before, .. } = &operation.actions[0] else {
        unreachable!()
    };
    for (name, value) in values {
        if ![
            crate::object::L400_TEXT_ATTR,
            crate::object::L400_CHANGED_ATTR,
            ID_ATTR,
        ]
        .contains(&name.as_str())
        {
            return Err(invalid("Unsupported original attribute plan"));
        }
        guard.check()?;
        guard.verify_record(false, &operation.id, &intent, &payload)?;
        if guard.object.get_xattr(name)? != before[name] {
            return Err(invalid("Attribute preimage changed; intent retained"));
        }
        observe("validated")?;
        if let Some(value) = value {
            guard.object.set_xattr(name, value)?;
        } else {
            return Err(invalid("Text producer cannot remove attributes"));
        }
        observe("written")?;
        if name == crate::object::L400_TEXT_ATTR {
            observe("text_written")?;
        }
        guard.check()?;
    }
    guard.object.sync_all()?;
    observe("effect_synced")?;
    guard.check()?;
    for (name, value) in values {
        guard.check()?;
        if guard.object.get_xattr(name)? != *value {
            return Err(invalid("Attribute observation changed; intent retained"));
        }
    }
    operation.next = 1;
    let audit = contract::encode(&operation, &origin)?;
    if audit.len() > 1_000_000 {
        return Err(invalid("Catalog audit exceeds limit"));
    }
    let published = guard.publish(true, &operation.id, &audit)?;
    observe("audit_published")?;
    guard.check()?;
    guard.verify_record(true, &operation.id, &published, &audit)?;
    guard.remove_own_intent(&operation.id, &intent, &payload)?;
    observe("intent_removed")?;
    guard.check()
}

#[cfg(test)]
type Observer = (&'static str, Box<dyn FnOnce() -> io::Result<()>>);
#[cfg(test)]
thread_local! { static OBSERVER: std::cell::RefCell<Option<Observer>> = const {std::cell::RefCell::new(None)}; }
#[cfg(test)]
pub(crate) fn with_attribute_observer<T>(
    stage: &'static str,
    observer: impl FnOnce() -> io::Result<()> + 'static,
    run: impl FnOnce() -> T,
) -> T {
    struct Restore(Option<Observer>);
    impl Drop for Restore {
        fn drop(&mut self) {
            OBSERVER.with(|slot| *slot.borrow_mut() = self.0.take());
        }
    }
    let _restore = Restore(OBSERVER.with(|slot| slot.replace(Some((stage, Box::new(observer))))));
    run()
}
fn observe(_stage: &str) -> io::Result<()> {
    #[cfg(test)]
    {
        let observer = OBSERVER.with(|slot| {
            let mut value = slot.borrow_mut();
            if value.as_ref().is_some_and(|(stage, _)| *stage == _stage) {
                value.take()
            } else {
                None
            }
        });
        if let Some((_, observer)) = observer {
            return observer();
        }
    }
    Ok(())
}
