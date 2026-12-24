use crate::runtime::{LoaderStatus, read_trusted_loader_status};
use std::{
    fs, io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

#[derive(Clone)]
pub(super) struct KernelGuard {
    pub(super) job_cgroups: bool,
    status: PathBuf,
    device: u64,
    inode: u64,
    uid: u32,
    instance: String,
}

impl KernelGuard {
    pub fn bind(root: &Path, status: &Path) -> io::Result<Self> {
        let metadata = fs::symlink_metadata(root)?;
        if !metadata.is_dir() || metadata.is_symlink() {
            return Err(io::Error::other(
                "Kernel protection requires an existing catalog",
            ));
        }
        let current = read_trusted_loader_status(status).map_err(io::Error::other)?;
        let guard = Self {
            job_cgroups: false,
            status: status.into(),
            device: metadata.dev(),
            inode: metadata.ino(),
            uid: unsafe { libc::geteuid() },
            instance: current.loader_instance.clone().unwrap_or_default(),
        };
        guard.validate(&current)?;
        Ok(guard)
    }

    fn validate(&self, current: &LoaderStatus) -> io::Result<()> {
        if !current.protection_active
            || current.phase != "active"
            || self.instance.is_empty()
            || current.loader_instance.as_deref() != Some(&self.instance)
            || current.service_uid != Some(self.uid)
            || current.catalog_device != Some(self.device)
            || current.catalog_inode != Some(self.inode)
            || current.attached_hooks.as_deref() != Some(l400_ebpf_common::L400_POLICY_HOOKS)
            || current.policy_version.as_deref() != Some(l400_ebpf_common::L400_POLICY_VERSION)
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Kernel protection unavailable or bound to another runtime/catalog",
            ));
        }
        Ok(())
    }

    pub fn report(&self) -> io::Result<LoaderStatus> {
        let mut status = self.current()?;
        crate::runtime::installed::observe(&self.status, &mut status);
        Ok(status)
    }

    pub fn current(&self) -> io::Result<LoaderStatus> {
        let result = read_trusted_loader_status(&self.status)
            .map_err(io::Error::other)
            .and_then(|status| {
                self.validate(&status)?;
                Ok(status)
            });
        if result.is_err() {
            crate::cancellation::cancel_current();
        }
        result
    }

    pub fn check(&self) -> io::Result<()> {
        self.current().map(|_| ())
    }

    pub fn publish_worker_status(&self) -> io::Result<fs::File> {
        self.check()?;
        crate::runtime::workers::publish(&self.status, &self.instance)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn writer_snapshot_preserves_bound_guard_and_missing_status_never_becomes_a_report() {
        use super::super::{PeerCredentials, Session};
        use std::os::unix::fs::PermissionsExt;
        use std::os::unix::net::UnixStream;
        use std::sync::{Arc, atomic::AtomicBool};
        let root = tempfile::Builder::new()
            .permissions(std::fs::Permissions::from_mode(0o700))
            .tempdir()
            .unwrap();
        crate::bootstrap_l400_root(root.path()).unwrap();
        super::super::private_directory(&root.path().join(".jobs")).unwrap();
        let mut session = Session::create(
            root.path(),
            PeerCredentials {
                pid: std::process::id() as i32,
                uid: unsafe { libc::geteuid() },
                gid: unsafe { libc::getegid() },
            },
            None,
        )
        .unwrap();
        let (channel, _peer) = UnixStream::pair().unwrap();
        session.writer_channel = Some(channel);
        let status = root.path().join("missing-loader-status");
        session.kernel_guard = Some(KernelGuard {
            job_cgroups: false,
            status: status.clone(),
            device: 123,
            inode: 456,
            uid: 789,
            instance: "synthetic-not-a-live-loader".into(),
        });
        let snapshot = session
            .writer_snapshot(Arc::new(AtomicBool::new(false)))
            .unwrap();
        let guard = snapshot.kernel_guard.as_ref().unwrap();
        assert_eq!(guard.status, status);
        assert_eq!(guard.instance, "synthetic-not-a-live-loader");
        assert!(guard.current().is_err());
        assert!(!status.exists());
    }
    #[test]
    fn previous_policy_cannot_certify_routing_type_and_historical_indexes_stay_fixed() {
        let guard = KernelGuard {
            job_cgroups: false,
            status: "/unused".into(),
            device: 123,
            inode: 456,
            uid: 789,
            instance: "instance".into(),
        };
        let mut status = LoaderStatus::new("full", true, "active");
        status.loader_instance = Some("instance".into());
        status.service_uid = Some(789);
        status.catalog_device = Some(123);
        status.catalog_inode = Some(456);
        status.policy_version = Some("v2.3".into());
        assert!(guard.validate(&status).is_err());
        status.policy_version = Some("v2.4".into());
        assert!(guard.validate(&status).is_err());
        status.policy_version = Some(l400_ebpf_common::L400_POLICY_VERSION.into());
        assert!(guard.validate(&status).is_err());
        status.attached_hooks = Some(l400_ebpf_common::L400_POLICY_HOOKS.into());
        assert!(guard.validate(&status).is_ok());
        assert_eq!(l400_ebpf_common::policy::object_type(b"*JOBD"), Some(15));
        assert_eq!(l400_ebpf_common::policy::object_type(b"*CLS"), Some(16));
        assert_eq!(l400_ebpf_common::policy::object_type(b"*RTGE"), Some(17));
    }
    #[test]
    fn requires_same_live_loader_catalog_uid_and_policy() {
        let guard = KernelGuard {
            job_cgroups: false,
            status: "/unused".into(),
            device: 123,
            inode: 456,
            uid: 789,
            instance: "instance".into(),
        };
        let mut status = LoaderStatus::new("full", true, "active");
        status.loader_instance = Some("instance".into());
        status.service_uid = Some(789);
        status.catalog_device = Some(123);
        status.catalog_inode = Some(456);
        status.policy_version = Some(l400_ebpf_common::L400_POLICY_VERSION.into());
        status.attached_hooks = Some(l400_ebpf_common::L400_POLICY_HOOKS.into());
        assert!(guard.validate(&status).is_ok());
        for variant in 0..10 {
            let mut bad = status.clone();
            match variant {
                0 => bad.protection_active = false,
                1 => bad.phase = "lost".into(),
                2 => bad.loader_instance = Some("replacement".into()),
                3 => bad.service_uid = Some(0),
                4 => bad.catalog_device = Some(0),
                5 => bad.catalog_inode = Some(0),
                6 => bad.policy_version = None,
                7 => bad.attached_hooks = None,
                8 => bad.attached_hooks = Some("file_open".to_owned()),
                _ => bad.loader_instance = None,
            }
            assert!(guard.validate(&bad).is_err(), "variant {variant}");
        }
    }
}
