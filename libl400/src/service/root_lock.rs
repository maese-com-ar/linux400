//! Cross-process exclusion for runtime ownership and kernel catalog loading.
use std::{
    fs::{File, OpenOptions},
    io,
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::fs::{MetadataExt, OpenOptionsExt},
    },
    path::Path,
};

fn denied(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, message)
}

/// Hold for the entire runtime lifetime, or until the loader has attached every
/// hook. Never unlink this file: all participants must lock the same inode.
pub fn lock_catalog_root(root: &Path) -> io::Result<File> {
    let directory = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(root)?;
    let owner = directory.metadata()?;
    if owner.mode() & 0o022 != 0 {
        return Err(denied("Catalog root is writable by other users"));
    }
    let flags = libc::O_RDWR | libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK;
    let mut fd = unsafe {
        libc::openat(
            directory.as_raw_fd(),
            c".runtime.lock".as_ptr(),
            flags | libc::O_CREAT | libc::O_EXCL,
            0o600,
        )
    };
    let created = fd >= 0;
    if !created {
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::AlreadyExists {
            return Err(error);
        }
        fd = unsafe { libc::openat(directory.as_raw_fd(), c".runtime.lock".as_ptr(), flags) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
    }
    let lock = unsafe { File::from_raw_fd(fd) };
    let metadata = lock.metadata()?;
    if !metadata.is_file() || metadata.nlink() != 1 || metadata.mode() & 0o077 != 0 {
        return Err(denied("Unsafe catalog lock file"));
    }
    if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        let error = io::Error::last_os_error();
        return Err(io::Error::new(
            error.kind(),
            format!("Catalog root is in use: {error}"),
        ));
    }
    // A privileged loader may create the lock before the dedicated runtime UID.
    // Keep the inode and ownership usable by that runtime after releasing it.
    if created
        && metadata.uid() != owner.uid()
        && unsafe { libc::fchown(lock.as_raw_fd(), owner.uid(), owner.gid()) } != 0
    {
        return Err(io::Error::last_os_error());
    }
    if lock.metadata()?.uid() != owner.uid() {
        return Err(denied("Catalog lock owner differs from root owner"));
    }
    let mut current: libc::stat = unsafe { std::mem::zeroed() };
    if unsafe {
        libc::fstatat(
            directory.as_raw_fd(),
            c".runtime.lock".as_ptr(),
            &mut current,
            libc::AT_SYMLINK_NOFOLLOW,
        )
    } != 0
    {
        return Err(io::Error::last_os_error());
    }
    if current.st_ino != metadata.ino() || current.st_dev != metadata.dev() {
        return Err(denied("Catalog lock changed during acquisition"));
    }
    Ok(lock)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt};

    #[test]
    fn excludes_runtime_startup_and_releases_without_replacing_inode() {
        let root = tempfile::tempdir().unwrap();
        fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700)).unwrap();
        let socket_dir = tempfile::tempdir().unwrap();
        fs::set_permissions(socket_dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
        let lock = lock_catalog_root(root.path()).unwrap();
        let inode = lock.metadata().unwrap().ino();
        assert_eq!(
            lock_catalog_root(root.path()).unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        assert!(
            super::super::Service::bind(root.path(), &socket_dir.path().join("runtime.sock"))
                .is_err()
        );
        drop(lock);
        let service =
            super::super::Service::bind(root.path(), &socket_dir.path().join("runtime.sock"))
                .unwrap();
        assert_eq!(
            lock_catalog_root(root.path()).unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        drop(service);
        assert_eq!(
            lock_catalog_root(root.path())
                .unwrap()
                .metadata()
                .unwrap()
                .ino(),
            inode
        );
    }

    #[test]
    fn rejects_symlinks_hardlinks_and_public_lock_files() {
        let root = tempfile::tempdir().unwrap();
        fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700)).unwrap();
        let outside = tempfile::NamedTempFile::new().unwrap();
        let name = root.path().join(".runtime.lock");
        std::os::unix::fs::symlink(outside.path(), &name).unwrap();
        assert!(lock_catalog_root(root.path()).is_err());
        fs::remove_file(&name).unwrap();
        fs::hard_link(outside.path(), &name).unwrap();
        assert!(lock_catalog_root(root.path()).is_err());
        fs::remove_file(&name).unwrap();
        fs::write(&name, b"untouched").unwrap();
        fs::set_permissions(&name, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(lock_catalog_root(root.path()).is_err());
        assert_eq!(fs::read(&name).unwrap(), b"untouched");
    }
}
