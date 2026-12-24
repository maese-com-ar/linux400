use std::collections::BTreeMap;
use std::env;
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use thiserror::Error;

const DEFAULT_L400_RUN_DIR: &str = "/run/l400";
const LOADER_STATUS_FILE: &str = "loader-status";

#[derive(Error, Debug)]
pub enum RuntimeStatusError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Invalid loader status entry: {0}")]
    InvalidEntry(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeSessionState {
    pub job_id: String,
    pub user_profile: String,
    pub current_library: String,
    pub library_list: Vec<String>,
    pub last_message: Option<String>,
}

pub(crate) mod installed;
pub mod support;
pub(crate) mod workers;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoaderStatus {
    pub mode: String,
    pub protection_active: bool,
    pub phase: String,
    /// Boot, PID namespace, PID and process start time of the owning loader.
    pub loader_instance: Option<String>,
    pub bpf_path: Option<String>,
    pub bpf_sha256: Option<String>,
    pub service_uid: Option<u32>,
    pub catalog_device: Option<u64>,
    pub catalog_inode: Option<u64>,
    pub attached_hooks: Option<String>,
    pub policy_version: Option<String>,
    pub runtime_version: Option<String>,
    pub ebpf_version: Option<String>,
    pub effective_mode: Option<String>,
    pub known_gaps: Option<String>,
    pub last_error: Option<String>,
    // Phase 9: Platform information
    pub btf_available: Option<bool>,
    pub kernel_version: Option<String>,
    pub cgroups_v2: Option<bool>,
    pub xattrs_supported: Option<bool>,
}

impl LoaderStatus {
    pub fn new(mode: impl Into<String>, protection_active: bool, phase: impl Into<String>) -> Self {
        Self {
            mode: mode.into(),
            protection_active,
            phase: phase.into(),
            loader_instance: None,
            bpf_path: None,
            bpf_sha256: None,
            service_uid: None,
            catalog_device: None,
            catalog_inode: None,
            attached_hooks: None,
            policy_version: None,
            runtime_version: None,
            ebpf_version: None,
            effective_mode: None,
            known_gaps: None,
            last_error: None,
            // Phase 9: Platform information
            btf_available: None,
            kernel_version: None,
            cgroups_v2: None,
            xattrs_supported: None,
        }
    }

    /// Bind a successful attachment report to the process owning its link FDs.
    pub fn bind_current_process(&mut self) -> Result<(), RuntimeStatusError> {
        self.loader_instance = if self.protection_active {
            Some(process_instance(std::process::id())?)
        } else {
            None
        };
        Ok(())
    }

    pub fn effective_profile(&self) -> &str {
        match self.effective_mode.as_deref() {
            Some("dev") => "dev",
            Some("full")
                if self.protection_active
                    && self.phase == "active"
                    && self.known_gaps.as_deref() == Some("none") =>
            {
                "full"
            }
            None if self.mode == "dev" => "dev",
            _ => "degraded",
        }
    }

    fn validate_liveness(&mut self) {
        if !self.protection_active {
            return;
        }
        let alive = self
            .loader_instance
            .as_deref()
            .and_then(|recorded| {
                let mut fields = recorded.split(':');
                fields.next()?;
                fields.next()?;
                let pid = fields.next()?.parse::<u32>().ok()?;
                process_instance(pid)
                    .ok()
                    .map(|current| current == recorded)
            })
            .unwrap_or(false);
        if !alive || self.phase != "active" {
            self.protection_active = false;
            self.phase = "lost".into();
            self.attached_hooks = None;
            self.policy_version = None;
            self.effective_mode = Some(
                if self.mode == "dev" {
                    "dev"
                } else {
                    "degraded"
                }
                .into(),
            );
            self.known_gaps = Some("loader-unavailable,kernel-enforcement-unconfirmed".into());
            self.last_error =
                Some("El proceso que registró la protección ya no está vigente".into());
        }
    }

    fn to_lines(&self) -> String {
        let mut lines = vec![
            format!("mode={}", self.mode),
            format!(
                "protection_active={}",
                if self.protection_active { "1" } else { "0" }
            ),
            format!("phase={}", self.phase),
        ];
        if let Some(instance) = &self.loader_instance {
            lines.push(format!("loader_instance={instance}"));
        }
        if let Some(uid) = self.service_uid {
            lines.push(format!("service_uid={uid}"));
        }
        if let Some(device) = self.catalog_device {
            lines.push(format!("catalog_device={device}"));
        }
        if let Some(inode) = self.catalog_inode {
            lines.push(format!("catalog_inode={inode}"));
        }
        if let Some(path) = &self.bpf_path {
            lines.push(format!("bpf_path={path}"));
        }
        if let Some(digest) = &self.bpf_sha256 {
            lines.push(format!("bpf_sha256={digest}"));
        }
        if let Some(hooks) = &self.attached_hooks {
            lines.push(format!("attached_hooks={hooks}"));
        }
        if let Some(version) = &self.policy_version {
            lines.push(format!("policy_version={version}"));
        }
        if let Some(version) = &self.runtime_version {
            lines.push(format!("runtime_version={version}"));
        }
        if let Some(version) = &self.ebpf_version {
            lines.push(format!("ebpf_version={version}"));
        }
        if let Some(mode) = &self.effective_mode {
            lines.push(format!("effective_mode={mode}"));
        }
        if let Some(gaps) = &self.known_gaps {
            lines.push(format!("known_gaps={gaps}"));
        }
        if let Some(err) = &self.last_error {
            lines.push(format!(
                "last_error={}",
                err.chars().take(2048).collect::<String>()
            ));
        }
        // Phase 9: Platform information
        if let Some(btf) = &self.btf_available {
            lines.push(format!("btf_available={}", if *btf { "1" } else { "0" }));
        }
        if let Some(kernel) = &self.kernel_version {
            lines.push(format!("kernel_version={kernel}"));
        }
        if let Some(cgroups) = &self.cgroups_v2 {
            lines.push(format!("cgroups_v2={}", if *cgroups { "1" } else { "0" }));
        }
        if let Some(xattrs) = &self.xattrs_supported {
            lines.push(format!(
                "xattrs_supported={}",
                if *xattrs { "1" } else { "0" }
            ));
        }
        lines.push(String::new());
        lines
            .into_iter()
            .map(|line| line.replace(['\n', '\r', '\0'], " "))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn from_map(map: BTreeMap<String, String>) -> Result<Self, RuntimeStatusError> {
        let mode = map
            .get("mode")
            .cloned()
            .ok_or_else(|| RuntimeStatusError::InvalidEntry("missing mode".to_string()))?;
        let protection_active = match map.get("protection_active").map(String::as_str) {
            Some("1") => true,
            Some("0") => false,
            Some(value) => {
                return Err(RuntimeStatusError::InvalidEntry(format!(
                    "invalid protection_active={value}"
                )));
            }
            None => {
                return Err(RuntimeStatusError::InvalidEntry(
                    "missing protection_active".to_string(),
                ));
            }
        };
        let phase = map
            .get("phase")
            .cloned()
            .ok_or_else(|| RuntimeStatusError::InvalidEntry("missing phase".to_string()))?;

        let btf_available = map.get("btf_available").map(|v| v == "1");
        let kernel_version = map.get("kernel_version").cloned();
        let cgroups_v2 = map.get("cgroups_v2").map(|v| v == "1");
        let xattrs_supported = map.get("xattrs_supported").map(|v| v == "1");

        Ok(Self {
            mode,
            protection_active,
            phase,
            loader_instance: map.get("loader_instance").cloned(),
            bpf_path: map.get("bpf_path").cloned(),
            bpf_sha256: map.get("bpf_sha256").cloned(),
            service_uid: optional_number(&map, "service_uid")?,
            catalog_device: optional_number(&map, "catalog_device")?,
            catalog_inode: optional_number(&map, "catalog_inode")?,
            attached_hooks: map.get("attached_hooks").cloned(),
            policy_version: map.get("policy_version").cloned(),
            runtime_version: map.get("runtime_version").cloned(),
            ebpf_version: map.get("ebpf_version").cloned(),
            effective_mode: map.get("effective_mode").cloned(),
            known_gaps: map.get("known_gaps").cloned(),
            last_error: map.get("last_error").cloned(),
            btf_available,
            kernel_version,
            cgroups_v2,
            xattrs_supported,
        })
    }
}

pub fn runtime_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub fn l400_run_dir() -> PathBuf {
    env::var_os("L400_RUN_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_L400_RUN_DIR))
}

pub fn loader_status_path() -> PathBuf {
    l400_run_dir().join(LOADER_STATUS_FILE)
}

pub fn current_session_id() -> String {
    env::var("L400_JOB_ID")
        .ok()
        .or_else(|| env::var("L400_SESSION_ID").ok())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "default".to_string())
}

pub fn session_state_path(session_id: &str) -> PathBuf {
    // Encoding avoids collisions between JOB/A and JOB_A.
    let mut sanitized = String::new();
    for byte in session_id.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.') {
            sanitized.push(char::from(byte));
        } else {
            use std::fmt::Write;
            let _ = write!(sanitized, "~{byte:02X}");
        }
    }
    l400_run_dir()
        .join("sessions")
        .join(format!("{sanitized}.session"))
}

