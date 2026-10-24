//! Explicit in-process local image admission and residence, outside installed dispatch.
//! Never authenticate from a hash. Only a trusted host may approve reviewed own
//! native code. No third-party loader, sandbox, auto-discovery or Worker/CALL.
use super::*;
use crate::compiler::service::{
    Package,
    image::{Manifest, Plan, Receipt, Requirements},
};
use std::{
    alloc::{Layout, alloc_zeroed, dealloc},
    ffi::{CStr, CString, c_void},
    fs,
    io::Write,
    os::unix::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
    },
    path::Path,
    sync::{Mutex, MutexGuard},
};
mod elf;
mod managed_elf;
pub mod runtime;
pub fn managed_requirements(bytes: &[u8]) -> Result<Requirements, Error> {
    managed_elf::requirements(bytes)
}
/// Pure structural/integrity profile check; this is NOT source authentication.
pub fn validate_image(bytes: &[u8], manifest: &Manifest) -> Result<(), Error> {
    if manifest.runtime.is_some() {
        managed_elf::inspect(bytes, manifest).map(|_| ())
    } else {
        elf::inspect(bytes, manifest).map(|_| ())
    }
}
/// Not deserializable or derived automatically from client/catalog data.
pub struct Approval {
    receipt: Receipt,
}
impl Approval {
    /// # Safety
    /// The trusted host must establish receipt provenance outside untrusted
    /// package/image inputs: own reviewed source and compiler/linker output,
    /// correct C callbacks, no retained pointers/unwind/hidden shared state.
    /// This is an explicit native-code trust assertion, not credentials or
    /// cryptographic authentication. No externally supplied receipt auto-approval.
    /// All staging parents passed to open must remain under this trusted host's
    /// exclusive control: same-UID hostile writers/native code are outside this
    /// contract. Path-based dlopen cannot provide a sandbox or atomic fd loading.
    pub unsafe fn reviewed_project_build(receipt: Receipt) -> Result<Self, Error> {
        receipt.validate()?;
        Ok(Self { receipt })
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Ready,
    Draining,
    Closed,
    Quarantined,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub phase: Phase,
    pub instances: usize,
    pub active: usize,
}
struct Life {
    phase: Phase,
    instances: usize,
    active: usize,
}
type StateEntry = unsafe extern "C" fn(*mut c_void, u32) -> u32;
struct Resident {
    handle: usize,
    temporary: Mutex<Option<tempfile::TempDir>>,
    life: Mutex<Life>,
    plan: Plan,
    init: StateEntry,
    dispose: StateEntry,
    process_resident: bool,
    cobol_core: Option<Arc<cobol::runtime::Core>>,
    cobol_layout: Option<cobol::StateLayout>,
    cobol_modules: Vec<(String, String)>,
}
fn take<T>(m: &Mutex<T>) -> Result<MutexGuard<'_, T>, Error> {
    m.try_lock().map_err(|e| match e {
        std::sync::TryLockError::WouldBlock => Error::Busy,
        std::sync::TryLockError::Poisoned(_) => Error::Unavailable,
    })
}
impl Resident {
    fn quarantine(&self) {
        if let Ok(mut l) = self.life.lock() {
            l.phase = Phase::Quarantined;
        }
    }
    fn enter(self: &Arc<Self>, disposal: bool) -> Result<CallLease, Error> {
        let mut l = take(&self.life)?;
        match l.phase {
            Phase::Ready => {}
            Phase::Draining if disposal => {}
            Phase::Draining => return Err(Error::Closing),
            Phase::Closed => return Err(Error::Closed),
            Phase::Quarantined => return Err(Error::Unavailable),
        }
        l.active = l.active.checked_add(1).ok_or(Error::Capacity)?;
        Ok(CallLease(self.clone()))
    }
    fn create(self: &Arc<Self>) -> Result<State, Error> {
        let layout = Layout::from_size_align(
            self.plan.state_bytes as usize,
            self.plan.state_alignment as usize,
        )
        .map_err(|_| Error::Capacity)?;
        {
            let mut l = take(&self.life)?;
            if l.phase != Phase::Ready {
                return Err(Error::Closing);
            }
            if l.instances >= 32 {
                return Err(Error::Capacity);
            }
            l.instances += 1;
            l.active += 1;
        }
        // Reservation and call lease are atomic with respect to drain/unload.
        // A callback already reserved may finish; drain is not cancellation.
        let lease = CallLease(self.clone());
        let cobol_lease = if let Some(core) = &self.cobol_core {
            match core.instance() {
                Ok(v) => Some(v),
                Err(e) => {
                    let mut l = self.life.lock().map_err(|_| Error::Unavailable)?;
                    l.instances -= 1;
                    drop(l);
                    drop(lease);
                    return Err(e);
                }
            }
        } else {
            None
        };
        // SAFETY: bounded nonzero validated layout; allocation is host-owned.
        let pointer = unsafe { alloc_zeroed(layout) };
        if pointer.is_null() {
            let mut l = self.life.lock().map_err(|_| Error::Unavailable)?;
            l.instances -= 1;
            drop(l);
            drop(lease);
            return Err(Error::Capacity);
        }
        let state = State {
            data: pointer.cast(),
            length: self.plan.state_bytes,
            allocation: Some(Allocation { pointer, layout }),
            image: self.clone(),
            disposed: false,
            _cobol_lease: cobol_lease,
        };
        // SAFETY: approved own callback and exact aligned private buffer ABI.
        let rc = unsafe { (self.init)(state.data, state.length) };
        drop(lease);
        if rc != 0 {
            self.quarantine();
            return Err(Error::Provider(format!(
                "Native state init status {rc}; quarantined, no retry/rollback"
            )));
        }
        Ok(state)
    }
}
impl Drop for Resident {
    fn drop(&mut self) {
        // No foreign calls in Drop. An omitted/failed explicit close retains the
        // mapping and private file. OS process exit is the only implicit release.
        if self.life.get_mut().is_ok_and(|l| l.phase != Phase::Closed)
            && let Ok(dir) = self.temporary.get_mut()
            && let Some(dir) = dir.take()
        {
            let _ = dir.keep();
        }
    }
}
struct CallLease(Arc<Resident>);
impl Drop for CallLease {
    fn drop(&mut self) {
        if let Ok(mut l) = self.0.life.lock() {
            l.active -= 1;
        }
    }
}
struct Allocation {
    pointer: *mut u8,
    layout: Layout,
}
impl Drop for Allocation {
    fn drop(&mut self) {
        unsafe { dealloc(self.pointer, self.layout) }
    }
}
/// repr(C) prefix matches generated state_ref; all other fields are private.
#[repr(C)]
struct State {
    data: *mut c_void,
    length: u32,
    allocation: Option<Allocation>,
    image: Arc<Resident>,
    disposed: bool,
    _cobol_lease: Option<cobol::runtime::Lease>,
}
impl State {
    fn dispose(mut self) -> Result<(), Error> {
        let lease = self.image.enter(true)?;
        // SAFETY: approved own matching callback; caller owns retired instance.
        let rc = unsafe { (self.image.dispose)(self.data, self.length) };
        drop(lease);
        if rc != 0 {
            self.image.quarantine();
            return Err(Error::Provider(format!(
                "Native state dispose status {rc}; quarantined, no retry"
            )));
        }
        self.disposed = true;
        self.data = std::ptr::null_mut();
        self.allocation.take();
        // Bookkeeping after a completed native effect must not be lost merely
        // because another host thread is reading the short lifecycle mutex.
        let mut l = self.image.life.lock().map_err(|_| Error::Unavailable)?;
        l.instances -= 1;
        Ok(())
    }
}
impl Drop for State {
    fn drop(&mut self) {
        if !self.disposed {
            self.image.quarantine();
            if let Some(a) = self.allocation.take() {
                std::mem::forget(a);
            }
            // Abandoning native state is not disposal. Keep its runtime lease
            // pinned too: otherwise explicit scope.close could tidy libcob while
            // this quarantined image still accounts for an unreclaimed instance.
            if let Some(lease) = self._cobol_lease.take() {
                std::mem::forget(lease);
            }
        }
    }
}
pub struct Provider {
    native: c::Provider<State>,
}
impl Provider {
    /// Explicit disposal after Binder.close/reclaim. Native effects are not
    /// rollback; failures quarantine without replay. Drop never calls native code.
    pub fn dispose(self) -> Result<(), Error> {
        self.native.into_inner().dispose()
    }
}
fn invoke(provider: &mut Provider, args: &mut Arguments<'_>) -> Result<Option<String>, String> {
    let image = provider.native.state_ref().image.clone();
    let _lease = image.enter(false).map_err(|e| e.to_string())?;
    let _module = if let Some(core) = &image.cobol_core {
        let module = image
            .cobol_modules
            .iter()
            .find(|(name, _)| *name == args.export.name)
            .ok_or("COBOL image module association")?;
        Some(core.enter(&module.1).map_err(|e| e.to_string())?)
    } else {
        None
    };
    let result = provider.native.invoke_registered(args);
    if let Some(layout) = &image.cobol_layout {
        let state = provider.native.state_ref();
        // SAFETY: this exact host-owned bounded allocation remains live through entry.
        let bytes =
            unsafe { std::slice::from_raw_parts(state.data.cast::<u8>(), state.length as usize) };
        if layout.decode(bytes).is_err() {
            image.quarantine();
            return Err("COBOL image state corrupt; quarantined".into());
        }
    }
    result
}
/// Owned loaded code, independent of authenticated jobs. Approval admits code;
/// the existing Binder/Manager owns authorization and E2 instance selection.
pub struct Image {
    resident: Arc<Resident>,
    descriptor: Descriptor,
    payload: Vec<u8>,
    definitions: Arc<[c::Definition]>,
}
impl Image {
    /// Load only exact approved own code. The workspace must be a private owned
    /// real directory; no environment search, /proc paths or catalog discovery.
    pub fn open(
        approval: &Approval,
        package: &[u8],
        bytes: &[u8],
        workspace: &Path,
    ) -> Result<Self, Error> {
        Self::open_with(approval, None, None, package, bytes, workspace)
    }
    pub fn open_managed(
        approval: &Approval,
        runtimes: &runtime::Approval,
        cobol_runtime: Option<&cobol::Runtime>,
        package: &[u8],
        bytes: &[u8],
        workspace: &Path,
    ) -> Result<Self, Error> {
        if approval.receipt.manifest.runtime.is_none() {
            return Err(Error::Invalid(
                "Managed runtime API requires managed image profile",
            ));
        }
        Self::open_with(
            approval,
            Some(runtimes),
            cobol_runtime,
            package,
            bytes,
            workspace,
        )
    }
    fn open_with(
        approval: &Approval,
        runtimes: Option<&runtime::Approval>,
        cobol_runtime: Option<&cobol::Runtime>,
        package: &[u8],
        bytes: &[u8],
        workspace: &Path,
    ) -> Result<Self, Error> {
        approval.receipt.validate()?;
        let receipt = &approval.receipt;
        let expected = if let Some(profile) = &receipt.manifest.runtime {
            let runtime = runtimes.ok_or(Error::Invalid(
                "Explicit reviewed resident runtime approval required",
            ))?;
            runtime.verify(&profile.requirements)?;
            Manifest::from_managed_package(package, profile.requirements.clone())?
        } else {
            if runtimes.is_some() || cobol_runtime.is_some() {
                return Err(Error::Invalid("No implicit managed runtime on C profile"));
            }
            Manifest::from_package(package, receipt.manifest.plan.clone())?
        };
        let p = Package::decode(package)?;
        let mut core = None;
        let mut layout = None;
        let mut modules = vec![];
        let mut generation = None;
        if expected
            .runtime
            .as_ref()
            .is_some_and(|r| r.language == "cobol")
        {
            let scope = cobol_runtime
                .ok_or(Error::Invalid("Explicit owned libcob scope required"))?
                .image_core()?;
            let (id, ops) = scope.image_identity();
            runtimes.unwrap().verify_cobol_ops(ops)?;
            generation = Some(id);
            core = Some(scope);
            let b = p
                .recipe()
                .cobol
                .as_ref()
                .ok_or(Error::Invalid("COBOL image package recipe"))?;
            layout = Some(b.state()?);
            modules = b
                .exports
                .iter()
                .map(|e| (e.name.clone(), e.module.clone()))
                .collect();
        } else if cobol_runtime.is_some() {
            return Err(Error::Invalid(
                "COBOL scope cannot be attached to another language",
            ));
        }
        if expected != receipt.manifest || crate::spool::digest(bytes) != receipt.image_sha256 {
            return Err(Error::Invalid("Approved image/package/contract differs"));
        }
        // Pin state ABI/layout and final image bytes as part of Binder Version,
        // not only the pre-link package. A new image cannot reuse prior state.
        let mut payload = if expected.runtime.is_some() {
            b"L400MIMAGE1\n".to_vec()
        } else {
            b"L400CIMAGE1\n".to_vec()
        };
        let metadata=if let Some(runtime)=runtimes{serde_json::to_vec(&serde_json::json!({"image":receipt,"runtime_sha256":runtime.digest()?,"cobol_generation":generation}))}else{serde_json::to_vec(receipt)}.map_err(|_|Error::Invalid("Image binding encoding"))?;
        payload.extend_from_slice(&(metadata.len() as u32).to_le_bytes());
        payload.extend(metadata);
        payload.extend_from_slice(package);
        Artifact::encode(&expected.descriptor, &payload)?;
        let info = if expected.runtime.is_some() {
            managed_elf::inspect(bytes, &expected)?
        } else {
            elf::inspect(bytes, &expected)?
        };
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
        let process_resident = expected.runtime.is_some();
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
            for symbol in expected.symbols() {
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
                    || location.dli_fbase as usize + info.symbols[&symbol] != address as usize
                {
                    return Err(Error::Invalid(
                        "Image symbol resolved outside approved object",
                    ));
                }
                addresses.push(address);
            }
            if let (Some(runtime), Some(profile)) = (runtimes, &expected.runtime) {
                runtime.verify(&profile.requirements)?;
            }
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
        let resident = Arc::new(Resident {
            handle: handle as usize,
            temporary: Mutex::new(Some(temporary)),
            life: Mutex::new(Life {
                phase: Phase::Ready,
                instances: 0,
                active: 0,
            }),
            plan: expected.plan.clone(),
            init: unsafe { std::mem::transmute::<*mut c_void, StateEntry>(addresses[0]) },
            dispose: unsafe { std::mem::transmute::<*mut c_void, StateEntry>(addresses[1]) },
            process_resident,
            cobol_core: core,
            cobol_layout: layout,
            cobol_modules: modules,
        });
        let definitions = expected
            .descriptor
            .exports
            .iter()
            .zip(addresses.into_iter().skip(2))
            .map(|(contract, address)| c::Definition {
                contract: contract.clone(),
                entry: unsafe { std::mem::transmute::<*mut c_void, c::NativeEntry>(address) },
            })
            .collect::<Vec<_>>()
            .into();
        Ok(Self {
            resident,
            descriptor: expected.descriptor,
            payload,
            definitions,
        })
    }
    pub fn process_resident(&self) -> bool {
        self.resident.process_resident
    }
    pub fn artifact(&self) -> Result<Vec<u8>, Error> {
        Artifact::encode(&self.descriptor, &self.payload)
    }
    pub fn status(&self) -> Result<Status, Error> {
        let l = take(&self.resident.life)?;
        Ok(Status {
            phase: l.phase,
            instances: l.instances,
            active: l.active,
        })
    }
    pub fn registry(&self) -> Result<Registry<Provider>, Error> {
        let image = self.resident.clone();
        let definitions = self.definitions.clone();
        let exports = self
            .descriptor
            .exports
            .iter()
            .map(|e| LinkedExport {
                contract: e.clone(),
                entry: invoke as Entry<Provider>,
            })
            .collect();
        Registry::new(
            self.descriptor.clone(),
            self.payload.clone(),
            exports,
            move || {
                Ok(Provider {
                    native: c::Provider::registered(
                        image.create().map_err(|e| e.to_string())?,
                        definitions.clone(),
                    ),
                })
            },
        )
    }
    /// Drain first; no unload while an instance/call exists. Registry handles
    /// may survive close, but their factories/entries refuse new work.
    pub fn close(&self) -> Result<(), Error> {
        let mut l = take(&self.resident.life)?;
        match l.phase {
            Phase::Ready => l.phase = Phase::Draining,
            Phase::Draining => {}
            Phase::Closed => return Err(Error::Closed),
            Phase::Quarantined => return Err(Error::Unavailable),
        }
        if l.instances != 0 || l.active != 0 {
            return Err(Error::Busy);
        }
        // SAFETY: no native state/callback can remain; mutex excludes new leases.
        if unsafe { libc::dlclose(self.resident.handle as *mut c_void) } != 0 {
            l.phase = Phase::Quarantined;
            return Err(Error::Unavailable);
        }
        l.phase = Phase::Closed;
        take(&self.resident.temporary)?.take();
        Ok(())
    }
}
#[cfg(all(test, feature = "native-service-image-tests"))]
#[path = "image/tests.rs"]
mod tests;

#[cfg(all(test, feature = "native-service-managed-image-tests"))]
#[path = "image/managed_tests.rs"]
mod managed_tests;
