//! One-use local credential handoff. The control request has only the
//! profile name and group. The supervisor verifies the PID obtained from
//! the runtime socket and receives the credential directly from this TTY.
use crate::session::SessionContext;
use std::{
    fs,
    io::{self, Write},
    os::unix::{
        fs::{FileTypeExt, MetadataExt, PermissionsExt},
        net::UnixListener,
    },
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

const DENIED: &str = "CPF2204 Use the local installed QSECOFR console.";
const RETRY: &str = "CPF9898 Review the profile, group and pending enrollments before retrying.";

struct Handoff {
    path: PathBuf,
    listener: UnixListener,
}

impl Drop for Handoff {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

impl Handoff {
    fn open() -> io::Result<Self> {
        let parent = fs::symlink_metadata("/run/l400")?;
        if !parent.is_dir() || parent.uid() != 0 || parent.mode() & 0o022 != 0 {
            return Err(io::Error::other(DENIED));
        }
        let path = PathBuf::from(format!("/run/l400/profile-{}.sock", std::process::id()));
        let listener = UnixListener::bind(&path)?;
        let channel = Self { path, listener };
        fs::set_permissions(&channel.path, fs::Permissions::from_mode(0o600))?;
        channel.listener.set_nonblocking(true)?;
        Ok(channel)
    }

    fn deliver(&self, secret: &[u8], finished: &AtomicBool) -> io::Result<()> {
        let deadline = Instant::now() + Duration::from_secs(15);
        while Instant::now() < deadline && !finished.load(Ordering::Acquire) {
            match self.listener.accept() {
                Ok((mut conn, _)) => {
                    let peer = l400::service::peer_credentials(&conn)?;
                    if peer.uid != 0 || peer.pid <= 1 {
                        return Err(io::Error::other(DENIED));
                    }
                    let control =
                        fs::symlink_metadata(format!("/run/l400/operations-{}.sock", peer.pid))?;
                    if !control.file_type().is_socket()
                        || control.uid() != 0
                        || control.mode() & 0o7777 != 0o600
                    {
                        return Err(io::Error::other(DENIED));
                    }
                    conn.set_write_timeout(Some(Duration::from_secs(1)))?;
                    conn.write_all(secret)?;
                    conn.write_all(b"\n")?;
                    return Ok(());
                }
                Err(err) if err.kind() == io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(20))
                }
                Err(err) => return Err(err),
            }
        }
        Err(io::Error::other(RETRY))
    }
}

pub(super) fn submit(
    session: &SessionContext,
    job: &str,
    form: &super::Form,
) -> Result<(), &'static str> {
    let info = session.snapshot();
    if info.runtime_job_id.as_deref() != Some(job)
        || info.user_profile != "QSECOFR"
        || unsafe { libc::getuid() != 0 || libc::geteuid() != 0 }
        || !fs::read("/etc/l400/installed").is_ok_and(|v| v == b"installed-pg19\n")
        || !fs::read("/run/l400/boot-mode").is_ok_and(|v| v == b"installed\n")
    {
        return Err(DENIED);
    }
    let secret = form.passwords[0].value();
    let channel = Handoff::open().map_err(|_| RETRY)?;
    let finished = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let sender = scope.spawn(|| channel.deliver(secret, &finished));
        let mut args = vec![format!("USRPRF({})", form.name), "CONFIRM(*YES)".to_owned()];
        let command = if let Some(uid) = form.uid {
            args.push(format!("UID({uid})"));
            args.push("ACTION(*PASSWORD)".to_owned());
            "CHGUSRPRF"
        } else {
            args.push(format!("GROUP({})", form.group()));
            "CRTUSRPRF"
        };
        let result = session.execute_runtime(command, &args);
        finished.store(true, Ordering::Release);
        if !matches!(sender.join(), Ok(Ok(()))) {
            return Err(RETRY);
        }
        let reply = result.map_err(|_| RETRY)?;
        if !reply.succeeded()
            || !reply
                .session
                .is_some_and(|s| s.uid == 0 && s.profile == "QSECOFR" && s.job_id == job)
        {
            return Err(RETRY);
        }
        Ok(())
    })
}
