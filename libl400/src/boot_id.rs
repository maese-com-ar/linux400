//! Authentic Linux boot identity, with one strictly validated private bind route.
use std::{
    fs::{File, OpenOptions},
    io::{self, Read},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{
            ffi::OsStrExt,
            fs::{MetadataExt, OpenOptionsExt},
        },
    },
};
const NATIVE: &str = "/proc/sys/kernel/random/boot_id";
const PRIVATE: &str = "/run/oracle-ci-linux400/boot_id";
fn denied(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, message)
}
fn bounded(mut file: File, limit: u64) -> io::Result<String> {
    let mut text = String::new();
    file.by_ref().take(limit + 1).read_to_string(&mut text)?;
    if text.len() as u64 > limit {
        return Err(denied("Boot identity evidence exceeds bound"));
    }
    Ok(text)
}
fn value(text: &str) -> io::Result<String> {
    let s = text.trim();
    if s.len() != 36
        || !s.bytes().enumerate().all(|(i, b)| {
            if [8, 13, 18, 23].contains(&i) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
    {
        return Err(denied("Invalid kernel boot UUID"));
    }
    Ok(s.into())
}
fn proc_file(file: &File) -> io::Result<()> {
    let mut fs = std::mem::MaybeUninit::<libc::statfs>::uninit();
    if unsafe { libc::fstatfs(file.as_raw_fd(), fs.as_mut_ptr()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    if unsafe { fs.assume_init() }.f_type as u64 != libc::PROC_SUPER_MAGIC as u64 {
        return Err(denied("Boot identity evidence is not procfs"));
    }
    Ok(())
}
fn open_proc(path: &str) -> io::Result<File> {
    let f = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(path)?;
    proc_file(&f)?;
    Ok(f)
}
fn private_file() -> io::Result<File> {
    let mut dir = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open("/")?;
    for name in ["run", "oracle-ci-linux400", "boot_id"] {
        let m = dir.metadata()?;
        // Namespace-remapped root need not appear as UID0, but CI must not own
        // or be able to write any ancestor. Named POSIX ACL write grants use mask bits.
        if m.uid() == unsafe { libc::geteuid() } || m.mode() & 0o022 != 0 {
            return Err(denied("Private boot ancestor is writable or CI-owned"));
        }
        let name = std::ffi::CString::new(std::ffi::OsStr::new(name).as_bytes()).unwrap();
        let directory = if name.as_bytes() == b"boot_id" {
            0
        } else {
            libc::O_DIRECTORY
        };
        let fd = unsafe {
            libc::openat(
                dir.as_raw_fd(),
                name.as_ptr(),
                libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK | directory,
            )
        };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        dir = unsafe { File::from_raw_fd(fd) };
    }
    if !dir.metadata()?.is_file() {
        return Err(denied("Private boot identity is not a regular file"));
    }
    proc_file(&dir)?;
    let mut flags = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    if unsafe { libc::fstatvfs(dir.as_raw_fd(), flags.as_mut_ptr()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    if unsafe { flags.assume_init() }.f_flag & libc::ST_RDONLY == 0 {
        return Err(denied("Private boot bind is not readonly"));
    }
    let info = bounded(
        open_proc(&format!("/proc/self/fdinfo/{}", dir.as_raw_fd()))?,
        8192,
    )?;
    let ids: Vec<_> = info
        .lines()
        .filter_map(|l| l.strip_prefix("mnt_id:"))
        .collect();
    if ids.len() != 1 {
        return Err(denied("Boot descriptor mount ID unavailable"));
    }
    let id = ids[0]
        .trim()
        .parse::<u64>()
        .map_err(|_| denied("Invalid boot descriptor mount ID"))?;
    validate_mount(
        &bounded(open_proc("/proc/self/mountinfo")?, 1024 * 1024)?,
        id,
    )?;
    Ok(dir)
}
fn validate_mount(text: &str, id: u64) -> io::Result<()> {
    let mut found = false;
    for line in text.lines() {
        let (left, right) = line
            .split_once(" - ")
            .ok_or_else(|| denied("Invalid mount evidence"))?;
        let f: Vec<_> = left.split_whitespace().collect();
        let Some(first) = f.first() else {
            return Err(denied("Empty mount evidence"));
        };
        let mid = first
            .parse::<u64>()
            .map_err(|_| denied("Invalid mount ID"))?;
        if mid != id {
            continue;
        }
        if found
            || f.len() < 6
            || f[3] != "/sys/kernel/random/boot_id"
            || f[4] != PRIVATE
            || !f[5].split(',').any(|o| o == "ro")
            || f[5].split(',').any(|o| o == "rw")
            || right.split_whitespace().next() != Some("proc")
        {
            return Err(denied(
                "Private bind does not identify readonly kernel boot_id",
            ));
        }
        found = true;
    }
    if !found {
        return Err(denied("Boot mount ID absent from kernel evidence"));
    }
    Ok(())
}
pub(crate) fn read() -> io::Result<String> {
    let file = match open_proc(NATIVE) {
        Ok(f) => f,
        // Only a hidden/absent native path admits the fixed authenticated route.
        // Permission failures, malformed data or filesystem mismatch never fallback.
        Err(e) if e.kind() == io::ErrorKind::NotFound => private_file()?,
        Err(e) => return Err(e),
    };
    value(&bounded(file, 128)?)
}
#[cfg(test)]
mod tests {
    use super::*;
    const RECORD: &str = "42 1 0:8 /sys/kernel/random/boot_id /run/oracle-ci-linux400/boot_id ro,nosuid,nodev - proc proc rw";
    #[test]
    fn readonly_bind_evidence_allows_rw_superblock_but_not_rw_bind() {
        validate_mount(RECORD, 42).unwrap();
    }
    #[test]
    fn copies_other_proc_files_missing_or_ambiguous_mounts_deny() {
        for text in [
            RECORD.replace(" - proc ", " - tmpfs "),
            RECORD.replace("/sys/kernel/random/boot_id", "/sys/kernel/random/uuid"),
            RECORD.replace("ro,nosuid", "rw,nosuid"),
            RECORD.replace(PRIVATE, "/run/other/boot_id"),
            format!("{RECORD}\n{RECORD}"),
            String::new(),
        ] {
            assert!(validate_mount(&text, 42).is_err());
        }
        assert!(validate_mount(RECORD, 43).is_err());
    }
    #[test]
    fn boot_uuid_validation_rejects_placeholder_and_extra_payload() {
        assert_eq!(
            value("12345678-1234-1234-1234-123456789abc\n").unwrap(),
            "12345678-1234-1234-1234-123456789abc"
        );
        for text in [
            "test-boot",
            "",
            "12345678-1234-1234-1234-123456789abz",
            "12345678-1234-1234-1234-123456789abc\nmore",
        ] {
            assert!(value(text).is_err());
        }
    }
    #[test]
    fn copied_writable_and_symlink_files_never_supply_proc_evidence() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let dir = tempfile::tempdir().unwrap();
        let copy = dir.path().join("copy");
        std::fs::write(&copy, "12345678-1234-1234-1234-123456789abc").unwrap();
        for mode in [0o444, 0o666] {
            std::fs::set_permissions(&copy, std::fs::Permissions::from_mode(mode)).unwrap();
            assert!(open_proc(copy.to_str().unwrap()).is_err());
        }
        let link = dir.path().join("symlink");
        symlink(NATIVE, &link).unwrap();
        assert!(open_proc(link.to_str().unwrap()).is_err());
    }

    #[test]
    fn native_read_is_authentic_and_stable_without_private_bind() {
        assert_eq!(read().unwrap(), read().unwrap());
    }
}
