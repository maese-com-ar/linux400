//! Own reviewed IS INITIAL COBOL ABI3 images; finite resource graph only.
use super::*;
use crate::compiler::service::resources::cobol as build;
use crate::service::activation::binder::cobol as language;
use language::borrowed::{Definition, ImportDefinition};
pub fn validate_image(bytes: &[u8], m: &build::Manifest) -> Result<(), Error> {
    managed_elf::inspect_contract(bytes, &m.bytes()?, &m.symbols(), "cobol", &m.requirements)
        .map(|_| ())
}
pub struct Approval {
    receipt: build::Receipt,
}
impl Approval {
    /// # Safety
    /// Exact own reviewed IS INITIAL source, generated COBOL ABI3 copybooks/shims,
    /// compiler/linker output, state/modules and cooperative imports. No retained
    /// pointers, other-thread calls or untracked libcob lifecycle. All staging
    /// ancestors exclusively controlled. Hashes/receipts alone confer no trust.
    pub unsafe fn reviewed_project_build(receipt: build::Receipt) -> Result<Self, Error> {
        receipt.validate()?;
        Ok(Self { receipt })
    }
}
struct Native {
    state: State,
    layout: Arc<language::StateLayout>,
    definitions: Arc<[Definition<3>]>,
    imports: Arc<[ImportDefinition]>,
}
enum Carrier<H> {
    Native(Native),
    Host(H),
}
pub struct Provider<H> {
    carrier: Carrier<H>,
}
impl<H> Provider<H> {
    pub fn host(state: H) -> Self {
        Self {
            carrier: Carrier::Host(state),
        }
    }
    pub fn host_mut(&mut self) -> Result<&mut H, String> {
        match &mut self.carrier {
            Carrier::Host(h) => Ok(h),
            _ => Err("COBOL native state is not Rust host state".into()),
        }
    }
    pub fn dispose(self) -> Result<(), Error> {
        match self.carrier {
            Carrier::Host(_) => Ok(()),
            Carrier::Native(n) => n.state.dispose(),
        }
    }
}
fn invoke<H>(
    p: &mut Provider<H>,
    args: &mut Arguments<'_>,
    context: &mut res::Context<'_, '_, Provider<H>>,
) -> Result<Option<String>, String> {
    invoke_with(p, args, context)
}
pub(in crate::service::activation::binder) fn invoke_with<H, G>(
    p: &mut Provider<H>,
    args: &mut Arguments<'_>,
    context: &mut res::Context<'_, '_, G>,
) -> Result<Option<String>, String> {
    let Carrier::Native(n) = &mut p.carrier else {
        return Err("Host is not COBOL entry".into());
    };
    let image = n.state.image.clone();
    let _entry = image.enter(false).map_err(|e| e.to_string())?;
    let def = n
        .definitions
        .iter()
        .find(|d| d.contract == *args.export)
        .ok_or("Full COBOL ABI3 definition required")?;
    let valid = |n: &Native| {
        n.state
            .record()
            .and_then(|b| n.layout.decode(b))
            .map(|_| ())
    };
    if let Err(e) = valid(n) {
        image.quarantine();
        context.inner.reject();
        return Err(e.to_string());
    }
    let core = image.cobol_core.as_ref().ok_or("COBOL runtime absent")?;
    let _module = core.enter(&def.module).map_err(|e| e.to_string())?;
    // SAFETY: repr(C) State prefix and typed Host<3>, own reviewed exact shim.
    // The existing GraphContext retains the same Scope/SQL/DSPF resource access.
    let result = unsafe {
        language::borrowed::invoke_frame_version::<G, 3>(
            (&mut n.state as *mut State).cast(),
            def,
            &n.imports,
            args,
            &mut context.inner,
        )
    };
    if let Err(e) = valid(n) {
        image.quarantine();
        context.inner.reject();
        return Err(e.to_string());
    }
    result
}
pub struct Image {
    resident: Arc<Resident>,
    manifest: build::Manifest,
    payload: Vec<u8>,
    layout: Arc<language::StateLayout>,
    definitions: Arc<[Definition<3>]>,
    imports: Arc<[ImportDefinition]>,
}
impl Image {
    /// Metadata for this exact live runtime generation, without mapping or calls.
    pub(in crate::service::activation::binder) fn reviewed_artifact(
        approval: &Approval,
        runtimes: &runtime::Approval,
        scope: &language::Runtime,
        bundle: &build::Bundle,
        expected: &build::Config,
    ) -> Result<Vec<u8>, Error> {
        approval.receipt.validate()?;
        bundle.package().validate_against(expected)?;
        let m = &approval.receipt.manifest;
        if &approval.receipt != bundle.receipt()
            || *m
                != build::Manifest::from_package(bundle.package().bytes(), m.requirements.clone())?
            || approval.receipt.image_sha256 != crate::spool::digest(bundle.image())
        {
            return Err(Error::Invalid(
                "Approved COBOL resource package/image differs",
            ));
        }
        runtimes.verify(&m.requirements)?;
        let core = scope.image_core()?;
        let (generation, ops) = core.image_identity();
        runtimes.verify_cobol_ops(ops)?;
        validate_image(bundle.image(), m)?;
        let payload = bundle.registration_payload(&runtimes.digest()?, generation)?;
        let source = registration::<()>(&m.config, &payload, None)?.artifact()?;
        res::mixed::carrier_artifact(&source, res::mixed::Language::Cobol)
    }
    pub fn open(
        approval: &Approval,
        runtimes: &runtime::Approval,
        scope: &language::Runtime,
        bundle: &build::Bundle,
        expected: &build::Config,
        workspace: &Path,
    ) -> Result<Self, Error> {
        Self::open_core(
            approval,
            runtimes,
            scope.image_core()?,
            bundle,
            expected,
            workspace,
        )
    }
    pub(in crate::service::activation::binder) fn open_core(
        approval: &Approval,
        runtimes: &runtime::Approval,
        core: Arc<language::runtime::Core>,
        bundle: &build::Bundle,
        expected: &build::Config,
        workspace: &Path,
    ) -> Result<Self, Error> {
        core.image_ready()?;
        approval.receipt.validate()?;
        bundle.package().validate_against(expected)?;
        let m = &approval.receipt.manifest;
        if &approval.receipt != bundle.receipt()
            || *m
                != build::Manifest::from_package(bundle.package().bytes(), m.requirements.clone())?
            || approval.receipt.image_sha256 != crate::spool::digest(bundle.image())
        {
            return Err(Error::Invalid(
                "Approved COBOL resource package/image differs",
            ));
        }
        runtimes.verify(&m.requirements)?;
        let (generation, ops) = core.image_identity();
        runtimes.verify_cobol_ops(ops)?;
        let layout = Arc::new(m.config.state()?);
        let payload = bundle.registration_payload(&runtimes.digest()?, generation)?;
        let declarations = m
            .config
            .profile
            .imports
            .iter()
            .map(|i| {
                Ok(ImportDefinition {
                    alias: i.alias.clone(),
                    frame: language::FrameLayout::new(i.export.clone())?,
                })
            })
            .collect::<Result<Vec<_>, Error>>()?;
        registration::<()>(&m.config, &payload, None)?.artifact()?;
        let info = managed_elf::inspect_contract(
            bundle.image(),
            &m.bytes()?,
            &m.symbols(),
            "cobol",
            &m.requirements,
        )?;
        let mapping::Mapping {
            handle,
            temporary,
            addresses,
        } = mapping::open(bundle.image(), workspace, &m.symbols(), &info, true, || {
            runtimes.verify(&m.requirements)
        })?;
        let resident = Arc::new(Resident {
            handle,
            temporary: Mutex::new(Some(temporary)),
            life: Mutex::new(Life {
                phase: Phase::Ready,
                instances: 0,
                active: 0,
            }),
            plan: m.plan.clone(),
            // SAFETY: exact own callbacks and origins checked above.
            init: unsafe { std::mem::transmute::<*mut c_void, StateEntry>(addresses[0]) },
            dispose: unsafe { std::mem::transmute::<*mut c_void, StateEntry>(addresses[1]) },
            process_resident: true,
            cobol_core: Some(core),
            cobol_layout: Some((*layout).clone()),
            cobol_modules: m
                .config
                .bindings
                .exports
                .iter()
                .map(|e| (e.name.clone(), e.module.clone()))
                .collect(),
        });
        let definitions = m
            .config
            .descriptor
            .exports
            .iter()
            .zip(&m.config.bindings.exports)
            .zip(addresses.into_iter().skip(2))
            .map(|((contract, spec), a)| Definition::<3> {
                contract: contract.clone(),
                module: spec.module.clone(),
                // SAFETY: explicit COBOL Host<3> and exact own entry; not C/ABI2 casts.
                entry: unsafe {
                    std::mem::transmute::<
                        *mut c_void,
                        unsafe extern "C" fn(
                            *mut c_void,
                            *const c::Call,
                            *const language::borrowed::VersionedHost<3>,
                        ) -> u32,
                    >(a)
                },
            })
            .collect::<Vec<_>>()
            .into();
        Ok(Self {
            resident,
            manifest: m.clone(),
            payload,
            layout,
            definitions,
            imports: declarations.into(),
        })
    }
    pub fn registry<H: 'static>(&self) -> Result<Registry<Provider<H>>, Error> {
        registration(
            &self.manifest.config,
            &self.payload,
            Some((
                self.resident.clone(),
                self.layout.clone(),
                self.definitions.clone(),
                self.imports.clone(),
            )),
        )
    }
    /// Live reviewed image only: hashes/Config cannot manufacture this registry.
    pub fn mixed_registry(&self) -> Result<Registry<res::mixed::State>, Error> {
        res::mixed::compose(
            self.registry::<()>()?,
            res::mixed::Language::Cobol,
            invoke_with::<(), res::mixed::State>,
            Provider::dispose,
        )
    }
    pub fn artifact(&self) -> Result<Vec<u8>, Error> {
        registration::<()>(&self.manifest.config, &self.payload, None)?.artifact()
    }
    pub fn status(&self) -> Result<Status, Error> {
        let l = take(&self.resident.life)?;
        Ok(Status {
            phase: l.phase,
            instances: l.instances,
            active: l.active,
        })
    }
    pub fn process_resident(&self) -> bool {
        self.resident.process_resident
    }
    /// Logical close only; libcob-managed code remains NODELETE until process exit.
    pub fn close(&self) -> Result<(), Error> {
        self.resident.close()
    }
}
type Factory = (
    Arc<Resident>,
    Arc<language::StateLayout>,
    Arc<[Definition<3>]>,
    Arc<[ImportDefinition]>,
);
fn registration<H: 'static>(
    config: &build::Config,
    payload: &[u8],
    native: Option<Factory>,
) -> Result<Registry<Provider<H>>, Error> {
    config.state()?;
    res::registry(
        config.descriptor.clone(),
        config.profile.clone(),
        config.requirements.clone(),
        payload.into(),
        config
            .descriptor
            .exports
            .iter()
            .map(|e| res::LinkedExport {
                contract: e.clone(),
                entry: invoke::<H>,
            })
            .collect(),
        move || {
            let (resident, layout, definitions, imports) = native
                .as_ref()
                .ok_or("Metadata-only COBOL registration has no native factory")?;
            Ok(Provider {
                carrier: Carrier::Native(Native {
                    state: resident.create().map_err(|e| e.to_string())?,
                    layout: layout.clone(),
                    definitions: definitions.clone(),
                    imports: imports.clone(),
                }),
            })
        },
    )
}
#[cfg(all(test, feature = "native-service-resource-cobol-image-tests"))]
pub(in crate::service::activation::binder) mod tests;