pub fn default_session_state(session_id: impl Into<String>) -> RuntimeSessionState {
    RuntimeSessionState {
        job_id: session_id.into(),
        user_profile: env::var("L400_USER")
            .ok()
            .map(|value| value.trim().to_uppercase())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "QSECOFR".to_string()),
        current_library: "QGPL".to_string(),
        library_list: vec![
            "QTEMP".to_string(),
            "QGPL".to_string(),
            "QUSRSYS".to_string(),
            "QSYS".to_string(),
        ],
        last_message: None,
    }
}

pub fn read_session_state(session_id: &str) -> Result<RuntimeSessionState, RuntimeStatusError> {
    let content = std::fs::read_to_string(session_state_path(session_id))?;
    let mut map = BTreeMap::new();
    for line in content.lines() {
        if let Some((key, value)) = line.split_once('=') {
            map.insert(key.trim().to_string(), value.trim().to_string());
        }
    }
    let mut state = default_session_state(session_id.to_string());
    if let Some(value) = map.get("job_id") {
        state.job_id = value.clone();
    }
    if let Some(value) = map.get("user_profile") {
        state.user_profile = value.trim().to_uppercase();
    }
    if let Some(value) = map.get("current_library") {
        let value = value.trim().to_uppercase();
        if !value.is_empty() {
            state.current_library = value;
        }
    }
    if let Some(value) = map.get("library_list") {
        let libraries = value
            .split([':', ',', ' '])
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_uppercase)
            .collect::<Vec<_>>();
        if !libraries.is_empty() {
            state.library_list = libraries;
        }
    }
    state.last_message = map
        .get("last_message")
        .cloned()
        .filter(|value| !value.is_empty());
    Ok(state)
}

