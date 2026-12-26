//! A non-sleeping permission hook cannot parse xattrs. Retain the decision
//! only for this open description, its immutable credentials and this epoch.
//! Every reserved metadata change brackets the VFS operation with new epochs.
use super::{CATALOG, CONFIG, EACCES, read_pointer, read_u32, registry};
use aya_ebpf::{
    helpers::{bpf_get_current_pid_tgid, bpf_get_current_task_btf, bpf_probe_read_kernel},
    macros::{lsm, map},
    maps::{Array, HashMap},
    programs::LsmContext,
};
use core::{ffi::c_void, ptr};

#[map(name = "L400_EPOCH")]
static EPOCH: Array<u64> = Array::with_max_entries(1, 0);
#[map(name = "L400_HANDLES")]
static HANDLES: HashMap<u64, [u64; 2]> = HashMap::with_max_entries(65536, 0);

unsafe extern "C" {
    fn l400_next_epoch(sequence: *mut u64) -> u64;
    fn l400_file_key(file: *mut c_void, key: *mut u64) -> i32;
    fn l400_file_credentials(file: *mut c_void, cred: u64) -> i32;
    fn l400_size_change(attr: *mut c_void) -> *mut c_void;
}

#[inline(always)]
fn current() -> Result<(u64, bool), i32> {
    let config = CONFIG.get(0).ok_or(EACCES)?;
    let task = unsafe { bpf_get_current_task_btf() } as u64;
    let cred = read_pointer(task, config[0]).map_err(|_| EACCES)?;
    let service = config[8] == 1 && read_u32(cred, config[1]).map_err(|_| EACCES)? == config[7];
    Ok((cred, service))
}

#[inline(always)]
pub(super) fn service() -> bool {
    matches!(current(), Ok((_, true)))
}

#[inline(always)]
fn next() -> Result<u64, i32> {
    let sequence = EPOCH.get_ptr_mut(0).ok_or(EACCES)?;
    let value = unsafe { l400_next_epoch(sequence) };
    if value < 2 { Err(EACCES) } else { Ok(value) }
}

#[inline(always)]
fn revision(key: &[u64; 2]) -> u64 {
    CATALOG.get_ptr(key).map_or(0, |value| unsafe {
        ptr::read_volatile(ptr::addr_of!((*value)[0]))
    })
}

pub(super) struct Snapshot {
    pub(super) key: [u64; 2],
    epoch: u64,
}

impl Snapshot {
    #[inline(always)]
    pub(super) fn read(file: *mut c_void) -> Result<Self, i32> {
        let mut key = [0; 2];
        if unsafe { l400_file_key(file, key.as_mut_ptr()) } != 0 {
            return Err(EACCES);
        }
        Ok(Self {
            key,
            epoch: revision(&key),
        })
    }

    #[inline(always)]
    pub(super) fn registered(&self) -> bool {
        self.epoch != 0
    }

    #[inline(always)]
    pub(super) fn authorize(
        self,
        file: *mut c_void,
        execute: bool,
        service: bool,
    ) -> Result<(), i32> {
        if !self.registered() {
            // An existing tag outside the initial scan. Register it, then
            // demand a fresh, bracketed authorization on the next open.
            registry::reserve(
                &self.key,
                next()?,
                unsafe { registry::l400_file_inode(file) },
                true,
            )?;
            return Err(EACCES);
        }
        if self.epoch != revision(&self.key) {
            return Err(EACCES);
        }
        if service {
            // Never issue a grant that a less privileged recipient could use.
            return Ok(());
        }
        let image = if execute {
            permitted(file, false)?;
            bpf_get_current_pid_tgid() >> 32
        } else {
            0
        };
        HANDLES
            .insert(&(file as u64), &[self.epoch, image], 0)
            .map_err(|_| EACCES)
    }
}

#[inline(always)]
pub(super) fn rotate(
    dentry: *mut c_void,
    name: *const u8,
    remove: bool,
    after: bool,
) -> Result<(), i32> {
    let prefix = unsafe { bpf_probe_read_kernel(name.cast::<[u8; 10]>()) }.map_err(|_| EACCES)?;
    if prefix != *b"user.l400." {
        return Ok(());
    }
    let mut key = [0_u64; 2];
    if unsafe { super::l400_dentry_key(dentry, key.as_mut_ptr(), 0) } != 0 {
        return Err(EACCES);
    }
    let tag =
        unsafe { bpf_probe_read_kernel(name.cast::<[u8; 18]>()) } == Ok(*b"user.l400.objtype\0");
    if !after && tag && !remove {
        registry::reserve(&key, next()?, registry::dentry_inode(dentry)?, false)?;
    } else if remove && after && tag {
        let _ = CATALOG.remove(&key);
    } else if let Some(value) = CATALOG.get_ptr_mut(&key) {
        // VFS serializes changes to this inode. Update the preallocated entry
        // in place, including when a full map could not accept another key.
        unsafe { ptr::write_volatile(ptr::addr_of_mut!((*value)[0]), next()?) };
    }
    Ok(())
}

