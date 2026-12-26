//! A live service lease, separate from the loader's attachment report.
use std::{
    fs::{File, OpenOptions},
    io::{self, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};

const RECORD: &str = "runtime-workers";
const VERSION: &str = "L400-WORKERS-1";

/// Called only after verifying the trusted loader and cgroup delegation.
/// The exclusive lock is retained by Service::run until shutdown.
pub(crate) fn publish(path: &Path, loader: &str) -> io::Result<File> {
    if path.file_name().and_then(|n| n.to_str()) != Some("loader-status")
        || unsafe { libc::geteuid() } != 0
    {
        return Err(io::Error::other(
            "Installed worker status requires the system loader",
        ));
    }
    let record = path.with_file_name(RECORD);
    let instance = super::process_instance(std::process::id()).map_err(io::Error::other)?;
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK)
        .open(record)?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.nlink() != 1 || meta.uid() != 0 || meta.mode() & 0o077 != 0 {
        return Err(io::Error::other("Invalid worker status"));
    }
    file.try_lock()?;
    if meta.len() != 0
        && !crate::persistence::read_bounded(&file, 512)?.starts_with(VERSION.as_bytes())
    {
        return Err(io::Error::other("Unexpected worker status record"));
    }
    use io::Seek;
    file.rewind()?;
    file.set_len(0)?;
    writeln!(file, "{VERSION} {loader} {instance}")?;
    Ok(file)
}

fn live(text: &str, loader: &str) -> bool {
    let Some(prefix) = text.strip_prefix(&format!("{VERSION} {loader} ")) else {
        return false;
    };
    let Some(instance) = prefix.strip_suffix('\n') else {
        return false;
    };
    let Some(pid) = instance.split(':').nth(2).and_then(|n| n.parse().ok()) else {
        return false;
    };
    super::process_instance(pid).is_ok_and(|now| now == instance)
}

pub(super) fn active(path: &Path, loader: &str) -> bool {
    let Ok(file) = super::trusted_status_file(&path.with_file_name(RECORD)) else {
        return false;
    };
    let Ok(bytes) = crate::persistence::read_bounded(&file, 512) else {
        return false;
    };
    std::str::from_utf8(&bytes).is_ok_and(|text| live(text, loader))
        && matches!(
            file.try_lock_shared(),
            Err(std::fs::TryLockError::WouldBlock)
        )
        && crate::service::job_cgroup::check_delegation().is_ok()
}

#[test]
fn same_live_service_and_loader_are_both_required() {
    let current = super::process_instance(std::process::id()).unwrap();
    let line = format!("{VERSION} original {current}\n");
    assert!(live(&line, "original"));
    assert!(!live(&line, "replacement"));
    assert!(!live(
        &format!("{VERSION} original {current}0\n"),
        "original"
    ));
    assert!(!live(&format!("{line}{line}"), "original"));
    assert!(!live("", "original"));
}