pub fn write_session_state(state: &RuntimeSessionState) -> Result<(), RuntimeStatusError> {
    for value in [&state.job_id, &state.user_profile, &state.current_library]
        .into_iter()
        .chain(state.library_list.iter())
    {
        if value.is_empty()
            || value
                .chars()
                .any(|ch| ch.is_control() || matches!(ch, '=' | ':' | ','))
        {
            return Err(RuntimeStatusError::InvalidEntry(
                "invalid session field".into(),
            ));
        }
    }
    let path = session_state_path(&state.job_id);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let payload = format!(
        "job_id={}\nuser_profile={}\ncurrent_library={}\nlibrary_list={}\nlast_message={}\n",
        state.job_id,
        state.user_profile,
        state.current_library,
        state.library_list.join(":"),
        state
            .last_message
            .clone()
            .unwrap_or_default()
            .replace(['\n', '\r'], " ")
    );
    crate::persistence::atomic_write(&path, payload.as_bytes(), 0o600)?;
    Ok(())
}

pub fn write_loader_status(status: &LoaderStatus) -> Result<(), RuntimeStatusError> {
    let run_dir = l400_run_dir();
    std::fs::create_dir_all(&run_dir)?;
    crate::persistence::atomic_write(&loader_status_path(), status.to_lines().as_bytes(), 0o644)?;
    Ok(())
}

fn optional_number<T: std::str::FromStr>(
    map: &BTreeMap<String, String>,
    key: &str,
) -> Result<Option<T>, RuntimeStatusError> {
    map.get(key)
        .map(|value| {
            value
                .parse()
                .map_err(|_| RuntimeStatusError::InvalidEntry(format!("invalid {key}")))
        })
        .transpose()
}

/// Read an operational report from a root-owned, non-writable-by-clients file.
/// The parent is opened once and the file is resolved relative to that descriptor.
pub fn read_trusted_loader_status(path: &Path) -> Result<LoaderStatus, RuntimeStatusError> {
    read_loader_status_file(trusted_status_file(path)?)
}

