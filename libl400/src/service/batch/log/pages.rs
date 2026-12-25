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
    pub(super) sha256: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Page {
    version: u32,
    job: u64,
    session: crate::scheduler::SessionId,
    number: usize,
    events: Vec<Event>,
}

pub(super) fn digest(data: &[u8]) -> String {
    Sha256::digest(data)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn path(root: &Path, job: u64, index: usize) -> io::Result<std::path::PathBuf> {
    if index >= MAX_PAGES - 1 {
        return Err(invalid("Job history archive quota exceeded"));
    }
    Ok(root.join(format!(".scheduler/logs/{job}.events.page-{index:04}.json")))
}

fn payload(h: &History, index: usize) -> io::Result<Vec<u8>> {
    let start = index * MAX_EVENTS;
    let events = h
        .events
        .get(start..start + MAX_EVENTS)
        .ok_or_else(|| invalid("Incomplete job history archive page"))?;
    serde_json::to_vec(&Page {
        version: 1,
        job: h.number,
        session: h.session.clone(),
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
        return Err(invalid("Unsafe job history page"));
    }
    crate::persistence::read_bounded(f, MAX_BYTES as u64)
}

pub(super) fn read(
    directory: &Path,
    h: &History,
    index: usize,
    reference: &PageRef,
) -> io::Result<Vec<Event>> {
    let data = bytes(&path(directory, h.number, index)?)?;
    decode(&data, h, index, reference)
}

/// Existing page format checked entirely in memory; no publish, repair, path
/// lookup, unreferenced-page handling or recovery is performed.
pub(super) fn decode(
    data: &[u8],
    h: &History,
    index: usize,
    reference: &PageRef,
) -> io::Result<Vec<Event>> {
    if data.len() > MAX_BYTES || index >= MAX_PAGES - 1 {
        return Err(invalid("Job history page capacity exceeded"));
    }
    if digest(data) != reference.sha256 {
        return Err(invalid("Job history page digest mismatch"));
    }
    let page: Page = serde_json::from_slice(data).map_err(invalid)?;
    if page.version != 1
        || page.job != h.number
        || page.session != h.session
        || page.number != index
        || page.events.len() != MAX_EVENTS
    {
        return Err(invalid("Job history page identity/sequence mismatch"));
    }
    Ok(page.events)
}

struct Pending(std::path::PathBuf);
impl Drop for Pending {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

pub(super) fn publish(directory: &Path, h: &History, index: usize) -> io::Result<PageRef> {
    let target = path(directory, h.number, index)?;
    let data = payload(h, index)?;
    if data.len() > MAX_BYTES {
        return Err(invalid("Job history page byte quota exceeded"));
    }
    match bytes(&target) {
        Ok(previous) if previous == data => {}
        Ok(_) => {
            return Err(invalid("Existing job history page differs; no replacement"));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let (pending, mut file) = loop {
                let n = NEXT.fetch_add(1, Ordering::Relaxed);
                let temporary = directory.join(format!(
                    ".scheduler/logs/.job-history-page-{}-{n}.tmp",
                    std::process::id()
                ));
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
            fs::File::open(directory.join(".scheduler/logs"))?.sync_all()?;
        }
        Err(error) => return Err(error),
    }
    Ok(PageRef {
        sha256: digest(&data),
    })
}

pub(super) fn verify_entry(root: &Path, h: &History, index: usize) -> io::Result<()> {
    entry_position(h, index)?;
    verify_bytes(h, index, &bytes(&path(root, h.number, index)?)?)
}
fn entry_position(h: &History, index: usize) -> io::Result<()> {
    if index >= MAX_PAGES - 1 {
        return Err(invalid("Job history archive quota exceeded"));
    }
    if index > h.pages.len()
        || (index == h.pages.len() && h.events.len() != (index + 1) * MAX_EVENTS)
    {
        return Err(invalid("Unexpected unreferenced job history page"));
    }
    Ok(())
}

/// Exact existing comparison separated from filesystem access. No adoption,
/// selection, writing, deletion or recovery occurs when this function returns.
pub(super) fn verify_bytes(h: &History, index: usize, data: &[u8]) -> io::Result<()> {
    entry_position(h, index)?;
    // The filesystem wrapper checks ownership/linkage/mode. This pure check
    // enforces exact committed-prefix bytes and the existing byte bound only.
    if data.len() > MAX_BYTES || data != payload(h, index)? {
        return Err(invalid(
            "Unreferenced history page is not the committed prefix",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod pure_tests {
    use super::*;
    #[test]
    fn whole_directory_validation_preserves_the_existing_archive_path_capacity() {
        let h = History {
            version: 2,
            number: 3,
            session: "a".repeat(32).try_into().unwrap(),
            pages: (0..MAX_PAGES - 1)
                .map(|_| PageRef {
                    sha256: "a".repeat(64),
                })
                .collect(),
            events: (1..=MAX_HISTORY_EVENTS as u64)
                .map(|n| Event {
                    sequence: n,
                    request: n,
                    command: "CALL".into(),
                    depth: 0,
                    code: None,
                    reference: None,
                })
                .collect(),
        };
        let bytes = payload(&h, MAX_PAGES - 1).unwrap();
        assert!(verify_bytes(&h, MAX_PAGES - 1, &bytes).is_err());
    }
}
