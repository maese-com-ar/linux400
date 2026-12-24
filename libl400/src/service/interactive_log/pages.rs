//! Immutable, identity-bound pages. Publishing a page never replaces an
//! existing one; the small history header is the only commit point.
use super::*;
use sha2::{Digest, Sha256};
use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PageRef {
    sha256: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Page {
    version: u32,
    device: u64,
    inode: u64,
    session: crate::scheduler::SessionId,
    uid: u32,
    profile: String,
    number: usize,
    events: Vec<Event>,
}

fn digest(data: &[u8]) -> String {
    Sha256::digest(data)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub(super) fn path(directory: &Path, id: &str, index: usize) -> io::Result<PathBuf> {
    crate::scheduler::SessionId::try_from(id.to_string()).map_err(invalid)?;
    if index >= MAX_PAGES - 1 {
        return Err(invalid("Interactive history archive quota exceeded"));
    }
    Ok(directory.join(format!("{id}.page-{index:04}.json")))
}

fn payload(h: &History, index: usize) -> io::Result<Vec<u8>> {
    let start = index * MAX_EVENTS;
    let events = h
        .events
        .get(start..start + MAX_EVENTS)
        .ok_or_else(|| invalid("Incomplete interactive history archive page"))?;
    serde_json::to_vec(&Page {
        version: 1,
        device: h.device,
        inode: h.inode,
        session: h.session.clone(),
        uid: h.uid,
        profile: h.profile.clone(),
        number: index,
        events: events.to_vec(),
    })
    .map_err(invalid)
}

pub(super) fn bytes(path: &Path) -> io::Result<Vec<u8>> {
    let f = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let m = f.metadata()?;
    if !m.is_file()
        || m.nlink() != 1
        || m.uid() != unsafe { libc::geteuid() }
        || m.mode() & 0o077 != 0
    {
        return Err(invalid("Unsafe interactive history page"));
    }
    crate::persistence::read_bounded(f, MAX_BYTES)
}

pub(super) fn read(
    directory: &Path,
    h: &History,
    index: usize,
    reference: &PageRef,
) -> io::Result<Vec<Event>> {
    let data = bytes(&path(directory, h.session.as_str(), index)?)?;
    if digest(&data) != reference.sha256 {
        return Err(invalid("Interactive history page digest mismatch"));
    }
    let page: Page = serde_json::from_slice(&data).map_err(invalid)?;
    if page.version != 1
        || page.device != h.device
        || page.inode != h.inode
        || page.session != h.session
        || page.uid != h.uid
        || page.profile != h.profile
        || page.number != index
        || page.events.len() != MAX_EVENTS
    {
        return Err(invalid(
            "Interactive history page identity/sequence mismatch",
        ));
    }
    Ok(page.events)
}

struct Pending(PathBuf);
impl Drop for Pending {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

pub(super) fn publish(
    directory: &Path,
    h: &History,
    index: usize,
) -> io::Result<(PageRef, Vec<u8>)> {
    let target = path(directory, h.session.as_str(), index)?;
    let data = payload(h, index)?;
    if data.len() as u64 > MAX_BYTES {
        return Err(invalid("Interactive history page byte quota exceeded"));
    }
    match bytes(&target) {
        Ok(previous) if previous == data => {}
        Ok(_) => {
            return Err(invalid(
                "Existing interactive history page differs; no replacement",
            ));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let (pending, mut file) = loop {
                let n = NEXT.fetch_add(1, Ordering::Relaxed);
                let temporary =
                    directory.join(format!(".history-page-{}-{n}.tmp", std::process::id()));
                match fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o600)
                    .open(&temporary)
                {
                    Ok(file) => break (Pending(temporary), file),
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(e) => return Err(e),
                }
            };
            file.write_all(&data)?;
            file.sync_all()?;
            let from = std::ffi::CString::new(pending.0.as_os_str().as_bytes()).map_err(invalid)?;
            let to = std::ffi::CString::new(target.as_os_str().as_bytes()).map_err(invalid)?;
            if unsafe {
                crate::util::renameat2(
                    libc::AT_FDCWD,
                    from.as_ptr(),
                    libc::AT_FDCWD,
                    to.as_ptr(),
                    libc::RENAME_NOREPLACE,
                )
            } != 0
            {
                return Err(io::Error::last_os_error());
            }
            fs::File::open(directory)?.sync_all()?;
        }
        Err(error) => return Err(error),
    }
    Ok((
        PageRef {
            sha256: digest(&data),
        },
        data,
    ))
}

pub(super) fn verify_entry(manager: &Manager, h: &History, index: usize) -> io::Result<()> {
    if index > h.pages.len()
        || (index == h.pages.len() && h.events.len() != (index + 1) * MAX_EVENTS)
    {
        return Err(invalid("Unexpected unreferenced interactive history page"));
    }
    // Exact equality also checks ownership, linkage, mode and byte quota.
    if bytes(&path(&manager.directory, h.session.as_str(), index)?)? != payload(h, index)? {
        return Err(invalid(
            "Unreferenced history page is not the committed prefix",
        ));
    }
    Ok(())
}
