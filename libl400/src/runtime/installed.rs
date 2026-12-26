//! Effective installed mode is a live observation, never a flag supplied by
//! the client or by the loader at attach time.
use super::{LoaderStatus, process_instance, trusted_status_file};
use l400_ebpf_common::{INSTALLED_PENDING, L400_POLICY_HOOKS, L400_POLICY_VERSION};
use std::{collections::BTreeSet, fs, os::unix::fs::MetadataExt, path::Path};

pub(super) const STATUS: &str = "/run/l400/loader-status";
const LEASE: &str = "/run/l400/platform-live";
const MAX_AGE: u64 = 20;

fn boottime() -> Option<u64> {
    let mut now = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    if unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut now) } != 0 {
        return None;
    }
    u64::try_from(now.tv_sec).ok()
}

fn receipt(text: &str, status: &LoaderStatus, now: u64, live: impl Fn(&str) -> bool) -> bool {
    let Some(line) = text.strip_suffix('\n') else {
        return false;
    };
    let Ok(
        [
            "L400PLAT1",
            timestamp,
            digest,
            loader,
            supervisor,
            runtime,
            database,
        ],
    ) = <[&str; 7]>::try_from(line.split(' ').collect::<Vec<_>>())
    else {
        return false;
    };
    let Some(elapsed) = timestamp
        .parse::<u64>()
        .ok()
        .and_then(|then| now.checked_sub(then))
    else {
        return false;
    };
    let ids = BTreeSet::from([loader, supervisor, runtime, database]);
    elapsed < MAX_AGE
        && ids.len() == 4
        && Some(loader) == status.loader_instance.as_deref()
        && digest.len() == 64
        && digest
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        && Some(digest) == status.bpf_sha256.as_deref()
        && ids.into_iter().all(live)
}

fn live(id: &str) -> bool {
    id.split(':')
        .nth(2)
        .and_then(|n| n.parse().ok())
        .is_some_and(|pid| process_instance(pid).is_ok_and(|current| current == id))
}

fn prerequisites(status: &LoaderStatus) -> bool {
    status.mode == "full"
        && status.protection_active
        && status.phase == "active"
        && status.service_uid == Some(0)
        && status.btf_available == Some(true)
        && status.cgroups_v2 == Some(true)
        && status.xattrs_supported == Some(true)
        && status.policy_version.as_deref() == Some(L400_POLICY_VERSION)
        && status.attached_hooks.as_deref() == Some(L400_POLICY_HOOKS)
        && status.bpf_path.as_deref() == Some("/opt/l400/hooks/l400-ebpf")
        && status.known_gaps.as_deref() == Some(INSTALLED_PENDING)
        && status.last_error.is_none()
}

fn active(status: &LoaderStatus) -> Option<bool> {
    let root = fs::symlink_metadata("/l400").ok()?;
    if !root.is_dir()
        || root.uid() != 0
        || root.mode() & 0o777 != 0o700
        || Some(root.dev()) != status.catalog_device
        || Some(root.ino()) != status.catalog_inode
    {
        return None;
    }
    let file = trusted_status_file(Path::new(LEASE)).ok()?;
    let bytes = crate::persistence::read_bounded(&file, 1024).ok()?;
    let text = std::str::from_utf8(&bytes).ok()?;
    if !receipt(text, status, boottime()?, live) {
        return None;
    }
    // The workers file and the delegation are private. Ordinary terminals
    // rely on the supervisor's bounded observation of both, without gaining
    // access to other users' job groups.
    if unsafe { libc::geteuid() } == 0 {
        return Some(super::workers::active(
            Path::new(STATUS),
            status.loader_instance.as_ref()?,
        ));
    }
    Some(true)
}

pub(crate) fn observe(path: &Path, status: &mut LoaderStatus) {
    if path != Path::new(STATUS) || status.mode != "full" {
        return;
    }
    status.effective_mode = Some("degraded".into());
    if prerequisites(status) && active(status) == Some(true) {
        status.known_gaps = Some("none".into());
        status.effective_mode = Some("full".into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn receipt_requires_all_distinct_live_processes_in_this_generation() {
        let mut status = LoaderStatus::new("full", true, "active");
        let digest = "e".repeat(64);
        status.bpf_sha256 = Some(digest.clone());
        status.loader_instance = Some("loader".into());
        let text = format!("L400PLAT1 20 {digest} loader supervisor runtime database\n");
        assert!(receipt(&text, &status, 39, |_| true));
        assert!(!receipt(&text, &status, 19, |_| true));
        assert!(!receipt(&text, &status, 40, |_| true));
        for id in ["loader", "supervisor", "runtime", "database"] {
            assert!(!receipt(&text, &status, 21, |current| current != id));
        }
        for invalid in [
            text.repeat(2),
            text.replace("loader", "old"),
            text.replace("runtime", "database"),
            text.replace(&digest, &"a".repeat(64)),
            text.replace("PLAT1", "PLAT2"),
        ] {
            assert!(!receipt(&invalid, &status, 20, |_| true));
        }
    }

    #[test]
    fn raw_claim_alone_cannot_set_the_installed_mode() {
        let mut status = LoaderStatus::new("full", true, "active");
        status.effective_mode = Some("full".into());
        status.known_gaps = Some("none".into());
        observe(Path::new(STATUS), &mut status);
        assert_eq!(status.effective_profile(), "degraded");
    }
}
