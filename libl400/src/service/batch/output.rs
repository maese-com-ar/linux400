//! One native stdout/stderr file for the single top-level batch CALL. These
//! program-controlled bytes are separate from trusted command history.
use super::*;
use std::{
    ffi::CString,
    fs::File,
    io::Read,
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::fs::OpenOptionsExt,
    },
    path::PathBuf,
};

const MAX_VIEW: u64 = 128 * 1024;
pub(super) const MAX_MESSAGE: usize = 256 * 1024;

/// Cancellation can return a final service diagnostic before CALL reads the
/// child's output. Keep the diagnostic and the original bounded native prefix.
/// Never add program bytes to structured command history or settlement data.
pub(super) fn include_stopped(message: &mut Vec<u8>, result: &JobResult, native: &str) {
    if native.is_empty() || message.ends_with(native.as_bytes()) {
        return;
    }
    // CALL and the live output reader label the same truncated prefix differently.
    if let Some(prefix) = native.strip_suffix(TRUNCATED)
        && let Some(existing) = message.strip_suffix(b"\n[Program output truncated]")
        && existing.ends_with(prefix.as_bytes())
    {
        return;
    }
    let heading = format!("\nNative program output ({result:?}):\n");
    const LIMITED: &str = "\n[Native output limited by job log size]";
    let available = MAX_MESSAGE.saturating_sub(message.len() + heading.len());
    if native.len() > available && available <= LIMITED.len() {
        return;
    }
    message.extend_from_slice(heading.as_bytes());
    if native.len() <= available {
        message.extend_from_slice(native.as_bytes());
    } else {
        let end = native.floor_char_boundary(available - LIMITED.len());
        message.extend_from_slice(&native.as_bytes()[..end]);
        message.extend_from_slice(LIMITED.as_bytes());
    }
}
const TRUNCATED: &str = "\n[Native program output truncated at 128 KiB]";
fn name(number: u64, session: &crate::scheduler::SessionId) -> String {
    format!("{number}.{}.native-output", session.as_str())
}
fn directory(root: &Path) -> io::Result<File> {
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(root.join(".scheduler/logs"))?;
    let m = file.metadata()?;
    if m.uid() != unsafe { libc::geteuid() } || m.mode() & 0o077 != 0 {
        return Err(invalid("Unsafe native job-output directory"));
    }
    Ok(file)
}
fn checked(file: &File) -> io::Result<()> {
    let m = file.metadata()?;
    if !m.is_file()
        || m.nlink() != 1
        || m.uid() != unsafe { libc::geteuid() }
        || m.mode() & 0o077 != 0
    {
        return Err(invalid("Unsafe native job-output file"));
    }
    Ok(())
}
impl Manager {
    /// Called once, before spawning the primary process. Never truncate/adopt
    /// an older sink or turn an output failure into another program execution.
    pub(in crate::service) fn native_output(
        &self,
        session: &Session,
    ) -> io::Result<(PathBuf, File)> {
        let control = session
            .control
            .as_ref()
            .ok_or_else(|| invalid("Owned batch control required for native output"))?;
        let result = (|| {
            self.require_worker_health()?;
            if session.call_depth != 1
                || session.context.root != self.root
                || !Arc::ptr_eq(&control.store, &self.store)
                || control.launched.load(Ordering::Acquire)
            {
                return Err(invalid(
                    "Native output requires the unlaunched top-level batch CALL",
                ));
            }
            let bound = {
                let store = locked(&self.store)?;
                let snapshot = store.snapshot()?;
                let job = snapshot
                    .jobs
                    .get(&control.number)
                    .ok_or_else(|| invalid("Unknown native output job"))?;
                let binding = store
                    .session_binding(control.number)?
                    .ok_or_else(|| invalid("Native output requires durable session binding"))?;
                if job.state != JobState::Starting
                    || binding.session.as_str() != session.job_id
                    || binding.context.uid != session.peer.uid
                    || binding.context.profile != session.context.identity.profile
                    || job.context != binding.context
                {
                    return Err(invalid("Native output job/session association changed"));
                }
                verify_binding(session, Self::job_binding(job)?)?;
                binding.session.clone()
            };
            let _logs = locked(&self.logs)?;
            let parent = directory(&self.root)?;
            let filename = name(control.number, &bound);
            let encoded = CString::new(filename.as_bytes()).map_err(invalid)?;
            let fd = unsafe {
                libc::openat(
                    parent.as_raw_fd(),
                    encoded.as_ptr(),
                    libc::O_RDWR
                        | libc::O_CREAT
                        | libc::O_EXCL
                        | libc::O_APPEND
                        | libc::O_DSYNC
                        | libc::O_NOFOLLOW
                        | libc::O_NONBLOCK
                        | libc::O_CLOEXEC,
                    0o600,
                )
            };
            if fd < 0 {
                return Err(io::Error::last_os_error());
            }
            let file = unsafe { File::from_raw_fd(fd) };
            checked(&file)?;
            file.sync_all()?;
            parent.sync_all()?;
            Ok((self.root.join(".scheduler/logs").join(filename), file))
        })();
        if result.is_err() {
            control.log_failed.store(true, Ordering::Release);
            self.worker_failed.store(true, Ordering::Release);
        }
        result
    }
}
/// Live growth is allowed. The prefix is explicitly bounded; no completion,
/// immutable snapshot, or security-audit guarantee follows from these bytes.
pub(super) fn read(
    root: &Path,
    number: u64,
    session: &crate::scheduler::SessionId,
) -> io::Result<Option<String>> {
    let parent = directory(root)?;
    let filename = CString::new(name(number, session)).map_err(invalid)?;
    let fd = unsafe {
        libc::openat(
            parent.as_raw_fd(),
            filename.as_ptr(),
            libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC,
        )
    };
    if fd < 0 {
        let error = io::Error::last_os_error();
        return if error.kind() == io::ErrorKind::NotFound {
            Ok(None)
        } else {
            Err(error)
        };
    }
    let file = unsafe { File::from_raw_fd(fd) };
    checked(&file)?;
    let mut bytes = vec![];
    file.take(MAX_VIEW + 1).read_to_end(&mut bytes)?;
    let truncated = bytes.len() > MAX_VIEW as usize;
    bytes.truncate(MAX_VIEW as usize);
    let mut text = String::from_utf8_lossy(&bytes)
        .chars()
        .map(|c| {
            if c.is_control() && !matches!(c, '\n' | '\t') {
                ' '
            } else {
                c
            }
        })
        .collect::<String>();
    if truncated {
        text.push_str(TRUNCATED);
    }
    Ok(Some(text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::Write,
        os::unix::fs::{PermissionsExt, symlink},
    };
    fn admitted() -> (tempfile::TempDir, Arc<Manager>, Session, u64) {
        let (root, manager, mut session) = super::super::tests::fixture();
        let response = super::super::tests::request(
            &manager,
            &session,
            "SBMJOB",
            "CMD(CALL PGM(QGPL/TRUE)) JOB(OUTPUT)",
        )
        .unwrap();
        let number = response
            .message
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        let job = {
            let mut store = manager.store.lock().unwrap();
            let job = store.claim_next().unwrap().unwrap();
            assert_eq!(job.number, number);
            store
                .bind_session(
                    number,
                    session.job_id.clone().try_into().unwrap(),
                    &job.context,
                )
                .unwrap();
            job
        };
        session.context.current_library = job.context.current_library;
        session.context.library_list = job.context.library_list;
        session.control = Some(Control::new(manager.store.clone(), number));
        session.batch = Some(manager.clone());
        session.call_depth = 1;
        (root, manager, session, number)
    }
    #[test]
    fn native_output_is_private_synchronous_and_never_truncated_on_duplicate_prepare() {
        let (_root, manager, session, number) = admitted();
        let before = serde_json::to_vec(manager.store.lock().unwrap().snapshot().unwrap()).unwrap();
        let (path, mut file) = manager.native_output(&session).unwrap();
        file.write_all(b"before crash\n").unwrap();
        let flags = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETFL) };
        assert_ne!(flags & libc::O_DSYNC, 0);
        assert_ne!(flags & libc::O_APPEND, 0);
        assert_eq!(file.metadata().unwrap().mode() & 0o777, 0o600);
        let binding = manager
            .store
            .lock()
            .unwrap()
            .session_binding(number)
            .unwrap()
            .unwrap()
            .session
            .clone();
        assert_eq!(
            read(&manager.root, number, &binding).unwrap().unwrap(),
            "before crash\n"
        );
        assert!(manager.native_output(&session).is_err());
        assert_eq!(fs::read(path).unwrap(), b"before crash\n");
        assert!(
            session
                .control
                .as_ref()
                .unwrap()
                .log_failed
                .load(Ordering::Acquire)
        );
        assert_eq!(
            serde_json::to_vec(&manager.store.lock().unwrap().snapshot().unwrap()).unwrap(),
            before
        );
    }
    #[test]
    fn wrong_session_or_launched_control_refuses_output_before_effect() {
        for launched in [false, true] {
            let (_root, manager, mut session, number) = admitted();
            if launched {
                session
                    .control
                    .as_ref()
                    .unwrap()
                    .launched
                    .store(true, Ordering::Release);
            } else {
                session.job_id = "000000000000000000000000000000ff".into();
            }
            assert!(manager.native_output(&session).is_err());
            assert!(
                fs::read_dir(manager.root.join(".scheduler/logs"))
                    .unwrap()
                    .all(|p| !p
                        .unwrap()
                        .file_name()
                        .to_string_lossy()
                        .starts_with(&format!("{number}.")))
            );
            assert_eq!(
                manager.store.lock().unwrap().snapshot().unwrap().jobs[&number].state,
                JobState::Starting
            );
        }
    }
    #[test]
    fn interrupted_service_log_and_bound_output_survive_operator_review() {
        use super::super::tests::request;
        let (_root, manager, session, number) = admitted();
        let (path, mut file) = manager.native_output(&session).unwrap();
        file.write_all(b"Before RPC\x1b\n").unwrap();
        drop(file);
        let log = manager.root.join(format!(".scheduler/logs/{number}.log"));
        let status = b"CPF0001 CALL stopped: check committed effects";
        crate::persistence::atomic_write(&log, status, 0o600).unwrap();
        manager.store.lock().unwrap().interrupt(number).unwrap();
        let show = || request(&manager, &session, "DSPJOBLOG", &format!("JOB({number})"));
        for label in ["Interrupted", "InterruptedAcknowledged"] {
            if label == "InterruptedAcknowledged" {
                manager
                    .store
                    .lock()
                    .unwrap()
                    .acknowledge_interrupted(number)
                    .unwrap();
            }
            let response = show().unwrap();
            assert!(response.message.as_bytes().starts_with(status));
            assert!(
                response
                    .message
                    .contains(&format!("({label}):\nBefore RPC \n"))
            );
            assert_eq!(response.message.matches("Before RPC").count(), 1);
            assert!(response.tables[0].rows.is_empty());
        }
        assert_eq!(fs::read(&log).unwrap(), status);
        assert_eq!(fs::read(&path).unwrap(), b"Before RPC\x1b\n");
        fs::hard_link(&path, path.with_extension("alias")).unwrap();
        assert!(show().is_err());
    }

    #[test]
    fn a_signal_never_doubles_native_bytes_or_splits_a_utf8_character() {
        let result = JobResult::Signal(9);
        for (status, native) in [
            ("diagnostic\ntext", "text".into()),
            (
                "diagnostic\ntext\n[Program output truncated]",
                format!("text{TRUNCATED}"),
            ),
            ("no output", String::new()),
        ] {
            let mut message = status.as_bytes().to_vec();
            include_stopped(&mut message, &result, &native);
            assert_eq!(message, status.as_bytes());
        }
        let mut message = vec![b'x'; MAX_MESSAGE - 255];
        include_stopped(&mut message, &result, &"á".repeat(200));
        assert!(message.len() <= MAX_MESSAGE);
        let limited = String::from_utf8(message).unwrap();
        assert!(limited.contains("áá") && limited.ends_with("limited by job log size]"));
    }

    #[test]
    fn native_view_bounds_and_sanitizes_without_modifying_captured_bytes() {
        let (_root, manager, session, number) = admitted();
        let (path, mut f) = manager.native_output(&session).unwrap();
        f.write_all(b"a\0\x1b\t\n").unwrap();
        f.write_all(&vec![b'x'; MAX_VIEW as usize]).unwrap();
        let before = fs::read(&path).unwrap();
        let binding = manager
            .store
            .lock()
            .unwrap()
            .session_binding(number)
            .unwrap()
            .unwrap()
            .session
            .clone();
        let shown = read(&manager.root, number, &binding).unwrap().unwrap();
        assert!(shown.starts_with("a  \t\n"));
        assert!(shown.ends_with("[Native program output truncated at 128 KiB]"));
        assert_eq!(fs::read(path).unwrap(), before);
    }
    #[test]
    fn native_view_rejects_symlink_hardlink_and_public_file_instead_of_fallback() {
        let (root, manager, session, number) = admitted();
        let binding = manager
            .store
            .lock()
            .unwrap()
            .session_binding(number)
            .unwrap()
            .unwrap()
            .session
            .clone();
        let path = manager
            .root
            .join(".scheduler/logs")
            .join(name(number, &binding));
        assert!(read(&manager.root, number, &binding).unwrap().is_none());
        let other = root.path().join("other");
        fs::write(&other, b"do not read").unwrap();
        symlink(&other, &path).unwrap();
        assert!(read(&manager.root, number, &binding).is_err());
        fs::remove_file(&path).unwrap();
        let (_path, f) = manager.native_output(&session).unwrap();
        let hard = root.path().join("hard");
        fs::hard_link(&path, &hard).unwrap();
        assert!(read(&manager.root, number, &binding).is_err());
        fs::remove_file(hard).unwrap();
        f.set_permissions(fs::Permissions::from_mode(0o644))
            .unwrap();
        assert!(read(&manager.root, number, &binding).is_err());
    }
}
