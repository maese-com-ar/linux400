//! Common mapping of explicitly approved own images. No catalog discovery.
use super::*;
pub(super) struct Mapping {
    pub handle: usize,
    pub temporary: tempfile::TempDir,
    pub addresses: Vec<*mut c_void>,
}
pub(super) fn open(
    bytes: &[u8],
    workspace: &Path,
    symbols: &[String],
    info: &elf::Info,
    process_resident: bool,
    verify: impl FnOnce() -> Result<(), Error>,
) -> Result<Mapping, Error> {
    let m = fs::symlink_metadata(workspace)?;
    if !workspace.is_absolute()
        || workspace.canonicalize()? != workspace
        || !m.is_dir()
        || m.uid() != unsafe { libc::geteuid() }
        || m.mode() & 0o077 != 0
    {
        return Err(Error::Invalid("Private owned loader workspace required"));
    }
    let temporary = tempfile::Builder::new()
        .prefix("own-c-image-")
        .tempdir_in(workspace)?;
    let path = temporary.path().join("image.so");
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    if crate::compiler::service::read(&path, crate::compiler::MAX_NATIVE_MODULE)? != bytes {
        return Err(Error::VersionChanged);
    }
    let name =
        CString::new(path.as_os_str().as_bytes()).map_err(|_| Error::Invalid("Image path"))?;
    // SAFETY: explicit reviewed own bytes. The freestanding profile admits
    // no runtime dependencies or initializers; the managed profile pins an
    // explicitly reviewed, already resident runtime closure and permits its
    // compiler-generated init/TLS. Native code is trusted, never sandboxed.

    let flags = libc::RTLD_NOW
        | libc::RTLD_LOCAL
        | if process_resident {
            libc::RTLD_NODELETE
        } else {
            0
        };
    let handle = unsafe { libc::dlopen(name.as_ptr(), flags) };
    if handle.is_null() {
        return Err(Error::Provider("dlopen rejected approved own image".into()));
    }
    let symbols = (|| {
        let mut addresses = vec![];
        for symbol in symbols {
            let name = CString::new(symbol.as_str()).unwrap();
            unsafe {
                libc::dlerror();
            }
            let address = unsafe { libc::dlsym(handle, name.as_ptr()) };
            if address.is_null() || !unsafe { libc::dlerror() }.is_null() {
                return Err(Error::Invalid("Image export missing"));
            }
            let mut location = std::mem::MaybeUninit::<libc::Dl_info>::uninit();
            if unsafe { libc::dladdr(address, location.as_mut_ptr()) } == 0 {
                return Err(Error::Invalid("Image symbol origin"));
            }
            let location = unsafe { location.assume_init() };
            if location.dli_fname.is_null()
                || unsafe { CStr::from_ptr(location.dli_fname) }.to_bytes()
                    != path.as_os_str().as_bytes()
                || location.dli_fbase as usize + info.symbols[symbol] != address as usize
            {
                return Err(Error::Invalid(
                    "Image symbol resolved outside approved object",
                ));
            }
            addresses.push(address);
        }
        verify()?;
        Ok(addresses)
    })();
    let addresses = match symbols {
        Ok(a) => a,
        Err(e) => {
            // No provider initializer ran. Do not hide an uncertain unload
            // or retry it through another path if the system rejects close.
            if unsafe { libc::dlclose(handle) } != 0 {
                let retained = temporary.keep();
                return Err(Error::Provider(format!(
                    "{e}; dlclose failed, own image retained at {}, no retry",
                    retained.display()
                )));
            }
            return Err(e);
        }
    };
    Ok(Mapping {
        handle: handle as usize,
        temporary,
        addresses,
    })
}
