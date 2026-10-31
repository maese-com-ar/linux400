//! Durable replacement of small runtime state files.

use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

#[cfg(test)]
thread_local! {
    static FAIL_AFTER_RENAME: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}
/// Fault model on a test thread's exact private path, after an actual rename.
/// It does not simulate power loss or certify physical durability.
#[cfg(test)]
pub(crate) struct AfterRenameFailure {
    previous: Option<PathBuf>,
    _thread: std::marker::PhantomData<std::rc::Rc<()>>,
}
#[cfg(test)]
pub(crate) fn fail_after_rename_once(path: &Path) -> AfterRenameFailure {
    let previous = FAIL_AFTER_RENAME.with(|slot| slot.replace(Some(path.to_path_buf())));
    AfterRenameFailure {
        previous,
        _thread: std::marker::PhantomData,
    }
}
#[cfg(test)]
impl Drop for AfterRenameFailure {
    fn drop(&mut self) {
        FAIL_AFTER_RENAME.with(|slot| *slot.borrow_mut() = self.previous.take());
    }
}

/// Enforce the byte limit on the stream, even when a file grows after fstat.
/// The extra byte detects overflow; partial data is never returned on failure.
pub(crate) fn read_bounded(reader: impl Read, limit: u64) -> io::Result<Vec<u8>> {
    let probe = limit
        .checked_add(1)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Invalid read limit"))?;
    let mut bytes = Vec::new();
    reader.take(probe).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Persistent input exceeds byte limit",
        ));
    }
    Ok(bytes)
}

struct PendingFile(PathBuf);

impl Drop for PendingFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Write, sync and rename within the destination directory, then sync that
/// directory. Readers see the previous complete value or the new complete value.
/// An error after rename means durability could not be confirmed; it is not safe
/// to infer that the previous value remains in place.
pub fn atomic_write(path: &Path, payload: &[u8], mode: u32) -> io::Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let directory = fs::File::open(parent)?;
    let (pending, mut file) = loop {
        let sequence = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
        let temporary = parent.join(format!(".l400-{}-{sequence}.tmp", std::process::id()));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(mode)
            .open(&temporary)
        {
            Ok(file) => break (PendingFile(temporary), file),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    };
    file.write_all(payload)?;
    file.sync_all()?;
    fs::rename(&pending.0, path)?;
    #[cfg(test)]
    if FAIL_AFTER_RENAME.with(|slot| {
        let mut selected = slot.borrow_mut();
        if selected.as_deref() == Some(path) {
            selected.take();
            true
        } else {
            false
        }
    }) {
        return Err(io::Error::other(
            "Test interruption after actual rename, before directory sync",
        ));
    }
    directory.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn bounded_reader_accepts_exact_limit_and_empty_stream() {
        assert_eq!(read_bounded(&b""[..], 0).unwrap(), b"");
        assert_eq!(read_bounded(&b"{}  "[..], 4).unwrap(), b"{}  ");
        assert_eq!(
            read_bounded(&b"x"[..], 0).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }

    #[test]
    fn growing_file_after_metadata_check_is_rejected_without_rewrite() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("state");
        fs::write(&path, b"{}").unwrap();
        let file = fs::File::open(&path).unwrap();
        assert!(file.metadata().unwrap().len() <= 8);
        // Deterministic growth in the fstat -> read window, with valid JSON
        // whitespace that a parser would otherwise accept beyond the limit.
        OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap()
            .write_all(b"       ")
            .unwrap();
        assert_eq!(
            read_bounded(file, 8).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(fs::read(&path).unwrap(), b"{}       ");
    }

    #[test]
    fn oversized_stream_reads_only_one_detection_byte() {
        struct Counted<'a>(&'a mut usize);
        impl Read for Counted<'_> {
            fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
                buffer.fill(b' ');
                *self.0 += buffer.len();
                Ok(buffer.len())
            }
        }
        let mut read = 0;
        assert_eq!(
            read_bounded(Counted(&mut read), 64).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(read, 65);
    }

    #[test]
    fn input_error_is_preserved_without_returning_a_partial_snapshot() {
        struct Failed;
        impl Read for Failed {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "read failed",
                ))
            }
        }
        let input = (&b"{}"[..]).chain(Failed);
        assert_eq!(
            read_bounded(input, 64).unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
    }

    #[test]
    fn concurrent_replacements_are_whole_and_private() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("state");
        atomic_write(&path, &[0; 8192], 0o600).unwrap();
        std::thread::scope(|scope| {
            for value in 1..=4 {
                let path = &path;
                scope.spawn(move || {
                    for _ in 0..10 {
                        atomic_write(path, &[value; 8192], 0o600).unwrap();
                        let bytes = fs::read(path).unwrap();
                        assert_eq!(bytes.len(), 8192);
                        assert!(bytes.iter().all(|byte| *byte == bytes[0]));
                    }
                });
            }
        });
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
    }

    #[test]
    fn failed_publish_cleans_up_staging_file() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("directory");
        fs::create_dir(&path).unwrap();
        assert!(atomic_write(&path, b"data", 0o600).is_err());
        assert!(path.is_dir());
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
    }
}
