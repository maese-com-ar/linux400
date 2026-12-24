//! Read-only diagnostics. Descriptor/policy matches are metadata; enforcement
//! requires trusted root-owned live status bound to this exact catalog.
use super::*;
use std::os::{
    fd::{AsRawFd, FromRawFd},
    unix::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
    },
};

fn metadata(path: &Path) -> Result<LoaderStatus, RuntimeStatusError> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| RuntimeStatusError::InvalidEntry("status parent absent".into()))?;
    let directory = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(parent)?;
    let m = directory.metadata()?;
    if (m.uid() != 0 && m.uid() != unsafe { libc::geteuid() }) || m.mode() & 0o022 != 0 {
        return Err(RuntimeStatusError::InvalidEntry(
            "unsafe metadata directory".into(),
        ));
    }
    let name = std::ffi::CString::new(
        path.file_name()
            .ok_or_else(|| RuntimeStatusError::InvalidEntry("status name absent".into()))?
            .as_bytes(),
    )
    .map_err(|_| RuntimeStatusError::InvalidEntry("invalid status name".into()))?;
    let fd = unsafe {
        libc::openat(
            directory.as_raw_fd(),
            name.as_ptr(),
            libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK,
        )
    };
    if fd < 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    let file = unsafe { std::fs::File::from_raw_fd(fd) };
    let m = file.metadata()?;
    if !m.is_file()
        || m.nlink() != 1
        || m.mode() & 0o022 != 0
        || (m.uid() != 0 && m.uid() != unsafe { libc::geteuid() })
    {
        return Err(RuntimeStatusError::InvalidEntry(
            "unsafe metadata file".into(),
        ));
    }
    read_loader_status_file(file)
}
fn catalog_matches(s: &LoaderStatus, root: &Path) -> bool {
    std::fs::symlink_metadata(root).ok().is_some_and(|m| {
        m.is_dir()
            && m.mode() & 0o022 == 0
            && s.catalog_device == Some(m.dev())
            && s.catalog_inode == Some(m.ino())
            && s.service_uid == Some(m.uid())
    })
}
#[derive(Debug)]
struct Assessment {
    hooks: bool,
    policy: bool,
    catalog: bool,
    attachment: bool,
    enforcement: bool,
    full: bool,
}
fn assess(s: &LoaderStatus, root: &Path, trusted: bool) -> Assessment {
    let hooks = s.attached_hooks.as_deref() == Some(l400_ebpf_common::L400_POLICY_HOOKS);
    let policy = s.policy_version.as_deref() == Some(l400_ebpf_common::L400_POLICY_VERSION);
    let catalog = catalog_matches(s, root);
    let attachment = trusted && hooks && policy && s.protection_active && s.phase == "active";
    let enforcement = attachment && catalog;
    let full =
        enforcement && s.effective_profile() == "full" && s.known_gaps.as_deref() == Some("none");
    Assessment {
        hooks,
        policy,
        catalog,
        attachment,
        enforcement,
        full,
    }
}
fn yes(value: bool) -> &'static str {
    if value { "yes" } else { "no" }
}
fn safe(s: &str) -> String {
    s.chars()
        .take(1024)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

fn read_status(path: &Path) -> (Option<LoaderStatus>, bool, String) {
    match read_trusted_loader_status(path) {
        Ok(mut s) => {
            super::installed::observe(path, &mut s);
            (Some(s), true, String::new())
        }
        Err(error) => match metadata(path) {
            Ok(s) => (Some(s), false, error.to_string()),
            Err(detail) => (None, false, format!("{error}; {detail}")),
        },
    }
}
fn effective(s: &LoaderStatus, a: &Assessment) -> &'static str {
    if s.mode == "dev" {
        "dev"
    } else if a.full {
        "full"
    } else {
        "degraded"
    }
}
/// Four historical fields with bounded nofollow reads. Missing/malformed status
/// remains an error. Attachment status is global; full still needs this catalog.
pub fn basic_report(root: &Path, path: &Path) -> Result<String, RuntimeStatusError> {
    let (status, trusted, error) = read_status(path);
    let s = status.ok_or_else(|| RuntimeStatusError::InvalidEntry(safe(&error)))?;
    let a = assess(&s, root, trusted);
    Ok(format!(
        "mode={}\neffective_mode={}\nprotection_active={}\nphase={}\n",
        safe(&s.mode),
        effective(&s, &a),
        u8::from(a.attachment),
        safe(&s.phase)
    ))
}
/// The metadata fallback is explicitly untrusted and can never qualify kernel
/// enforcement. The complete path is read only; no lock/attachment/status write.
pub fn report(root: &Path, path: &Path) -> String {
    let (status, trusted, error) = read_status(path);
    let available = status.is_some();
    let missing = LoaderStatus::new("unknown", false, "unknown");
    let s = status.as_ref().unwrap_or(&missing);
    let a = assess(s, root, trusted);
    let field = |v: &Option<String>| safe(v.as_deref().unwrap_or("unknown"));
    format!(
        "support_status_format=1\nloader_status_available={}\nloader_status_trusted={}\nloader_status_error={}\nloader_mode={}\nloader_phase={}\nloader_protection_active={}\nloader_reported_protection_active={}\nloader_hooks={}\nloader_policy_version={}\nloader_runtime_version={}\nloader_ebpf_version={}\nloader_bpf_sha256={}\nloader_effective_mode={}\nloader_known_gaps={}\nloader_error={}\nloader_hooks_ok={}\nloader_policy_ok={}\nloader_catalog_ok={}\nloader_enforcement_ready={}\nphase3_enforcement_ready={}\nloader_full_permitted={}\nexpected_policy_version={}\nexpected_hooks={}\njob_cgroup_enforcement={}\n",
        yes(available),
        yes(trusted),
        if error.is_empty() {
            "none".into()
        } else {
            safe(&error)
        },
        safe(&s.mode),
        safe(&s.phase),
        yes(a.attachment),
        yes(s.protection_active),
        field(&s.attached_hooks),
        field(&s.policy_version),
        field(&s.runtime_version),
        field(&s.ebpf_version),
        field(&s.bpf_sha256),
        effective(s, &a),
        field(&s.known_gaps),
        field(&s.last_error),
        yes(a.hooks),
        yes(a.policy),
        yes(a.catalog),
        yes(a.enforcement),
        yes(a.enforcement),
        yes(a.full),
        l400_ebpf_common::L400_POLICY_VERSION,
        l400_ebpf_common::L400_POLICY_HOOKS,
        if a.enforcement
            && s.loader_instance
                .as_ref()
                .is_some_and(|loader| workers::active(path, loader))
        {
            "active"
        } else {
            "unverified"
        }
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    fn private_root() -> tempfile::TempDir {
        tempfile::Builder::new()
            .permissions(std::fs::Permissions::from_mode(0o700))
            .tempdir()
            .unwrap()
    }
    fn synthetic(root: &Path) -> LoaderStatus {
        let m = std::fs::symlink_metadata(root).unwrap();
        let mut s = LoaderStatus::new("full", true, "active");
        s.bind_current_process().unwrap();
        s.attached_hooks = Some(l400_ebpf_common::L400_POLICY_HOOKS.into());
        s.policy_version = Some(l400_ebpf_common::L400_POLICY_VERSION.into());
        s.catalog_device = Some(m.dev());
        s.catalog_inode = Some(m.ino());
        s.service_uid = Some(m.uid());
        s.effective_mode = Some("full".into());
        s.known_gaps = Some("none".into());
        s
    }
    #[test]
    fn synthetic_assessment_requires_trust_live_policy_hooks_catalog_and_explicit_no_gaps() {
        // Pure assessment only: this does not own any BPF link or certify hardware.
        let r = private_root();
        let s = synthetic(r.path());
        assert!(assess(&s, r.path(), true).full);
        assert!(!assess(&s, r.path(), false).enforcement);
        let mut other_catalog = s.clone();
        other_catalog.catalog_inode = Some(0);
        let other = assess(&other_catalog, r.path(), true);
        assert!(other.attachment && !other.enforcement && !other.full);
        for k in 0..8 {
            let mut bad = s.clone();
            match k {
                0 => bad.policy_version = Some("phase3-v1".into()),
                1 => {
                    bad.attached_hooks =
                        Some("file_open,bprm_creds_from_file,bprm_check_security".into())
                }
                2 => bad.catalog_inode = Some(0),
                3 => bad.service_uid = None,
                4 => bad.protection_active = false,
                5 => bad.phase = "lost".into(),
                6 => bad.known_gaps = Some(l400_ebpf_common::POLICY_KNOWN_GAPS.into()),
                _ => bad.effective_mode = Some("degraded".into()),
            }
            assert!(!assess(&bad, r.path(), true).full, "{k}");
        }
    }
    #[test]
    fn actual_uid_metadata_is_bounded_read_only_and_cannot_replace_root_trust() {
        let r = private_root();
        let p = r.path().join("loader-status");
        let s = synthetic(r.path());
        std::fs::write(&p, s.to_lines()).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600)).unwrap();
        let before = std::fs::read(&p).unwrap();
        let out = report(r.path(), &p);
        if unsafe { libc::geteuid() } != 0 {
            assert!(out.contains("loader_status_trusted=no\n"));
            assert!(out.contains("loader_enforcement_ready=no\n"));
            assert!(out.contains("loader_full_permitted=no\n"));
            assert!(out.contains("loader_effective_mode=degraded\n"));
        }
        assert!(out.contains("loader_policy_ok=yes\n"));
        assert!(out.contains("loader_hooks_ok=yes\n"));
        assert_eq!(std::fs::read(&p).unwrap(), before);
        let mut dead = s;
        dead.loader_instance = Some("unknown:unknown:4294967295:0".into());
        std::fs::write(&p, dead.to_lines()).unwrap();
        let out = report(r.path(), &p);
        assert!(out.contains("loader_enforcement_ready=no\n"));
        assert!(out.contains("loader_phase=lost\n"));
    }
    #[test]
    fn aliases_public_files_duplicate_fields_and_oversize_never_report_enforcement() {
        let r = private_root();
        let p = r.path().join("loader-status");
        for content in ["mode=full\nmode=full\n".into(), "x".repeat(65537)] {
            std::fs::write(&p, content).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600)).unwrap();
            assert!(report(r.path(), &p).contains("loader_status_available=no\n"));
        }
        std::fs::remove_file(&p).unwrap();
        let target = r.path().join("target");
        std::fs::write(&target, synthetic(r.path()).to_lines()).unwrap();
        std::os::unix::fs::symlink(&target, &p).unwrap();
        assert!(report(r.path(), &p).contains("loader_status_available=no\n"));
        std::fs::remove_file(&p).unwrap();
        std::fs::hard_link(&target, &p).unwrap();
        assert!(report(r.path(), &p).contains("loader_status_available=no\n"));
        std::fs::remove_file(&p).unwrap();
        std::fs::copy(&target, &p).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o666)).unwrap();
        assert!(report(r.path(), &p).contains("loader_status_available=no\n"));
        assert!(!safe("x\nloader_enforcement_ready=yes\0").contains('\n'));
    }
    #[test]
    fn basic_status_preserves_fields_and_missing_errors_without_trusting_own_uid() {
        let r = private_root();
        let p = r.path().join("loader-status");
        assert!(basic_report(r.path(), &p).is_err());
        std::fs::write(&p, synthetic(r.path()).to_lines()).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600)).unwrap();
        let before = std::fs::read(&p).unwrap();
        let out = basic_report(r.path(), &p).unwrap();
        assert_eq!(out.lines().count(), 4);
        if unsafe { libc::geteuid() } != 0 {
            assert_eq!(
                out,
                "mode=full\neffective_mode=degraded\nprotection_active=0\nphase=active\n"
            );
        }
        assert_eq!(std::fs::read(&p).unwrap(), before);
        std::fs::write(&p, "mode=full\nmode=dev\n").unwrap();
        assert!(basic_report(r.path(), &p).is_err());
    }
}