fn trusted_status_file(path: &Path) -> Result<std::fs::File, RuntimeStatusError> {
    use std::os::{
        fd::{AsRawFd, FromRawFd},
        unix::{ffi::OsStrExt, fs::OpenOptionsExt},
    };
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| RuntimeStatusError::InvalidEntry("status parent absent".into()))?;
    let dir = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(parent)?;
    let metadata = dir.metadata()?;
    if metadata.uid() != 0 || metadata.mode() & 0o022 != 0 {
        return Err(RuntimeStatusError::InvalidEntry(
            "untrusted status directory".into(),
        ));
    }
    let name = std::ffi::CString::new(
        path.file_name()
            .ok_or_else(|| RuntimeStatusError::InvalidEntry("status filename absent".into()))?
            .as_bytes(),
    )
    .map_err(|_| RuntimeStatusError::InvalidEntry("invalid status path".into()))?;
    let fd = unsafe {
        libc::openat(
            dir.as_raw_fd(),
            name.as_ptr(),
            libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK,
        )
    };
    if fd < 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    let file = unsafe { std::fs::File::from_raw_fd(fd) };
    let metadata = file.metadata()?;
    if !metadata.is_file()
        || metadata.uid() != 0
        || metadata.mode() & 0o022 != 0
        || metadata.nlink() != 1
    {
        return Err(RuntimeStatusError::InvalidEntry(
            "untrusted loader status".into(),
        ));
    }
    Ok(file)
}

pub fn read_loader_status() -> Result<LoaderStatus, RuntimeStatusError> {
    if Path::new("/etc/l400/installed").exists() {
        let path = Path::new(installed::STATUS);
        let mut status = read_trusted_loader_status(path)?;
        installed::observe(path, &mut status);
        return Ok(status);
    }
    read_loader_status_at(&loader_status_path())
}

fn read_loader_status_at(path: &Path) -> Result<LoaderStatus, RuntimeStatusError> {
    read_loader_status_file(std::fs::File::open(path)?)
}

fn read_loader_status_file(file: std::fs::File) -> Result<LoaderStatus, RuntimeStatusError> {
    let mut content = String::new();
    file.take(65537).read_to_string(&mut content)?;
    if content.len() > 65536 {
        return Err(RuntimeStatusError::InvalidEntry(
            "loader-status demasiado grande".into(),
        ));
    }
    let mut map = BTreeMap::new();
    for line in content.lines().filter(|line| !line.is_empty()) {
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| RuntimeStatusError::InvalidEntry("línea sin delimitador".into()))?;
        if map.insert(key.to_owned(), value.to_owned()).is_some() {
            return Err(RuntimeStatusError::InvalidEntry(format!(
                "campo repetido: {key}"
            )));
        }
    }
    let mut status = LoaderStatus::from_map(map)?;
    status.validate_liveness();
    status.effective_mode = Some(status.effective_profile().to_owned());
    Ok(status)
}

fn process_start_ticks(stat: &str) -> Result<u64, RuntimeStatusError> {
    // comm may contain spaces, newlines and ')' characters. The final ')' ends it.
    let (_, tail) = stat
        .rsplit_once(')')
        .ok_or_else(|| RuntimeStatusError::InvalidEntry("proc stat inválido".into()))?;
    let fields = tail.split_whitespace().collect::<Vec<_>>();
    if matches!(fields.first(), Some(&"Z" | &"X" | &"x")) {
        return Err(RuntimeStatusError::InvalidEntry("proceso terminado".into()));
    }
    fields
        .get(19)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| RuntimeStatusError::InvalidEntry("starttime ausente".into()))
}

