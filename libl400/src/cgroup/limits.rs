//! Read-only cgroup2 inspection and explicit Linux/400 bounded policies.
//! Presence/readback is not delegation, isolation evidence or runtime integration.
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    os::unix::{fs::OpenOptionsExt, io::AsRawFd},
    path::{Component, Path},
};
fn invalid(s: impl ToString) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, s.to_string())
}
pub(super) const MIN_MEMORY_MAX_BYTES: u64 = 16 * 1024 * 1024;
pub(super) const MAX_MEMORY_MAX_BYTES: u64 = 1024 * 1024 * 1024 * 1024;
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    pub cpu_quota_us: u64,
    pub cpu_period_us: u64,
    pub memory_max_bytes: u64,
    pub pids_max: u64,
}
impl Limits {
    pub fn validate(&self) -> io::Result<()> {
        // These bounds are L400 policy choices, not a complete Linux interface.
        if self.cpu_period_us != 100_000
            || !(1_000..=6_400_000).contains(&self.cpu_quota_us)
            || !(MIN_MEMORY_MAX_BYTES..=MAX_MEMORY_MAX_BYTES).contains(&self.memory_max_bytes)
            || !(2..=65536).contains(&self.pids_max)
        {
            return Err(invalid("Unsupported bounded cgroup policy"));
        }
        Ok(())
    }
    pub fn cpu_max(&self) -> io::Result<String> {
        self.validate()?;
        Ok(format!("{} {}", self.cpu_quota_us, self.cpu_period_us))
    }
    pub fn matches(&self, observed: &Observation) -> bool {
        self.validate().is_ok()
            && observed.cpu_max == format!("{} {}", self.cpu_quota_us, self.cpu_period_us)
            && observed.memory_max == self.memory_max_bytes.to_string()
            && observed.pids_max == self.pids_max.to_string()
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Observation {
    pub cpu_max: String,
    pub memory_max: String,
    pub pids_max: String,
    pub controllers: Vec<String>,
}
fn value(dir: &fs::File, name: &str) -> io::Result<String> {
    use std::io::Read;
    let c = std::ffi::CString::new(name).map_err(invalid)?;
    let fd = unsafe {
        libc::openat(
            dir.as_raw_fd(),
            c.as_ptr(),
            libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    use std::os::unix::io::FromRawFd;
    let f = unsafe { fs::File::from_raw_fd(fd) };
    if !f.metadata()?.is_file() {
        return Err(invalid("Cgroup attribute is not regular"));
    }
    let mut bytes = Vec::new();
    f.take(4097).read_to_end(&mut bytes)?;
    if bytes.len() > 4096 {
        return Err(invalid("Oversized cgroup attribute"));
    }
    Ok(String::from_utf8(bytes)
        .map_err(invalid)?
        .trim()
        .to_string())
}
/// No writes, remounts, chmods or controller changes. Fake normal filesystems
/// cannot certify anything; all attributes are read relative to the pinned FD.
pub fn inspect(path: &Path) -> io::Result<Observation> {
    if !path.is_absolute()
        || path
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
    {
        return Err(invalid("Absolute cgroup path without traversal required"));
    }
    let dir = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(path)?;
    let mut stat = std::mem::MaybeUninit::<libc::statfs>::uninit();
    if unsafe { libc::fstatfs(dir.as_raw_fd(), stat.as_mut_ptr()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    if unsafe { stat.assume_init() }.f_type as u64 != 0x63677270 {
        return Err(invalid("Actual cgroup2 filesystem required"));
    }
    Ok(Observation {
        cpu_max: value(&dir, "cpu.max")?,
        memory_max: value(&dir, "memory.max")?,
        pids_max: value(&dir, "pids.max")?,
        controllers: value(&dir, "cgroup.controllers")?
            .split_whitespace()
            .map(str::to_string)
            .collect(),
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    fn policy() -> Limits {
        Limits {
            cpu_quota_us: 50000,
            cpu_period_us: 100000,
            memory_max_bytes: 128 * 1024 * 1024,
            pids_max: 32,
        }
    }
    #[test]
    fn policies_are_bounded_and_readback_must_match_every_controller() {
        let p = policy();
        assert_eq!(p.cpu_max().unwrap(), "50000 100000");
        let observed = Observation {
            cpu_max: "50000 100000".into(),
            memory_max: "134217728".into(),
            pids_max: "32".into(),
            controllers: vec![],
        };
        assert!(p.matches(&observed));
        for key in 0..4 {
            let mut bad = p.clone();
            match key {
                0 => bad.cpu_quota_us = 0,
                1 => bad.cpu_period_us = 0,
                2 => bad.memory_max_bytes = 0,
                _ => bad.pids_max = 0,
            };
            assert!(bad.validate().is_err());
        }
        let mut unlimited = observed;
        unlimited.memory_max = "max".into();
        assert!(!p.matches(&unlimited));
        assert!(serde_json::from_str::<Limits>(r#"{"cpu_quota_us":50000,"cpu_period_us":100000,"memory_max_bytes":134217728,"pids_max":32,"owner":0}"#).is_err());
    }
    #[test]
    fn ordinary_files_and_aliases_never_simulate_kernel_capability_or_get_modified() {
        let r = tempfile::tempdir().unwrap();
        let file = r.path().join("memory.max");
        fs::write(&file, b"134217728").unwrap();
        let before = fs::read(&file).unwrap();
        assert!(inspect(r.path()).is_err());
        assert_eq!(fs::read(&file).unwrap(), before);
        let link = r.path().join("link");
        std::os::unix::fs::symlink(r.path(), &link).unwrap();
        assert!(inspect(&link).is_err());
        assert!(inspect(Path::new("relative")).is_err());
    }
}
