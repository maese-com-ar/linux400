#![no_std]
#![no_main]

use aya_ebpf::{
    bindings::bpf_dynptr,
    helpers::{
        bpf_dynptr_from_mem, bpf_get_current_pid_tgid, bpf_get_current_task_btf, bpf_loop,
        bpf_probe_read_kernel,
    },
    macros::{lsm, map},
    maps::{Array, HashMap},
    programs::LsmContext,
};
use core::ffi::c_void;
mod handles;
mod registry;
use l400_ebpf_common::{
    policy::{self, Authority, PolicyError},
    *,
};

#[map(name = "L400_STATS")]
static STATS: HashMap<u32, u64> = HashMap::with_max_entries(64, 0);
// Sleepable hooks can migrate CPUs: per-CPU scratch is not an ownership boundary.
// Each synchronous invocation owns one map value keyed by the full PID/TID pair.
struct Scratch {
    buffer: [u8; 4096],
    parser: policy::Parser,
    result: policy::Accumulator,
    search: GroupSearch,
}
#[map(name = "L400_SCRATCH")]
static SCRATCH: HashMap<u64, Scratch> = HashMap::with_max_entries(4096, 0);
#[map(name = "L400_POLICY_V2")]
static CONFIG: Array<[u32; POLICY_CONFIG_WORDS]> = Array::with_max_entries(1, 0);
// Stable filesystem identity. A second lifetime token is used only to retire
// an unlinked inode, never to decide whether a live object is protected.
#[map(name = "L400_CATALOG")]
static CATALOG: HashMap<[u64; 2], [u64; 2]> = HashMap::with_max_entries(65536, 0);
static ZERO: Scratch = Scratch {
    buffer: [0; 4096],
    parser: policy::Parser::new(),
    result: policy::Accumulator::new(),
    search: GroupSearch::EMPTY,
};

unsafe extern "C" {
    fn bpf_get_file_xattr(file: *mut c_void, name__str: *const u8, value_p: *mut bpf_dynptr)
    -> i32;
}
unsafe extern "C" {
    fn bpf_get_dentry_xattr(
        dentry: *mut c_void,
        name__str: *const u8,
        value_p: *mut bpf_dynptr,
    ) -> i32;
}
unsafe extern "C" {
    fn l400_dentry_key(dentry: *mut c_void, key: *mut u64, parent: i32) -> i32;
}
const EACCES: i32 = -13;