fn process_instance(pid: u32) -> Result<String, RuntimeStatusError> {
    if pid == 0 {
        return Err(RuntimeStatusError::InvalidEntry("PID inválido".into()));
    }
    let boot = crate::boot_id::read()?;
    let namespace = std::fs::metadata("/proc/self/ns/pid")?.ino();
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat"))?;
    let ticks = process_start_ticks(&stat)?;
    Ok(format!("{}:{namespace}:{pid}:{ticks}", boot.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn live_process_identity_and_stale_reports() {
        let mut active = LoaderStatus::new("full", true, "active");
        active.effective_mode = Some("degraded".into());
        active.bind_current_process().unwrap();
        active.service_uid = Some(1234);
        active.catalog_device = Some(5678);
        active.catalog_inode = Some(u64::MAX);
        let dir = tempdir().unwrap();
        let path = dir.path().join("status");
        std::fs::write(&path, active.to_lines()).unwrap();
        let loaded = read_loader_status_at(&path).unwrap();
        assert!(loaded.protection_active);
        assert_eq!(loaded.service_uid, Some(1234));
        assert_eq!(loaded.catalog_device, Some(5678));
        assert_eq!(loaded.catalog_inode, Some(u64::MAX));
        assert_eq!(active.effective_profile(), "degraded");
        for witness in [
            None,
            Some("old-boot:1:1:1".into()),
            Some(format!("{}0", active.loader_instance.as_ref().unwrap())),
        ] {
            let mut stale = active.clone();
            stale.loader_instance = witness;
            std::fs::write(&path, stale.to_lines()).unwrap();
            let read = read_loader_status_at(&path).unwrap();
            assert!(!read.protection_active);
            assert_eq!(read.phase, "lost");
            assert_eq!(read.effective_profile(), "degraded");
            assert!(read.attached_hooks.is_none());
        }
    }
    #[test]
    fn killed_unreaped_process_is_not_live() {
        let mut child = std::process::Command::new("sleep")
            .arg("60")
            .spawn()
            .unwrap();
        let mut status = LoaderStatus::new("full", true, "active");
        status.loader_instance = Some(process_instance(child.id()).unwrap());
        child.kill().unwrap();
        child.wait().unwrap();
        status.validate_liveness();
        assert!(!status.protection_active);
        let stat = format!(
            "42 (name ) with spaces) Z {}",
            (4..=22)
                .map(|n| n.to_string())
                .collect::<Vec<_>>()
                .join(" ")
        );
        assert!(process_start_ticks(&stat).is_err());
        assert_eq!(
            process_start_ticks(&stat.replace(") Z ", ") S ")).unwrap(),
            22
        );
    }
    #[test]
    fn loader_status_cannot_inject_fields() {
        let mut status = LoaderStatus::new("dev", false, "failed");
        status.last_error = Some("failure\nprotection_active=1\rphase=active".into());
        let dir = tempdir().unwrap();
        let path = dir.path().join("status");
        std::fs::write(&path, status.to_lines()).unwrap();
        assert!(!read_loader_status_at(&path).unwrap().protection_active);
        std::fs::write(
            &path,
            "mode=dev\nmode=full\nprotection_active=1\nphase=active\n",
        )
        .unwrap();
        assert!(read_loader_status_at(&path).is_err());
    }
    #[test]
    fn session_ids_do_not_alias_or_escape_the_directory() {
        let first = session_state_path("JOB/A");
        let second = session_state_path("JOB_A");
        assert_ne!(first, second);
        assert_eq!(first.parent(), second.parent());
        assert_ne!(session_state_path("JOB~2FA"), first);
        assert_eq!(session_state_path("../../escape").parent(), first.parent());
    }

    #[test]
    fn session_state_rejects_field_injection_before_writing() {
        let mut state = default_session_state("test");
        state.current_library = "QGPL\nuser_profile=QSECOFR".into();
        assert!(write_session_state(&state).is_err());
    }

    #[test]
    fn loader_status_round_trip() {
        if crate::isolated_process_test("runtime::tests::loader_status_round_trip") {
            return;
        }
        let root = tempdir().unwrap();
        unsafe {
            env::set_var("L400_RUN_DIR", root.path());
        }

        let mut status = LoaderStatus::new("degraded", false, "fallback");
        status.bpf_path = Some("/opt/l400/hooks/l400-ebpf".to_string());
        status.attached_hooks = Some("file_open,bprm_creds_from_file,bprm_check_security".into());
        status.policy_version = Some("v1.0".into());
        status.runtime_version = Some(runtime_version().into());
        status.ebpf_version = Some("0.2.0".into());
        status.effective_mode = Some("degraded".into());
        status.known_gaps = Some("test-gap".into());
        status.last_error = Some("missing btf".to_string());
        // Phase 9: Platform information
        status.btf_available = Some(true);
        status.kernel_version = Some("6.11.0".to_string());
        status.cgroups_v2 = Some(true);
        status.xattrs_supported = Some(true);
        write_loader_status(&status).unwrap();

        let parsed = read_loader_status().unwrap();
        assert_eq!(parsed, status);

        unsafe {
            env::remove_var("L400_RUN_DIR");
        }
    }
}
