//! Maintain a persistent (inode, device) boundary, independently of the
//! shorter-lived inode pointer. Only a zero-link final release may retire an
//! entry. Never remove a replacement that has already reused the same number.
use super::{CATALOG, CONFIG, EACCES, l400_dentry_key, read_pointer};
use aya_ebpf::{
    macros::{lsm, map},
    maps::{HashMap, LruHashMap},
    programs::LsmContext,
};
use core::{ffi::c_void, ptr};

#[map(name = "L400_CHANGING")]
static CHANGING: HashMap<[u64; 2], u8> = HashMap::with_max_entries(4096, 0);
// This *negative* cache may evict freely. Missing proof fails closed when
// the native permissions do not allow inspecting an existing dentry.
#[map(name = "L400_NATIVE")]
static NATIVE: LruHashMap<u64, [u64; 2]> = LruHashMap::with_max_entries(16384, 0);

unsafe extern "C" {
    fn l400_retired_key(inode: *mut c_void, key: *mut u64) -> i32;
    pub(super) fn l400_file_inode(file: *mut c_void) -> u64;
}

#[inline(always)]
pub(super) fn remember_native(file: *mut c_void, key: &[u64; 2]) {
    let inode = unsafe { l400_file_inode(file) };
    if inode != 0 {
        let _ = NATIVE.insert(&inode, key, 0);
    }
}

#[inline(always)]
pub(super) fn confirmed_native(inode: u64, key: &[u64; 2]) -> bool {
    let indexed = CONFIG
        .get(0)
        .is_some_and(|config| config[10] != 0 && key[1] == u64::from(config[10]));
    (indexed
        || NATIVE
            .get_ptr(&inode)
            .is_some_and(|value| unsafe { *value } == *key))
        && CATALOG.get_ptr(key).is_none()
}

#[inline(always)]
pub(super) fn dentry_inode(dentry: *mut c_void) -> Result<u64, i32> {
    let config = CONFIG.get(0).ok_or(EACCES)?;
    read_pointer(dentry as u64, config[9]).map_err(|_| EACCES)
}

#[inline(always)]
pub(super) fn reserve(key: &[u64; 2], epoch: u64, inode: u64, only_new: bool) -> Result<(), i32> {
    // The per-key try-lock brackets the compare/remove in inode_free_security.
    // No waiting or sleeping in a VFS hook. A collision rejects registration.
    CHANGING.insert(key, &1, 1).map_err(|_| EACCES)?;
    let _ = NATIVE.remove(&inode);
    let result = CATALOG.insert(key, &[epoch, inode], u64::from(only_new));
    let _ = CHANGING.remove(key);
    result.map_err(|_| EACCES)
}

#[inline(always)]
pub(super) fn observe_service(dentry: *mut c_void) {
    let mut key = [0_u64; 2];
    if unsafe { l400_dentry_key(dentry, key.as_mut_ptr(), 0) } != 0
        || CATALOG.get_ptr(&key).is_none()
        || CHANGING.insert(&key, &1, 1).is_err()
    {
        return;
    }
    // At unlink/overwrite the dentry pins the current inode. Rebind an
    // evicted or loader-seeded entry without changing its authority epoch.
    if let Some(value) = CATALOG.get_ptr_mut(&key)
        && let Ok(inode) = dentry_inode(dentry)
    {
        unsafe { ptr::write_volatile(ptr::addr_of_mut!((*value)[1]), inode) };
    }
    let _ = CHANGING.remove(&key);
}

#[lsm(hook = "inode_free_security")]
pub fn inode_free_security(ctx: LsmContext) -> i32 {
    let inode = ctx.arg::<*const c_void>(0).cast_mut();
    let _ = NATIVE.remove(&(inode as u64));
    let mut key = [0_u64; 2];
    if unsafe { l400_retired_key(inode, key.as_mut_ptr()) } != 0
        || CATALOG.get_ptr(&key).is_none()
        || CHANGING.insert(&key, &1, 1).is_err()
    {
        return 0;
    }
    if let Some(value) = CATALOG.get_ptr(&key)
        && unsafe { ptr::read_volatile(ptr::addr_of!((*value)[1])) } == inode as u64
    {
        let _ = CATALOG.remove(&key);
    }
    let _ = CHANGING.remove(&key);
    0
}