#[inline(always)]
fn inc_stat(key: u32) {
    if let Some(value) = STATS.get_ptr_mut(&key) {
        // Approximate diagnostic counters; never used for authorization.
        unsafe {
            *value = (*value).wrapping_add(1);
        }
    } else {
        let _ = STATS.insert(&key, &1, 1);
    }
}
#[inline(always)]
fn xattr(file: *mut c_void, name: &'static [u8], buffer: &mut [u8; 4096]) -> Result<usize, i32> {
    let mut ptr: bpf_dynptr = unsafe { core::mem::zeroed() };
    if unsafe { bpf_dynptr_from_mem(buffer.as_mut_ptr().cast(), 4096, 0, &mut ptr) } != 0 {
        return Err(EACCES);
    }
    let len = unsafe { bpf_get_file_xattr(file, name.as_ptr(), &mut ptr) };
    if len < 0 {
        Err(len)
    } else if len > 4096 {
        Err(EACCES)
    } else {
        Ok(len as usize)
    }
}
#[inline(always)]
fn read_u32(base: u64, offset: u32) -> Result<u32, PolicyError> {
    unsafe { bpf_probe_read_kernel((base + u64::from(offset)) as *const u32) }
        .map_err(|_| PolicyError)
}
#[inline(always)]
fn read_pointer(base: u64, offset: u32) -> Result<u64, PolicyError> {
    let ptr = unsafe { bpf_probe_read_kernel((base + u64::from(offset)) as *const u64) }
        .map_err(|_| PolicyError)?;
    if ptr == 0 { Err(PolicyError) } else { Ok(ptr) }
}
#[derive(Clone, Copy)]
struct Identity {
    uid: u32,
    gid: u32,
    groups: u64,
    count: u32,
}
impl Identity {
    #[inline(always)]
    fn current(config: &[u32; POLICY_CONFIG_WORDS]) -> Result<Self, PolicyError> {
        let task = unsafe { bpf_get_current_task_btf() } as u64;
        let cred = read_pointer(task, config[0])?;
        let groups = read_pointer(cred, config[3])?;
        let count = read_u32(groups, config[4])?;
        if count > 65536 {
            return Err(PolicyError);
        }
        Ok(Self {
            uid: read_u32(cred, config[1])?,
            gid: read_u32(cred, config[2])?,
            groups,
            count,
        })
    }
    #[inline(always)]
    fn in_group(&self, gid: u32, offset: u32, scratch: &mut Scratch) -> Result<bool, PolicyError> {
        if gid == self.gid {
            return Ok(true);
        }
        scratch.search = GroupSearch {
            base: self.groups,
            offset,
            gid,
            lo: 0,
            hi: self.count,
            found: false,
            failed: false,
        };
        let mut pointer = scratch as *mut Scratch;
        let result = unsafe {
            bpf_loop(
                17,
                search_group as *mut c_void,
                (&mut pointer as *mut *mut Scratch).cast(),
                0,
            )
        };
        let search = &scratch.search;
        if result < 0 || search.failed {
            return Err(PolicyError);
        }
        if search.found {
            Ok(true)
        } else if search.lo >= search.hi {
            Ok(false)
        } else {
            Err(PolicyError)
        }
    }
}
struct GroupSearch {
    base: u64,
    offset: u32,
    gid: u32,
    lo: u32,
    hi: u32,
    found: bool,
    failed: bool,
}
impl GroupSearch {
    const EMPTY: Self = Self {
        base: 0,
        offset: 0,
        gid: 0,
        lo: 0,
        hi: 0,
        found: false,
        failed: false,
    };
}
extern "C" fn search_group(_index: u32, opaque: *mut c_void) -> i64 {
    let scratch = unsafe { &mut **opaque.cast::<*mut Scratch>() };
    let search = &mut scratch.search;
    if search.hi > 65536 || search.lo > search.hi {
        search.failed = true;
        return 1;
    }
    if search.lo >= search.hi {
        return 1;
    }
    let mid = search.lo + (search.hi - search.lo) / 2;
    let found = match read_u32(search.base, search.offset + mid * 4) {
        Ok(found) => found,
        Err(_) => {
            search.failed = true;
            return 1;
        }
    };
    if found == search.gid {
        search.found = true;
        return 1;
    }
    if found < search.gid {
        search.lo = mid + 1;
    } else {
        search.hi = mid;
    }
    0
}

