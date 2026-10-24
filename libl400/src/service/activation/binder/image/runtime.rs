//! Explicit reviewed, already resident runtime modules. No dlopen or searching.
use super::*;
use crate::compiler::service::image::Requirements;
use std::collections::BTreeSet;
#[derive(Clone, Debug, serde::Serialize)]
pub struct Module {
    pub soname: String,
    pub path: std::path::PathBuf,
    pub sha256: String,
    pub dependencies: Vec<String>,
    #[serde(skip)]
    base: usize,
}
struct Names {
    wanted: BTreeSet<String>,
    loaded: Vec<(String, usize)>,
    failed: bool,
}
unsafe extern "C" fn collect(info: *mut libc::dl_phdr_info, _: usize, data: *mut c_void) -> i32 {
    let data = unsafe { &mut *data.cast::<Names>() };
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if info.is_null() {
            return;
        }
        let info = unsafe { &*info };
        if info.dlpi_name.is_null() {
            return;
        }
        let path = unsafe { CStr::from_ptr(info.dlpi_name) }.to_string_lossy();
        let p = Path::new(path.as_ref());
        if let Some(name) = p.file_name().and_then(|n| n.to_str())
            && data.wanted.contains(name)
        {
            data.loaded
                .push((path.into_owned(), info.dlpi_addr as usize));
        }
    }));
    if result.is_err() {
        data.failed = true;
        1
    } else {
        0
    }
}
/// Capture is read-only evidence, NOT trust approval. Only explicit names are
/// inspected; the main executable, other processes and /proc are never read.
pub fn capture(names: &[&str]) -> Result<Vec<Module>, Error> {
    let mut data = Names {
        wanted: names.iter().map(|s| s.to_string()).collect(),
        loaded: vec![],
        failed: false,
    };
    unsafe {
        libc::dl_iterate_phdr(Some(collect), (&mut data as *mut Names).cast());
    }
    if data.failed {
        return Err(Error::Unavailable);
    }
    let mut out = vec![];
    for (path, base) in data.loaded {
        let path = Path::new(&path).canonicalize()?;
        let bytes = crate::compiler::service::read(&path, 64 * 1024 * 1024)?;
        let soname = super::managed_elf::soname(&bytes)?;
        if !data.wanted.contains(&soname) {
            return Err(Error::Invalid("Resident runtime SONAME changed"));
        }
        out.push(Module {
            soname,
            path,
            sha256: crate::spool::digest(&bytes),
            dependencies: super::managed_elf::runtime_dependencies(&bytes)?,
            base,
        });
    }
    out.sort_by(|a, b| a.soname.cmp(&b.soname));
    if out.windows(2).any(|p| p[0].soname == p[1].soname) {
        return Err(Error::Invalid("Ambiguous resident runtime SONAME"));
    }
    Ok(out)
}
/// Read-only recursive capture of an EXISTING dependency closure, not approval.
/// A missing/denied dependency stops capture; it is never loaded or searched on disk.
pub fn capture_closure(names: &[&str]) -> Result<Vec<Module>, Error> {
    let mut wanted = names.iter().map(|s| s.to_string()).collect::<BTreeSet<_>>();
    for _ in 0..16 {
        let refs = wanted.iter().map(String::as_str).collect::<Vec<_>>();
        let modules = capture(&refs)?;
        let before = wanted.len();
        for m in &modules {
            wanted.extend(m.dependencies.iter().cloned());
        }
        if wanted.len() > 32 {
            return Err(Error::Capacity);
        }
        if wanted.len() == before {
            if modules.len() != wanted.len()
                || modules.iter().any(|m| {
                    m.dependencies
                        .iter()
                        .any(|d| !modules.iter().any(|x| &x.soname == d))
                })
            {
                return Err(Error::Invalid("Runtime dependency is not already resident"));
            }
            return Ok(modules);
        }
    }
    Err(Error::Capacity)
}
pub struct Approval {
    modules: Vec<Module>,
    cobol_host: bool,
}
impl Approval {
    /// # Safety
    /// The trusted host must review origins/compatibility of these EXISTING process
    /// runtime modules, paths and hashes independently. Capturing a module does not
    /// authenticate it. Modules must stay resident and unchanged for process life;
    /// no uncoordinated dlopen/dlclose or hostile native writers are permitted.
    pub unsafe fn reviewed_resident_modules(modules: Vec<Module>) -> Result<Self, Error> {
        if modules.is_empty() || modules.len() > 32 {
            return Err(Error::Invalid("Reviewed resident runtimes required"));
        }
        if modules.iter().any(|m| {
            m.dependencies
                .iter()
                .any(|d| !modules.iter().any(|x| &x.soname == d))
        }) {
            return Err(Error::Invalid("Reviewed runtime closure is incomplete"));
        }
        Ok(Self {
            modules,
            cobol_host: false,
        })
    }
    /// # Safety
    /// The host explicitly approves its already compiled, reviewed local COBOL
    /// frame ABI callback. This is not installed CALL or a new dispatcher.
    pub unsafe fn with_reviewed_cobol_host(mut self) -> Self {
        self.cobol_host = true;
        self
    }
    pub fn modules(&self) -> &[Module] {
        &self.modules
    }
    pub(super) fn verify(&self, r: &Requirements) -> Result<(), Error> {
        let names = self
            .modules
            .iter()
            .map(|m| m.soname.as_str())
            .collect::<Vec<_>>();
        let fresh = capture(&names)?;
        if fresh.len() != self.modules.len()
            || fresh.iter().zip(&self.modules).any(|(a, b)| {
                a.soname != b.soname
                    || a.path != b.path
                    || a.sha256 != b.sha256
                    || a.base != b.base
                    || a.dependencies != b.dependencies
            })
        {
            return Err(Error::Invalid("Reviewed resident runtime identity changed"));
        }
        if r.needed
            .iter()
            .any(|n| !self.modules.iter().any(|m| &m.soname == n))
        {
            return Err(Error::Invalid(
                "Image requests a runtime not already reviewed/resident",
            ));
        }
        for (name, weak) in r
            .imports
            .iter()
            .map(|s| (s, false))
            .chain(r.weak_imports.iter().map(|s| (s, true)))
        {
            let name = CString::new(name.as_str()).map_err(|_| Error::Invalid("Runtime symbol"))?;
            unsafe {
                libc::dlerror();
            }
            let p = unsafe { libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()) };
            let error = unsafe { libc::dlerror() };
            if p.is_null() {
                if weak {
                    continue;
                }
                return Err(Error::Invalid("Required reviewed runtime import is absent"));
            }
            if !error.is_null() {
                return Err(Error::Invalid("Runtime symbol resolution failed"));
            }
            let mut info = std::mem::MaybeUninit::<libc::Dl_info>::uninit();
            if unsafe { libc::dladdr(p, info.as_mut_ptr()) } == 0 {
                return Err(Error::Invalid("Runtime symbol origin unavailable"));
            }
            let info = unsafe { info.assume_init() };
            let reviewed_host = self.cobol_host
                && name.to_bytes() == b"l400_service_cobol_call_v1"
                && std::ptr::eq(p, (cobol::l400_service_cobol_call_v1 as *const ()).cast());
            if !reviewed_host
                && !self
                    .modules
                    .iter()
                    .any(|m| m.base == info.dli_fbase as usize)
            {
                return Err(Error::Invalid(
                    "Runtime import resolved outside reviewed resident modules",
                ));
            }
        }
        Ok(())
    }
    pub(super) fn verify_cobol_ops(&self, expected: [usize; 3]) -> Result<(), Error> {
        for (name, address) in ["cob_is_initialized", "cob_init", "cob_tidy"]
            .into_iter()
            .zip(expected)
        {
            let name = CString::new(name).unwrap();
            let p = unsafe { libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()) };
            if p as usize != address {
                return Err(Error::Invalid(
                    "COBOL image scope differs from reviewed resident libcob",
                ));
            }
        }
        Ok(())
    }
    pub(super) fn digest(&self) -> Result<String, Error> {
        Ok(crate::spool::digest(&serde_json::to_vec(&serde_json::json!({"modules":self.modules,"cobol_host_abi":self.cobol_host,"host_abi_source_sha256":if self.cobol_host{Some(crate::spool::digest(include_bytes!("../cobol.rs")))}else{None}})).map_err(|_|Error::Invalid("Runtime identity encoding"))?))
    }
}
