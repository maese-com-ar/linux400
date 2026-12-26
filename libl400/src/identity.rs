//! Effective Unix credentials. Environment variables are never identity proofs.

use std::ffi::CStr;
use std::io;

const MAX_NSS_BUFFER: usize = 1024 * 1024;

pub fn user_name(uid: u32) -> io::Result<Option<String>> {
    let mut size = 4096;
    loop {
        let mut entry: libc::passwd = unsafe { std::mem::zeroed() };
        let mut buffer = vec![0u8; size];
        let mut result = std::ptr::null_mut();
        let status = unsafe {
            libc::getpwuid_r(
                uid,
                &mut entry,
                buffer.as_mut_ptr().cast(),
                size,
                &mut result,
            )
        };
        if status == libc::ERANGE && size < MAX_NSS_BUFFER {
            size *= 2;
            continue;
        }
        if status != 0 {
            return Err(io::Error::from_raw_os_error(status));
        }
        if result.is_null() {
            return Ok(None);
        }
        // pw_name points into buffer until this function returns.
        return Ok(Some(
            unsafe { CStr::from_ptr(entry.pw_name) }
                .to_string_lossy()
                .into_owned(),
        ));
    }
}

pub(crate) fn group_name(gid: u32) -> io::Result<Option<String>> {
    let mut size = 4096;
    loop {
        let mut entry: libc::group = unsafe { std::mem::zeroed() };
        let mut buffer = vec![0u8; size];
        let mut result = std::ptr::null_mut();
        let status = unsafe {
            libc::getgrgid_r(
                gid,
                &mut entry,
                buffer.as_mut_ptr().cast(),
                size,
                &mut result,
            )
        };
        if status == libc::ERANGE && size < MAX_NSS_BUFFER {
            size *= 2;
            continue;
        }
        if status != 0 {
            return Err(io::Error::from_raw_os_error(status));
        }
        if result.is_null() {
            return Ok(None);
        }
        return Ok(Some(
            unsafe { CStr::from_ptr(entry.gr_name) }
                .to_string_lossy()
                .into_owned(),
        ));
    }
}

pub fn current_profile() -> String {
    if let Some(context) = crate::context::current() {
        return context.identity.profile;
    }
    let uid = unsafe { libc::geteuid() };
    user_name(uid)
        .ok()
        .flatten()
        .map(|name| name.to_uppercase())
        .unwrap_or_else(|| format!("UID{uid}"))
}

pub fn current_groups() -> io::Result<Vec<String>> {
    if let Some(context) = crate::context::current() {
        return Ok(context.identity.groups);
    }
    current_group_ids()?
        .into_iter()
        .map(|gid| {
            group_name(gid).map(|name| name.unwrap_or_else(|| format!("GID{gid}")).to_uppercase())
        })
        .collect()
}

pub(crate) fn current_group_ids() -> io::Result<Vec<u32>> {
    if let Some(context) = crate::context::current() {
        return Ok(context.identity.group_ids);
    }
    // Group membership can change during credential setup. Retry on size changes.
    let mut gids = Vec::new();
    for _ in 0..4 {
        let count = unsafe { libc::getgroups(0, std::ptr::null_mut()) };
        if count < 0 {
            return Err(io::Error::last_os_error());
        }
        gids.resize(count as usize, 0);
        let actual = unsafe { libc::getgroups(count, gids.as_mut_ptr()) };
        if actual >= 0 {
            gids.truncate(actual as usize);
            gids.push(unsafe { libc::getegid() });
            gids.sort_unstable();
            gids.dedup();
            return Ok(gids);
        }
        let error = io::Error::last_os_error();
        if error.raw_os_error() != Some(libc::EINVAL) {
            return Err(error);
        }
    }
    Err(io::Error::other(
        "group membership changed during identity lookup",
    ))
}

/// Resolve account groups through NSS; no names or memberships come from clients.
pub(crate) fn account_identity(uid: u32, gid: u32) -> io::Result<crate::auth::L400Identity> {
    let name = user_name(uid)?
        .ok_or_else(|| io::Error::new(io::ErrorKind::PermissionDenied, "Unknown peer account"))?;
    let c_name = std::ffi::CString::new(name.as_str()).map_err(io::Error::other)?;
    let mut groups = vec![0; 16];
    loop {
        let mut count = groups.len() as libc::c_int;
        let status =
            unsafe { libc::getgrouplist(c_name.as_ptr(), gid, groups.as_mut_ptr(), &mut count) };
        if !(0..=65536).contains(&count) {
            return Err(io::Error::other("Invalid account group count"));
        }
        if status >= 0 {
            groups.truncate(count as usize);
            break;
        }
        if count as usize <= groups.len() {
            return Err(io::Error::other("Account group lookup failed"));
        }
        groups.resize(count as usize, 0);
    }
    let profile = name.to_uppercase();
    let mut group_names = Vec::new();
    groups.sort_unstable();
    groups.dedup();
    for group in &groups {
        group_names.push(
            group_name(*group)?
                .unwrap_or_else(|| format!("GID{group}"))
                .to_uppercase(),
        );
    }
    group_names.sort();
    group_names.dedup();
    Ok(crate::auth::L400Identity {
        profile: profile.clone(),
        uid,
        owner: profile,
        groups: group_names,
        group_ids: groups,
    })
}