struct Evaluation {
    buffer: *const u8,
    len: u32,
    scratch: *mut Scratch,
    identity: Identity,
    group_offset: u32,
    failed: bool,
}
extern "C" fn evaluate_byte(index: u32, opaque: *mut c_void) -> i64 {
    let state = unsafe { &mut *opaque.cast::<Evaluation>() };
    if index > state.len || index > 4096 {
        state.failed = true;
        return 1;
    }
    let byte = if index == state.len {
        b','
    } else {
        if index >= 4096 {
            state.failed = true;
            return 1;
        }
        // Preserve an explicit pointer bound across LLVM's u32 register copies.
        unsafe {
            *state
                .buffer
                .add((core::hint::black_box(index) & 4095) as usize)
        }
    };
    let scratch = unsafe { &mut *state.scratch };
    let entry = match scratch.parser.push(byte) {
        Ok(Some(entry)) => entry,
        Ok(None) => return 0,
        Err(_) => {
            state.failed = true;
            return 1;
        }
    };
    let member = if entry.kind == 2 {
        match state
            .identity
            .in_group(entry.id, state.group_offset, scratch)
        {
            Ok(member) => member,
            Err(_) => {
                state.failed = true;
                return 1;
            }
        }
    } else {
        false
    };
    if scratch
        .result
        .observe(entry, state.identity.uid, member)
        .is_err()
    {
        state.failed = true;
        return 1;
    }
    0
}
#[inline(always)]
fn evaluate(
    scratch: &mut Scratch,
    len: usize,
    identity: Identity,
    owner: u32,
    group_offset: u32,
) -> Result<Authority, PolicyError> {
    if len > 4096 {
        return Err(PolicyError);
    }
    let mut state = Evaluation {
        buffer: scratch.buffer.as_ptr(),
        len: len as u32,
        scratch,
        identity,
        group_offset,
        failed: false,
    };
    if len > 0 {
        let result = unsafe {
            bpf_loop(
                (len + 1) as u32,
                evaluate_byte as *mut c_void,
                (&mut state as *mut Evaluation).cast(),
                0,
            )
        };
        if result != (len + 1) as i64 || state.failed {
            return Err(PolicyError);
        }
    }
    Ok(scratch.result.result(identity.uid, owner))
}
#[inline(always)]
fn check(file: *mut c_void, execute: bool, scratch: &mut Scratch) -> Result<(), i32> {
    let snapshot = handles::Snapshot::read(file)?;
    let buffer = &mut scratch.buffer;
    let len = match xattr(file, b"user.l400.objtype\0", buffer) {
        Ok(len) => len,
        Err(-61 | -95) => {
            // A reservation with no readable tag may be a concurrent change.
            if snapshot.registered() && !handles::service() {
                return Err(EACCES);
            }
            if !snapshot.registered() {
                registry::remember_native(file, &snapshot.key);
            }
            if execute {
                inc_stat(STAT_EXEC_ALLOWED_NATIVE);
            }
            return Ok(());
        }
        Err(-13 | -1)
            if !snapshot.registered()
                && registry::confirmed_native(
                    unsafe { registry::l400_file_inode(file) },
                    &snapshot.key,
                ) =>
        {
            return Ok(());
        }
        Err(_) => return Err(EACCES),
    };
    let index = policy::object_type(unsafe { core::slice::from_raw_parts(buffer.as_ptr(), len) })
        .ok_or_else(|| {
        inc_stat(STAT_DENIED_INVALID_TAG);
        EACCES
    })?;
    inc_stat(STAT_OBJTYPE_BASE + index as u32);
    if execute {
        if len != 4 || buffer[..4] != *b"*PGM" {
            inc_stat(STAT_EXEC_DENIED_WRONG_TYPE);
            return Err(EACCES);
        }
        let len = xattr(file, b"user.l400.objattr\0", buffer).map_err(|_| EACCES)?;
        if !policy::executable_attribute(unsafe {
            core::slice::from_raw_parts(buffer.as_ptr(), len)
        }) {
            inc_stat(STAT_EXEC_DENIED_INVALID_FORMAT);
            return Err(EACCES);
        }
    }
    let config = CONFIG.get(0).ok_or(EACCES)?;
    let identity = Identity::current(config).map_err(|_| EACCES)?;
    let len = xattr(file, b"user.l400.owner_uid\0", buffer).map_err(|_| EACCES)?;
    let owner = policy::number(unsafe { core::slice::from_raw_parts(buffer.as_ptr(), len) })
        .ok_or(EACCES)?;
    let len = xattr(file, b"user.l400.auth\0", buffer).map_err(|_| EACCES)?;
    let authority = evaluate(scratch, len, identity, owner, config[5]).map_err(|_| EACCES)?;
    // Only the configured, isolated service account may mediate physical storage.
    // Format and metadata validation still apply to that account.
    let service = config[8] == 1 && identity.uid == config[7];
    let flags = if execute {
        0
    } else {
        read_u32(file as u64, config[6]).map_err(|_| EACCES)?
    };
    let required = if flags & (3 | 0x200 | 0x400) != 0 {
        Authority::Change
    } else {
        Authority::Use
    };
    if !service && authority < required {
        inc_stat(if execute {
            STAT_EXEC_DENIED_EXCLUDE
        } else {
            STAT_OPEN_DENIED_EXCLUDE
        });
        return Err(EACCES);
    }
    snapshot.authorize(file, execute, service)?;
    inc_stat(if execute {
        STAT_EXEC_ALLOWED_PGM
    } else {
        STAT_OPEN_ALLOWED
    });
    Ok(())
}
#[inline(always)]
fn enforce(file: *mut c_void, execute: bool, previous: i32) -> i32 {
    if previous != 0 {
        return previous;
    }
    if file.is_null() {
        return EACCES;
    }
    let key = bpf_get_current_pid_tgid();
    // BPF_NOEXIST prevents a reentrant invocation from sharing mutable scratch.
    if SCRATCH.insert(&key, &ZERO, 1).is_err() {
        return EACCES;
    }
    let result = match SCRATCH.get_ptr_mut(&key) {
        Some(ptr) => check(file, execute, unsafe { &mut *ptr })
            .err()
            .unwrap_or(0),
        None => EACCES,
    };
    let _ = SCRATCH.remove(&key);
    result
}
#[lsm(hook = "file_open", sleepable)]
pub fn file_open(ctx: LsmContext) -> i32 {
    enforce(
        ctx.arg::<*const c_void>(0) as *mut c_void,
        false,
        ctx.arg(1),
    )
}
#[lsm(hook = "bprm_creds_from_file", sleepable)]
pub fn bprm_creds_from_file(ctx: LsmContext) -> i32 {
    // Return the decision in this hook; no lossy intermediate guard map.
    enforce(ctx.arg::<*const c_void>(1) as *mut c_void, true, ctx.arg(2))
}
/// Protect the identity of existing tagged objects, including replacement targets.
/// A proof of absence expires when the inode is released or a tag is reserved.
#[inline(always)]
fn namespace_object(dentry: *mut c_void, scratch: &mut Scratch) -> Result<(), i32> {
    let config = CONFIG.get(0).ok_or(EACCES)?;
    let inode =
        unsafe { bpf_probe_read_kernel((dentry as u64 + u64::from(config[9])) as *const u64) }
            .map_err(|_| EACCES)?;
    // A negative destination has no inode or attributes; never pass it to the kfunc.
    if inode == 0 {
        return Ok(());
    }
    let mut key = [0; 2];
    if unsafe { l400_dentry_key(dentry, key.as_mut_ptr(), 0) } != 0
        || CATALOG.get_ptr(&key).is_some()
    {
        return Err(EACCES);
    }
    let mut ptr: bpf_dynptr = unsafe { core::mem::zeroed() };
    if unsafe { bpf_dynptr_from_mem(scratch.buffer.as_mut_ptr().cast(), 4096, 0, &mut ptr) } != 0 {
        return Err(EACCES);
    }
    let len =
        unsafe { bpf_get_dentry_xattr(dentry, c"user.l400.objtype".as_ptr().cast(), &mut ptr) };
    match len {
        -61 | -95 => Ok(()),
        -13 | -1 if registry::confirmed_native(inode, &key) => Ok(()),
        // Any present tag is a boundary, even an invalid or empty one.
        _ => Err(EACCES),
    }
}
#[inline(always)]
fn namespace_entry(dentry: *mut c_void, scratch: &mut Scratch) -> Result<(), i32> {
    namespace_object(dentry, scratch)?;
    let mut key = [0_u64; 2];
    if unsafe { l400_dentry_key(dentry, key.as_mut_ptr(), 1) } != 0 {
        return Err(EACCES);
    }
    if CATALOG.get_ptr(&key).is_some() {
        Err(EACCES)
    } else {
        Ok(())
    }
}
#[inline(always)]
fn namespace_change(first: *mut c_void, second: *mut c_void, previous: i32) -> i32 {
    if previous != 0 {
        return previous;
    }
    let Some(config) = CONFIG.get(0) else {
        return EACCES;
    };
    let task = unsafe { bpf_get_current_task_btf() } as u64;
    if config[8] == 1
        && read_pointer(task, config[0]).and_then(|cred| read_u32(cred, config[1])) == Ok(config[7])
    {
        registry::observe_service(first);
        if !second.is_null() {
            registry::observe_service(second);
        }
        return 0;
    }
    let key = bpf_get_current_pid_tgid();
    if SCRATCH.insert(&key, &ZERO, 1).is_err() {
        return EACCES;
    }
    let result = match SCRATCH.get_ptr_mut(&key) {
        Some(ptr) => {
            let scratch = unsafe { &mut *ptr };
            let result = namespace_entry(first, scratch);
            if result.is_ok() && !second.is_null() {
                namespace_entry(second, scratch).err().unwrap_or(0)
            } else {
                result.err().unwrap_or(0)
            }
        }
        None => EACCES,
    };
    let _ = SCRATCH.remove(&key);
    if result != 0 {
        inc_stat(STAT_NAMESPACE_DENIED);
    }
    result
}
#[lsm(hook = "inode_unlink", sleepable)]
pub fn inode_unlink(ctx: LsmContext) -> i32 {
    namespace_change(
        ctx.arg::<*const c_void>(1) as *mut c_void,
        core::ptr::null_mut(),
        ctx.arg(2),
    )
}
#[lsm(hook = "inode_rmdir", sleepable)]
pub fn inode_rmdir(ctx: LsmContext) -> i32 {
    namespace_change(
        ctx.arg::<*const c_void>(1) as *mut c_void,
        core::ptr::null_mut(),
        ctx.arg(2),
    )
}
#[lsm(hook = "inode_rename", sleepable)]
pub fn inode_rename(ctx: LsmContext) -> i32 {
    namespace_change(
        ctx.arg::<*const c_void>(1) as *mut c_void,
        ctx.arg::<*const c_void>(3) as *mut c_void,
        ctx.arg(4),
    )
}
// inode_link and inode_mkdir are not sleepable on the supported kernel.
#[lsm(hook = "path_link", sleepable)]
pub fn path_link(ctx: LsmContext) -> i32 {
    namespace_change(
        ctx.arg::<*const c_void>(0) as *mut c_void,
        ctx.arg::<*const c_void>(2) as *mut c_void,
        ctx.arg(3),
    )
}
#[lsm(hook = "path_mkdir", sleepable)]
pub fn path_mkdir(ctx: LsmContext) -> i32 {
    namespace_change(
        ctx.arg::<*const c_void>(1) as *mut c_void,
        core::ptr::null_mut(),
        ctx.arg(3),
    )
}
#[lsm(hook = "inode_create", sleepable)]
pub fn inode_create(ctx: LsmContext) -> i32 {
    namespace_change(
        ctx.arg::<*const c_void>(1) as *mut c_void,
        core::ptr::null_mut(),
        ctx.arg(3),
    )
}
#[lsm(hook = "inode_symlink", sleepable)]
pub fn inode_symlink(ctx: LsmContext) -> i32 {
    namespace_change(
        ctx.arg::<*const c_void>(1) as *mut c_void,
        core::ptr::null_mut(),
        ctx.arg(3),
    )
}
#[lsm(hook = "inode_mknod", sleepable)]
pub fn inode_mknod(ctx: LsmContext) -> i32 {
    namespace_change(
        ctx.arg::<*const c_void>(1) as *mut c_void,
        core::ptr::null_mut(),
        ctx.arg(4),
    )
}
/// Reserved attributes may contain the actual object data, e.g. *DTAARA.
/// Only the service may read or modify this projection. The kernel's own
/// xattr helpers still verify open and execution rights separately.
#[inline(always)]
fn metadata_access(name: *const u8, previous: i32) -> i32 {
    if previous != 0 {
        return previous;
    }
    let prefix = match unsafe { bpf_probe_read_kernel(name.cast::<[u8; 10]>()) } {
        Ok(prefix) => prefix,
        Err(_) => return EACCES,
    };
    if prefix != *b"user.l400." {
        return 0;
    }
    let Some(config) = CONFIG.get(0) else {
        return EACCES;
    };
    let task = unsafe { bpf_get_current_task_btf() } as u64;
    if config[8] == 1
        && read_pointer(task, config[0]).and_then(|cred| read_u32(cred, config[1])) == Ok(config[7])
    {
        return 0;
    }
    inc_stat(STAT_METADATA_DENIED);
    EACCES
}
#[lsm(hook = "inode_getxattr")]
pub fn inode_getxattr(ctx: LsmContext) -> i32 {
    metadata_access(ctx.arg(1), ctx.arg(2))
}
#[lsm(hook = "inode_setxattr")]
pub fn inode_setxattr(ctx: LsmContext) -> i32 {
    pre_change(ctx, false, 6)
}
#[lsm(hook = "inode_removexattr")]
pub fn inode_removexattr(ctx: LsmContext) -> i32 {
    pre_change(ctx, true, 3)
}

#[inline(always)]
fn pre_change(ctx: LsmContext, remove: bool, slot: usize) -> i32 {
    let name = ctx.arg::<*const u8>(2);
    let result = metadata_access(name, ctx.arg(slot));
    if result != 0 {
        return result;
    }
    handles::rotate(ctx.arg::<*const c_void>(1).cast_mut(), name, remove, false)
        .err()
        .unwrap_or(0)
}

#[lsm(hook = "inode_post_setxattr")]
pub fn inode_post_setxattr(ctx: LsmContext) -> i32 {
    let _ = handles::rotate(
        ctx.arg::<*const c_void>(0).cast_mut(),
        ctx.arg(1),
        false,
        true,
    );
    0
}
#[lsm(hook = "inode_post_removexattr")]
pub fn inode_post_removexattr(ctx: LsmContext) -> i32 {
    let _ = handles::rotate(
        ctx.arg::<*const c_void>(0).cast_mut(),
        ctx.arg(1),
        true,
        true,
    );
    0
}
#[cfg(not(test))]
#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    unsafe { core::hint::unreachable_unchecked() }
}