#[inline(always)]
fn permitted(file: *mut c_void, mapping: bool) -> Result<(), i32> {
    if file.is_null() {
        return Err(EACCES);
    }
    let snapshot = Snapshot::read(file)?;
    if !snapshot.registered() {
        return Ok(());
    }
    let (cred, service) = current()?;
    if service {
        return Ok(());
    }
    let handle = HANDLES.get_ptr(&(file as u64)).ok_or(EACCES)?;
    let [epoch, image] = unsafe { *handle };
    if epoch != snapshot.epoch {
        return Err(EACCES);
    }
    // An already established mapping cannot be revoked on the next read.
    // Only the kernel's exec image, separately checked at bprm, can be mapped.
    if mapping && image != 0 && image == bpf_get_current_pid_tgid() >> 32 {
        return Ok(());
    }
    if mapping || unsafe { l400_file_credentials(file, cred) } == 0 {
        return Err(EACCES);
    }
    Ok(())
}

#[inline(always)]
fn enforce(file: *mut c_void, previous: i32, mapping: bool) -> i32 {
    if previous != 0 {
        return previous;
    }
    permitted(file, mapping).err().unwrap_or(0)
}

#[lsm(hook = "file_permission")]
pub fn file_permission(ctx: LsmContext) -> i32 {
    enforce(ctx.arg::<*const c_void>(0).cast_mut(), ctx.arg(2), false)
}

#[lsm(hook = "file_truncate")]
pub fn file_truncate(ctx: LsmContext) -> i32 {
    enforce(ctx.arg::<*const c_void>(0).cast_mut(), ctx.arg(1), false)
}

#[lsm(hook = "file_receive")]
pub fn file_receive(ctx: LsmContext) -> i32 {
    enforce(ctx.arg::<*const c_void>(0).cast_mut(), ctx.arg(1), false)
}

#[lsm(hook = "file_ioctl")]
pub fn file_ioctl(ctx: LsmContext) -> i32 {
    enforce(ctx.arg::<*const c_void>(0).cast_mut(), ctx.arg(3), false)
}

#[lsm(hook = "file_ioctl_compat")]
pub fn file_ioctl_compat(ctx: LsmContext) -> i32 {
    enforce(ctx.arg::<*const c_void>(0).cast_mut(), ctx.arg(3), false)
}

#[lsm(hook = "file_lock")]
pub fn file_lock(ctx: LsmContext) -> i32 {
    enforce(ctx.arg::<*const c_void>(0).cast_mut(), ctx.arg(2), false)
}

#[lsm(hook = "mmap_file")]
pub fn mmap_file(ctx: LsmContext) -> i32 {
    let file = ctx.arg::<*const c_void>(0).cast_mut();
    let previous = ctx.arg(4);
    if file.is_null() {
        previous
    } else {
        enforce(file, previous, true)
    }
}

#[lsm(hook = "file_free_security")]
pub fn file_free_security(ctx: LsmContext) -> i32 {
    let key = ctx.arg::<*const c_void>(0) as u64;
    let _ = HANDLES.remove(&key);
    0
}

#[lsm(hook = "inode_setattr")]
pub fn inode_setattr(ctx: LsmContext) -> i32 {
    let previous: i32 = ctx.arg(3);
    if previous != 0 {
        return previous;
    }
    let mut key = [0; 2];
    if unsafe {
        super::l400_dentry_key(ctx.arg::<*const c_void>(1).cast_mut(), key.as_mut_ptr(), 0)
    } != 0
    {
        return EACCES;
    }
    if CATALOG.get_ptr(&key).is_none() || service() {
        return 0;
    }
    // Size changes by *CHANGE holders require the authorized file itself.
    // A raw truncate by path or a change of owner/mode is service-only.
    let file = unsafe { l400_size_change(ctx.arg::<*const c_void>(2).cast_mut()) };
    enforce(file, 0, false)
}
