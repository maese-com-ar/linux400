//! Per-job v2 leaves delegated by the installed supervisor. The broker and
//! database stay in their own cgroups. Only forked native workers move here.
use super::{Session, call, invalid};
use crate::cgroup::{
    CgroupParams,
    limits::{self, Limits, Observation},
    pools::PoolPolicy,
};
use std::{
    ffi::CStr,
    fs::{self, File},
    io::{self, Write},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{
            fs::{MetadataExt, OpenOptionsExt},
            process::CommandExt,
        },
    },
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
    time::Duration,
};

const DELEGATION: &str = "/sys/fs/cgroup/l400";

fn trusted(path: &Path) -> io::Result<fs::Metadata> {
    let meta = path.symlink_metadata()?;
    if !meta.is_dir() || meta.uid() != 0 || meta.mode() & 0o022 != 0 {
        return Err(invalid("Untrusted cgroup directory"));
    }
    Ok(meta)
}

pub(crate) fn check_delegation() -> io::Result<()> {
    let parent = Path::new(DELEGATION);
    trusted(parent)?;
    let observed = limits::inspect(parent)?;
    let enabled = fs::read_to_string(parent.join("cgroup.subtree_control"))?;
    if ["cpu", "memory", "pids"].iter().any(|&name| {
        !observed.controllers.iter().any(|s| s == name)
            || !enabled.split_whitespace().any(|s| s == name)
    }) {
        return Err(invalid("Missing delegated CPU, memory or pids controller"));
    }
    Ok(())
}

fn job_path(id: &str) -> io::Result<PathBuf> {
    if id.len() != 32
        || !id
            .bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
    {
        return Err(invalid("Invalid cgroup job identity"));
    }
    Ok(Path::new(DELEGATION).join(format!("job-{id}")))
}

fn policy(batch: bool, address_bytes: u64) -> io::Result<Limits> {
    let params = if batch {
        CgroupParams::batch()
    } else {
        CgroupParams::interactive()
    };
    let mut limits = PoolPolicy::try_from(&params)?.limits;
    limits.memory_max_bytes = limits.memory_max_bytes.min(address_bytes);
    limits.validate()?;
    Ok(limits)
}

pub(super) struct Group {
    dir: File,
    path: PathBuf,
    limits: Limits,
}

impl Group {
    fn create(id: &str, limits: Limits) -> io::Result<Self> {
        let path = job_path(id)?;
        check_delegation()?;
        // Never adopt, repurpose or clean a pre-existing group.
        fs::create_dir(&path)?;
        let dir = File::options()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open(&path)?;
        let group = Self { dir, path, limits };
        group.identity()?;
        // Each cgroup file expects a complete setting in a single write.
        for (key, value) in [
            (c"cpu.max", group.limits.cpu_max()?),
            (c"memory.max", group.limits.memory_max_bytes.to_string()),
            (c"pids.max", group.limits.pids_max.to_string()),
        ] {
            if group.attribute(key)?.write(value.as_bytes())? != value.len() {
                return Err(invalid("Short write setting job cgroup limits"));
            }
        }
        group.current()?;
        Ok(group)
    }

    fn attribute(&self, key: &CStr) -> io::Result<File> {
        let fd = unsafe {
            libc::openat(
                self.dir.as_raw_fd(),
                key.as_ptr(),
                libc::O_WRONLY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            )
        };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(unsafe { File::from_raw_fd(fd) })
    }

    fn identity(&self) -> io::Result<()> {
        let current = trusted(&self.path)?;
        let pinned = self.dir.metadata()?;
        if (current.dev(), current.ino()) != (pinned.dev(), pinned.ino()) {
            return Err(invalid("Job cgroup was replaced"));
        }
        Ok(())
    }

    pub(super) fn current(&self) -> io::Result<Observation> {
        self.identity()?;
        let observed = limits::inspect(&self.path)?;
        if !self.limits.matches(&observed) {
            return Err(invalid("Job cgroup does not match its captured limits"));
        }
        Ok(observed)
    }

    fn retire(&self) -> io::Result<()> {
        self.identity()?;
        // Includes grandchildren that changed process group or session.
        self.attribute(c"cgroup.kill")?.write_all(b"1\n")?;
        for _ in 0..100 {
            self.identity()?;
            match fs::remove_dir(&self.path) {
                Err(e) if e.raw_os_error() == Some(libc::EBUSY) => {
                    std::thread::sleep(Duration::from_millis(10))
                }
                result => return result,
            }
        }
        Err(invalid("Job cgroup remains populated"))
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        if let Err(error) = self.retire() {
            eprintln!(
                "Linux/400: could not retire {}: {error}",
                self.path.display()
            );
        }
    }
}

impl Session {
    pub(super) fn initialize_group(&mut self) -> io::Result<()> {
        if let Some(guard) = &self.kernel_guard
            && guard.job_cgroups
        {
            guard.check()?;
            let limits = policy(self.control.is_some(), call::address_bytes(self))?;
            self.worker_group = Some(Arc::new(Group::create(&self.job_id, limits)?));
        }
        Ok(())
    }

    pub(super) fn worker_group(&self) -> io::Result<Option<&Group>> {
        if let Some(guard) = &self.kernel_guard {
            guard.check()?;
            if guard.job_cgroups != self.worker_group.is_some() {
                return Err(invalid("Job cgroup admission mismatch"));
            }
        }
        Ok(self.worker_group.as_deref())
    }
}

/// Attach in the child before dropping privileges. Never move a broker thread
/// or race another process by writing a numeric PID from the parent.
pub(super) fn attach(command: &mut Command, group: Option<&Group>) -> io::Result<()> {
    let Some(group) = group else { return Ok(()) };
    group.current()?;
    let procs = group.attribute(c"cgroup.procs")?;
    unsafe {
        command.pre_exec(move || {
            if libc::write(procs.as_raw_fd(), b"0".as_ptr().cast(), 1) != 1 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_runtime_generated_job_names_have_a_leaf() {
        let id = "0123456789abcdef0123456789abcdef";
        assert_eq!(
            job_path(id).unwrap(),
            Path::new(DELEGATION).join(format!("job-{id}"))
        );
        for bad in [
            "",
            "../",
            &id[..31],
            &id.to_uppercase(),
            &id.replace('0', "/"),
        ] {
            assert!(job_path(bad).is_err());
        }
    }

    #[test]
    fn controller_policy_accounts_for_tighter_class_memory() {
        let interactive = policy(false, call::DEFAULT_AS_BYTES).unwrap();
        let batch = policy(true, 64 << 20).unwrap();
        assert_eq!(interactive.memory_max_bytes, 1 << 30);
        assert_eq!(batch.memory_max_bytes, 64 << 20);
        assert_eq!(batch.cpu_max().unwrap(), "10000 100000");
        assert!(interactive.cpu_quota_us > batch.cpu_quota_us);
        assert!(policy(true, 1024).is_err());
    }
}
