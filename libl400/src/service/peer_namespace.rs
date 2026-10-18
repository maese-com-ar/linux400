//! Refuse unmapped or ambiguous Unix peer identities before NSS/session creation.
//! Kernel credentials are translated into the receiver's user namespace. An
//! unmapped ID can equal the configured overflow ID, including a mapped nobody.
use std::fs::OpenOptions;
use std::io::{self, Read};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;

const MAP_BYTES: usize = 64 * 1024;
const ID_LIMIT: u64 = u32::MAX as u64; // -1 is not a valid UID/GID.

fn denied() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "Unix peer UID/GID is unmapped or ambiguous in the receiver user namespace",
    )
}

fn number(text: &str) -> io::Result<u64> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(denied());
    }
    text.parse().map_err(|_| denied())
}

struct Mapping(Vec<[u64; 3]>);
impl Mapping {
    fn parse(text: &str) -> io::Result<Self> {
        if text.len() > MAP_BYTES {
            return Err(denied());
        }
        let mut rows = Vec::new();
        for line in text.lines().filter(|line| !line.trim().is_empty()) {
            let values: Vec<_> = line.split_ascii_whitespace().collect();
            if values.len() != 3 {
                return Err(denied());
            }
            let row = [number(values[0])?, number(values[1])?, number(values[2])?];
            if row[2] == 0
                || row[0].checked_add(row[2]).is_none_or(|end| end > ID_LIMIT)
                || row[1].checked_add(row[2]).is_none_or(|end| end > ID_LIMIT)
            {
                return Err(denied());
            }
            rows.push(row);
        }
        if rows.is_empty() {
            return Err(denied());
        }
        for column in [0, 1] {
            let mut ranges: Vec<_> = rows.iter().map(|r| (r[column], r[column] + r[2])).collect();
            ranges.sort_unstable();
            if ranges.windows(2).any(|pair| pair[0].1 > pair[1].0) {
                return Err(denied());
            }
        }
        Ok(Self(rows))
    }

    fn complete(&self) -> bool {
        self.0.len() == 1 && self.0[0] == [0, 0, ID_LIMIT]
    }

    fn admits(&self, id: u32, overflow: Option<u32>) -> bool {
        if id == u32::MAX {
            return false;
        }
        if self.complete() {
            return true;
        }
        // Even a mapped overflow value is ambiguous in a restricted namespace:
        // foreign unmapped IDs may have been converted to that same value.
        overflow.is_some_and(|overflow| id != overflow)
            && self
                .0
                .iter()
                .any(|r| u64::from(id) >= r[0] && u64::from(id) < r[0] + r[2])
    }
}

fn kernel_text(path: &str, limit: usize) -> io::Result<String> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(path)?;
    let mut stat = std::mem::MaybeUninit::<libc::statfs>::uninit();
    if unsafe { libc::fstatfs(file.as_raw_fd(), stat.as_mut_ptr()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    if unsafe { stat.assume_init() }.f_type as u64 != libc::PROC_SUPER_MAGIC as u64
        || !file.metadata()?.is_file()
    {
        return Err(denied());
    }
    let mut text = String::new();
    file.take(limit as u64 + 1).read_to_string(&mut text)?;
    if text.len() > limit {
        return Err(denied());
    }
    Ok(text)
}

fn overflow(path: &str, map: &Mapping) -> io::Result<Option<u32>> {
    // A complete mapping cannot produce an unmapped kernel ID. It does not
    // require /proc/sys, which may legitimately be hidden in a full namespace.
    if map.complete() {
        return Ok(None);
    }
    let value = number(kernel_text(path, 32)?.trim())?;
    if value >= ID_LIMIT {
        return Err(denied());
    }
    Ok(Some(value as u32))
}

fn check(
    uid: u32,
    gid: u32,
    users: &Mapping,
    groups: &Mapping,
    uid_overflow: Option<u32>,
    gid_overflow: Option<u32>,
) -> io::Result<()> {
    if !users.admits(uid, uid_overflow) || !groups.admits(gid, gid_overflow) {
        return Err(denied());
    }
    Ok(())
}

pub(super) fn verify(uid: u32, gid: u32) -> io::Result<()> {
    let users = Mapping::parse(&kernel_text("/proc/self/uid_map", MAP_BYTES)?)?;
    let groups = Mapping::parse(&kernel_text("/proc/self/gid_map", MAP_BYTES)?)?;
    check(
        uid,
        gid,
        &users,
        &groups,
        overflow("/proc/sys/kernel/overflowuid", &users)?,
        overflow("/proc/sys/kernel/overflowgid", &groups)?,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn complete_mapping_admits_real_nobody_without_overflow_sysctls() {
        let map = Mapping::parse("0 0 4294967295\n").unwrap();
        for id in [0, 1, 1001, 65534, u32::MAX - 1] {
            assert!(map.admits(id, None));
        }
        assert!(!map.admits(u32::MAX, None));
        assert_eq!(overflow("/missing-not-a-fallback", &map).unwrap(), None);
    }

    #[test]
    fn restricted_mapping_rejects_overflow_even_when_the_value_is_mapped() {
        let single = Mapping::parse("1000 0 1").unwrap();
        assert!(single.admits(1000, Some(65534)));
        assert!(!single.admits(1, Some(65534)));
        assert!(!single.admits(65534, Some(65534)));
        assert!(!single.admits(1000, None));
        let range = Mapping::parse("0 100000 65535").unwrap();
        assert!(!range.admits(65534, Some(65534)));
        assert!(range.admits(1001, Some(65534)));
        assert!(!range.admits(1001, Some(1001)));
        assert!(range.admits(65534, Some(1001)));
    }

    #[test]
    fn malformed_overlapping_or_out_of_range_maps_fail_closed() {
        for text in [
            "",
            "0 0",
            "0 0 1 2",
            "-1 0 1",
            "+1 0 1",
            "0 x 1",
            "0 0 0",
            "4294967295 0 1",
            "0 4294967295 1",
            "0 0 4294967296",
            "0 0 2\n1 10 1",
            "0 0 2\n10 1 1",
        ] {
            assert!(Mapping::parse(text).is_err(), "{text}");
        }
        assert!(Mapping::parse(&"0 0 1\n".repeat(MAP_BYTES)).is_err());
    }

    #[test]
    fn a_valid_uid_does_not_admit_an_ambiguous_or_unmapped_gid() {
        let users = Mapping::parse("0 0 4294967295").unwrap();
        let groups = Mapping::parse("1000 0 1").unwrap();
        assert!(check(1, 1000, &users, &groups, None, Some(65534)).is_ok());
        assert!(check(1, 65534, &users, &groups, None, Some(65534)).is_err());
        assert!(check(1, 1, &users, &groups, None, Some(65534)).is_err());
    }

    #[test]
    fn copied_and_symlinked_kernel_evidence_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let copied = dir.path().join("map");
        std::fs::write(&copied, "0 0 4294967295").unwrap();
        assert!(kernel_text(copied.to_str().unwrap(), MAP_BYTES).is_err());
        let link = dir.path().join("link");
        std::os::unix::fs::symlink("/proc/self/uid_map", &link).unwrap();
        assert!(kernel_text(link.to_str().unwrap(), MAP_BYTES).is_err());
    }

    #[test]
    fn authentic_current_namespace_admits_current_service_credentials() {
        verify(unsafe { libc::geteuid() }, unsafe { libc::getegid() }).unwrap();
    }
}
