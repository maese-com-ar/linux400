//! Own reviewed borrowed COBOL images, explicit resident-runtime approval/scope.
//! No installed dispatch, implicit runtime loading, arbitrary bytes or host cast.
use super::super::*;
use crate::compiler::service::borrowed::cobol as build;
use crate::service::activation::binder::{cobol as language, imports, mixed};
pub fn validate_image(bytes: &[u8], manifest: &build::Manifest) -> Result<(), Error> {
    managed_elf::inspect_contract(
        bytes,
        &manifest.bytes()?,
        &manifest.symbols(),
        "cobol",
        &manifest.requirements,
    )
    .map(|_| ())
}
pub struct Approval {
    receipt: build::Receipt,
}
impl Approval {
    /// # Safety
    /// Trusted host reviews actual own IS INITIAL sources, generated ABI2
    /// shims/copybooks and compiler/linker output. Exact state/module/frame/host
    /// association, cooperative charging, no retained pointers/unwind/globals.
    /// The staging workspace/parents remain exclusively controlled. Neither a
    /// hash nor a client receipt proves this; no arbitrary catalog byte approval.
    pub unsafe fn reviewed_project_build(receipt: build::Receipt) -> Result<Self, Error> {
        receipt.validate()?;
        Ok(Self { receipt })
    }
}
pub struct Provider {
    state: State,
    layout: Arc<language::StateLayout>,
    definitions: Arc<[language::borrowed::Definition]>,
    imports: Arc<[language::borrowed::ImportDefinition]>,
}
impl Provider {
    pub fn state(&self) -> Result<l400_prtf::Values, Error> {
        self.layout.decode(self.state.record()?)
    }
    pub fn dispose(self) -> Result<(), Error> {
        self.state.dispose()
    }
}
fn invoke<G>(
    provider: &mut Provider,
    args: &mut Arguments<'_>,
    context: &mut imports::Context<'_, '_, G>,
) -> Result<Option<String>, String> {
    let image = provider.state.image.clone();
    let _active = image.enter(false).map_err(|e| e.to_string())?;
    let definition = provider
        .definitions
        .iter()
        .find(|d| d.contract == *args.export)
        .ok_or("Borrowed COBOL image full export association")?;
    if provider.state().is_err() {
        image.quarantine();
        return Err("Borrowed COBOL image state invalid before entry".into());
    }
    let core = image
        .cobol_core
        .as_ref()
        .ok_or("Borrowed COBOL image runtime scope absent")?;
    let _module = core.enter(&definition.module).map_err(|e| e.to_string())?;
    // SAFETY: exact live repr(C) State prefix, owned checked allocation and own
    // reviewed generated COBOL shim/ABI2 host. No cast to a Rust NativeState.
    let outcome = unsafe {
        language::borrowed::invoke_frame(
            (&mut provider.state as *mut State).cast(),
            definition,
            &provider.imports,
            args,
            context,
        )
    };
    if provider.state().is_err() {
        image.quarantine();
        return Err("Borrowed COBOL image state corrupt; quarantined, no reset/rollback".into());
    }
    outcome
}
pub struct Image {
    resident: Arc<Resident>,
    descriptor: Descriptor,
    profile: imports::Profile,
    recipe: Vec<u8>,
    artifact: Vec<u8>,
    layout: Arc<language::StateLayout>,
    definitions: Arc<[language::borrowed::Definition]>,
    imports: Arc<[language::borrowed::ImportDefinition]>,
}
impl Image {
    pub fn open(
        approval: &Approval,
        runtimes: &runtime::Approval,
        scope: &language::Runtime,
        bundle: &build::Bundle,
        workspace: &Path,
    ) -> Result<Self, Error> {
        approval.receipt.validate()?;
        let manifest = &approval.receipt.manifest;
        if &approval.receipt != bundle.receipt()
            || *manifest
                != build::Manifest::from_package(
                    bundle.package().bytes(),
                    manifest.requirements.clone(),
                )?
            || approval.receipt.image_sha256 != crate::spool::digest(bundle.image())
        {
            return Err(Error::Invalid(
                "Approved borrowed COBOL image/package differs",
            ));
        }
        runtimes.verify(&manifest.requirements)?;
        let core = scope.image_core()?;
        let (generation, ops) = core.image_identity();
        runtimes.verify_cobol_ops(ops)?;
        let plan = bundle.package().plan();
        let layout = Arc::new(plan.state()?);
        let modules = plan
            .bindings
            .exports
            .iter()
            .map(|e| e.module.clone())
            .collect::<Vec<_>>();
        let payload = bundle.registration_payload(&runtimes.digest()?, generation)?;
        let mut recipe = b"L400COBBORROWED1\nABI2\n".to_vec();
        recipe.extend(language::construction_payload(&layout, &modules, &payload)?);
        let source = Artifact::encode(
            &manifest.descriptor,
            &imports::bound_payload(&manifest.profile, &recipe)?,
        )?;
        let artifact = mixed::carrier_artifact(
            &manifest.descriptor,
            &manifest.profile,
            mixed::Language::Cobol,
            &source,
        )?;
        let declarations = plan
            .profile
            .imports
            .iter()
            .map(|i| {
                Ok(language::borrowed::ImportDefinition {
                    alias: i.alias.clone(),
                    frame: language::FrameLayout::new(i.export.clone())?,
                })
            })
            .collect::<Result<Vec<_>, Error>>()?;
        let info = managed_elf::inspect_contract(
            bundle.image(),
            &manifest.bytes()?,
            &manifest.symbols(),
            "cobol",
            &manifest.requirements,
        )?;
        let mapping::Mapping {
            handle,
            temporary,
            addresses,
        } = mapping::open(
            bundle.image(),
            workspace,
            &manifest.symbols(),
            &info,
            true,
            || runtimes.verify(&manifest.requirements),
        )?;
        let resident = Arc::new(Resident {
            handle,
            temporary: Mutex::new(Some(temporary)),
            life: Mutex::new(Life {
                phase: Phase::Ready,
                instances: 0,
                active: 0,
            }),
            plan: manifest.plan.clone(),
            // SAFETY: exact reviewed own init/dispose with checked ELF origin.
            init: unsafe { std::mem::transmute::<*mut c_void, StateEntry>(addresses[0]) },
            dispose: unsafe { std::mem::transmute::<*mut c_void, StateEntry>(addresses[1]) },
            process_resident: true,
            cobol_core: Some(core),
            cobol_layout: Some((*layout).clone()),
            cobol_modules: plan
                .bindings
                .exports
                .iter()
                .map(|e| (e.name.clone(), e.module.clone()))
                .collect(),
        });
        let definitions = manifest
            .descriptor
            .exports
            .iter()
            .zip(&plan.bindings.exports)
            .zip(addresses.into_iter().skip(2))
            .map(
                |((contract, spec), address)| language::borrowed::Definition {
                    contract: contract.clone(),
                    module: spec.module.clone(),
                    // SAFETY: distinct reviewed COBOL ABI2 host, three-argument wrapper,
                    // exact signature/origin checked. Never reinterprets C or ABI1 host.
                    entry: unsafe {
                        std::mem::transmute::<*mut c_void, language::borrowed::NativeEntry>(address)
                    },
                },
            )
            .collect::<Vec<_>>()
            .into();
        Ok(Self {
            resident,
            descriptor: manifest.descriptor.clone(),
            profile: manifest.profile.clone(),
            recipe,
            artifact,
            layout,
            definitions,
            imports: declarations.into(),
        })
    }
    pub fn registry(&self) -> Result<Registry<mixed::State>, Error> {
        let image = self.resident.clone();
        let layout = self.layout.clone();
        let definitions = self.definitions.clone();
        let declarations = self.imports.clone();
        let source = imports::registry(
            self.descriptor.clone(),
            self.profile.clone(),
            self.recipe.clone(),
            self.descriptor
                .exports
                .iter()
                .map(|e| imports::LinkedExport {
                    contract: e.clone(),
                    entry: invoke::<Provider>,
                })
                .collect(),
            move || {
                Ok(Provider {
                    state: image.create().map_err(|e| e.to_string())?,
                    layout: layout.clone(),
                    definitions: definitions.clone(),
                    imports: declarations.clone(),
                })
            },
        )?;
        let registry = mixed::compose(source, mixed::Language::Cobol, invoke::<mixed::State>)?;
        if registry.artifact()? != self.artifact {
            return Err(Error::Invalid(
                "Borrowed COBOL carrier changed after mapping",
            ));
        }
        Ok(registry)
    }
    pub fn artifact(&self) -> Result<Vec<u8>, Error> {
        Ok(self.artifact.clone())
    }
    pub fn status(&self) -> Result<Status, Error> {
        let life = take(&self.resident.life)?;
        Ok(Status {
            phase: life.phase,
            instances: life.instances,
            active: life.active,
        })
    }
    pub fn process_resident(&self) -> bool {
        self.resident.process_resident
    }
    /// Logical close only. Managed code is NODELETE/process-resident until exit.
    pub fn close(&self) -> Result<(), Error> {
        self.resident.close()
    }
}
#[cfg(all(
    test,
    any(
        feature = "native-service-borrowed-cobol-image-tests",
        feature = "native-service-resource-cobol-image-tests"
    )
))]
mod tests;
