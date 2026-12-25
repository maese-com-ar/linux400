use std::alloc::{Layout, alloc, dealloc};
use std::ops::{Deref, DerefMut};
use std::slice;

/// Linux renameat2 with the kernel's atomic flags and libc's errno convention.
/// Rust's bundled musl need not export the renameat2 C wrapper. Calling the
/// architecture-specific SYS constant through libc::syscall avoids that link
/// dependency without a rename/unlink fallback or weakening RENAME_NOREPLACE.
///
/// # Safety
/// Both path pointers must refer to valid NUL-terminated strings for the call.
#[cfg(target_os = "linux")]
pub(crate) unsafe fn renameat2(
    olddirfd: libc::c_int,
    oldpath: *const libc::c_char,
    newdirfd: libc::c_int,
    newpath: *const libc::c_char,
    flags: libc::c_uint,
) -> libc::c_int {
    // libc's syscall wrapper converts the kernel's negative errno to -1 and
    // sets thread-local errno on GNU and musl alike. Return that result intact.
    unsafe {
        libc::syscall(
            libc::SYS_renameat2,
            olddirfd,
            oldpath,
            newdirfd,
            newpath,
            flags,
        ) as libc::c_int
    }
}

/// Un buffer alineado para operaciones de I/O directo (O_DIRECT).
/// Garantiza alineación a 4096 bytes para máxima compatibilidad con FS Linux y ZFS.
pub struct AlignedBuffer {
    ptr: *mut u8,
    layout: Layout,
    len: usize,
}

impl AlignedBuffer {
    pub fn new(len: usize) -> Self {
        // Redondear len al múltiplo de 4096 más cercano si es necesario para O_DIRECT
        let aligned_len = (len + 4095) & !4095;
        let layout = Layout::from_size_align(aligned_len, 4096)
            .expect("Falla al crear Layout para AlignedBuffer");

        unsafe {
            let ptr = alloc(layout);
            if ptr.is_null() {
                panic!("Memory allocation failed for AlignedBuffer");
            }
            // Inicializar con ceros para seguridad
            std::ptr::write_bytes(ptr, 0, aligned_len);

            Self {
                ptr,
                layout,
                len: aligned_len,
            }
        }
    }

    pub fn from_slice(src: &[u8]) -> Self {
        let mut buf = Self::new(src.len());
        buf[..src.len()].copy_from_slice(src);
        buf
    }
}

impl Deref for AlignedBuffer {
    type Target = [u8];
    fn deref(&self) -> &Self::Target {
        unsafe { slice::from_raw_parts(self.ptr, self.len) }
    }
}

impl DerefMut for AlignedBuffer {
    fn deref_mut(&mut self) -> &mut Self::Target {
        unsafe { slice::from_raw_parts_mut(self.ptr, self.len) }
    }
}

impl Drop for AlignedBuffer {
    fn drop(&mut self) {
        unsafe {
            dealloc(self.ptr, self.layout);
        }
    }
}

unsafe impl Send for AlignedBuffer {}
unsafe impl Sync for AlignedBuffer {}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn renameat2_noreplace_collision_preserves_both_files() {
        use std::ffi::CString;
        use std::os::fd::AsRawFd;
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(directory.path().join("source"), b"new").unwrap();
        std::fs::write(directory.path().join("target"), b"old").unwrap();
        let parent = std::fs::File::open(directory.path()).unwrap();
        let source = CString::new("source").unwrap();
        let target = CString::new("target").unwrap();
        let result = unsafe {
            renameat2(
                parent.as_raw_fd(),
                source.as_ptr(),
                parent.as_raw_fd(),
                target.as_ptr(),
                libc::RENAME_NOREPLACE,
            )
        };
        let error = std::io::Error::last_os_error();
        assert_eq!(result, -1);
        assert_eq!(error.raw_os_error(), Some(libc::EEXIST));
        assert_eq!(
            std::fs::read(directory.path().join("source")).unwrap(),
            b"new"
        );
        assert_eq!(
            std::fs::read(directory.path().join("target")).unwrap(),
            b"old"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn renameat2_moves_between_directory_fds_without_overwrite() {
        use std::ffi::CString;
        use std::os::fd::AsRawFd;
        let source_dir = tempfile::tempdir().unwrap();
        let target_dir = tempfile::tempdir().unwrap();
        std::fs::write(source_dir.path().join("source"), b"new").unwrap();
        let from = std::fs::File::open(source_dir.path()).unwrap();
        let to = std::fs::File::open(target_dir.path()).unwrap();
        let source = CString::new("source").unwrap();
        let target = CString::new("target").unwrap();
        assert_eq!(
            unsafe {
                renameat2(
                    from.as_raw_fd(),
                    source.as_ptr(),
                    to.as_raw_fd(),
                    target.as_ptr(),
                    libc::RENAME_NOREPLACE,
                )
            },
            0
        );
        assert!(!source_dir.path().join("source").exists());
        assert_eq!(
            std::fs::read(target_dir.path().join("target")).unwrap(),
            b"new"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn renameat2_invalid_flags_fail_without_fallback() {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        let directory = tempfile::tempdir().unwrap();
        let from = directory.path().join("source");
        let to = directory.path().join("target");
        std::fs::write(&from, b"new").unwrap();
        let source = CString::new(from.as_os_str().as_bytes()).unwrap();
        let target = CString::new(to.as_os_str().as_bytes()).unwrap();
        let result = unsafe {
            renameat2(
                libc::AT_FDCWD,
                source.as_ptr(),
                libc::AT_FDCWD,
                target.as_ptr(),
                libc::c_uint::MAX,
            )
        };
        let error = std::io::Error::last_os_error();
        assert_eq!(result, -1);
        assert_eq!(error.raw_os_error(), Some(libc::EINVAL));
        assert_eq!(std::fs::read(from).unwrap(), b"new");
        assert!(!to.exists());
    }

    #[test]
    fn test_alignment() {
        let buf = AlignedBuffer::new(100);
        assert_eq!(buf.len(), 4096);
        assert_eq!(buf.as_ptr() as usize % 4096, 0);
    }

    #[test]
    fn test_from_slice() {
        let data = b"hello world";
        let buf = AlignedBuffer::from_slice(data);
        assert_eq!(&buf[..data.len()], data);
    }
}