pub fn current_uid() -> u32 {
    crate::context::current()
        .map(|context| context.identity.uid)
        .unwrap_or_else(|| unsafe { libc::geteuid() })
}

/// NSS account lookup. CL profile names are case insensitive; Unix names use
/// their canonical spelling first, then the conventional lowercase spelling.
pub(crate) fn named_account(name: &str) -> io::Result<Option<(u32, u32)>> {
    for candidate in [name.to_string(), name.to_ascii_lowercase()] {
        let candidate = std::ffi::CString::new(candidate).map_err(io::Error::other)?;
        let mut size = 4096;
        loop {
            let mut entry: libc::passwd = unsafe { std::mem::zeroed() };
            let mut buffer = vec![0u8; size];
            let mut result = std::ptr::null_mut();
            let status = unsafe {
                libc::getpwnam_r(
                    candidate.as_ptr(),
                    &mut entry,
                    buffer.as_mut_ptr().cast(),
                    size,
                    &mut result,
                )
            };
            if status == libc::ERANGE && size < MAX_NSS_BUFFER {
                size *= 2;
                continue;
            }
            if status != 0 {
                return Err(io::Error::from_raw_os_error(status));
            }
            if !result.is_null() {
                return Ok(Some((entry.pw_uid, entry.pw_gid)));
            }
            break;
        }
    }
    Ok(None)
}

pub(crate) fn named_group(name: &str) -> io::Result<Option<u32>> {
    for candidate in [name.to_string(), name.to_ascii_lowercase()] {
        let candidate = std::ffi::CString::new(candidate).map_err(io::Error::other)?;
        let mut size = 4096;
        loop {
            let mut entry: libc::group = unsafe { std::mem::zeroed() };
            let mut buffer = vec![0u8; size];
            let mut result = std::ptr::null_mut();
            let status = unsafe {
                libc::getgrnam_r(
                    candidate.as_ptr(),
                    &mut entry,
                    buffer.as_mut_ptr().cast(),
                    size,
                    &mut result,
                )
            };
            if status == libc::ERANGE && size < MAX_NSS_BUFFER {
                size *= 2;
                continue;
            }
            if status != 0 {
                return Err(io::Error::from_raw_os_error(status));
            }
            if !result.is_null() {
                return Ok(Some(entry.gr_gid));
            }
            break;
        }
    }
    Ok(None)
}

/// Numeric selectors bind revocation to the stored identity after NSS renames.
pub(crate) fn group_selector(name: &str, allow_id: bool) -> io::Result<Option<u32>> {
    let normalized = name.to_ascii_uppercase();
    if let Some(id) = normalized.strip_prefix("*GID:") {
        if !allow_id {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "GID selectors require revocation",
            ));
        }
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Invalid group ID",
            ));
        }
        return id
            .parse::<u32>()
            .map(Some)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "Invalid group ID"));
    }
    named_group(name)
}

pub(crate) fn account_group_ids(uid: u32) -> io::Result<Vec<u32>> {
    let name = user_name(uid)?.ok_or_else(|| io::Error::other("Unknown account"))?;
    let (_, gid) = named_account(&name)?.ok_or_else(|| io::Error::other("Account disappeared"))?;
    let name = std::ffi::CString::new(name).map_err(io::Error::other)?;
    let mut groups = vec![0; 16];
    loop {
        let mut count = groups.len() as libc::c_int;
        let status =
            unsafe { libc::getgrouplist(name.as_ptr(), gid, groups.as_mut_ptr(), &mut count) };
        if !(0..=65536).contains(&count) {
            return Err(io::Error::other("Invalid account group count"));
        }
        if status >= 0 {
            groups.truncate(count as usize);
            groups.sort_unstable();
            groups.dedup();
            return Ok(groups);
        }
        if count as usize <= groups.len() {
            return Err(io::Error::other("Account group lookup failed"));
        }
        groups.resize(count as usize, 0);
    }
}

#[cfg(test)]
mod group_tests {
    #[test]
    fn numerical_group_selectors_are_bounded_and_revoke_only() {
        use super::group_selector;
        assert_eq!(group_selector("*gid:0", true).unwrap(), Some(0));
        assert_eq!(
            group_selector("*GID:4294967295", true).unwrap(),
            Some(u32::MAX)
        );
        assert!(group_selector("*GID:42", false).is_err());
        for value in ["*GID:", "*GID:-1", "*GID:+1", "*GID:4294967296", "*GID:42x"] {
            assert!(group_selector(value, true).is_err(), "{value}");
        }
    }
}
