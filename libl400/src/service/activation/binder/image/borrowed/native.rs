//! Own reviewed managed RPG/Rust image; Rust values remain entirely inside its image.
use super::super::*;
use crate::compiler::service::borrowed::native as build;
use crate::service::activation::binder::{imports, mixed};
pub fn validate_image(bytes: &[u8], m: &build::Manifest) -> Result<(), Error> {
    managed_elf::inspect_contract(
        bytes,
        &m.bytes()?,
        &m.symbols(),
        m.producer.language(),
        &m.requirements,
    )
    .map(|_| ())
}
pub struct Approval {
    receipt: build::Receipt,
}
impl Approval {
    /// # Safety
    /// Trusted host reviews exact own procedure-only sources, generated native
    /// module/bridge and compiler/linker output. Source/frame/passing/lifecycle
    /// association is exact, work is cooperatively charged, pointers/context are
    /// not retained, no hidden shared state or arbitrary code. Staging parents
    /// are exclusively controlled. Hash/metadata alone never grants this trust.
    pub unsafe fn reviewed_project_build(receipt: build::Receipt) -> Result<Self, Error> {
        receipt.validate()?;
        Ok(Self { receipt })
    }
}
pub struct Provider {
    native: c::borrowed::Provider<State>,
    usable: bool,
}
impl Provider {
    pub fn dispose(self) -> Result<(), Error> {
        self.native.into_inner().dispose()
    }
}
fn invoke<G>(
    provider: &mut Provider,
    args: &mut Arguments<'_>,
    ctx: &mut imports::Context<'_, '_, G>,
) -> Result<Option<String>, String> {
    if !provider.usable {
        ctx.reject();
        return Err("Native borrowed instance unusable; explicit retirement required".into());
    }
    let image = provider.native.state_ref().image.clone();
    let _active = image.enter(false).map_err(|e| e.to_string())?;
    if provider.native.state_ref().record().is_err() {
        image.quarantine();
        ctx.reject();
        return Err("Native borrowed state prefix changed".into());
    }
    let mut status = None;
    let result = c::borrowed::invoke_observed(&mut provider.native, args, ctx, &mut status);
    if status == Some(c::Status::Internal as u32) {
        provider.usable = false;
        ctx.reject();
        return Err("Native borrowed internal/unwind failure; retire state, no rollback".into());
    }
    if status == Some(9) {
        ctx.reject();
    }
    if provider.native.state_ref().record().is_err() {
        image.quarantine();
        ctx.reject();
        return Err("Native borrowed state prefix changed after entry".into());
    }
    result
}
pub struct Image {
    resident: Arc<Resident>,
    descriptor: Descriptor,
    profile: imports::Profile,
    recipe: Vec<u8>,
    language: mixed::Language,
    artifact: Vec<u8>,
    definitions: Arc<[c::borrowed::Definition]>,
}
impl Image {
    pub fn open(
        approval: &Approval,
        runtimes: &runtime::Approval,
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
                "Approved native borrowed image/package differs",
            ));
        }
        runtimes.verify(&manifest.requirements)?;
        let payload = bundle.registration_payload(&runtimes.digest()?)?;
        let (exports, imports) = bundle
            .package()
            .tables()
            .signatures(bundle.package().plan())?;
        let (marker, language) = match manifest.producer {
            build::Producer::Rpg => ("L400RPGBORROWED1", mixed::Language::Rpg),
            build::Producer::Rust => ("L400RUSTBORROWED1", mixed::Language::Rust),
        };
        let mut recipe = format!("{marker}\n{exports:?}\n{imports:?}\n").into_bytes();
        recipe.extend(payload);
        let source = Artifact::encode(
            &manifest.descriptor,
            &imports::bound_payload(&manifest.profile, &recipe)?,
        )?;
        let artifact =
            mixed::carrier_artifact(&manifest.descriptor, &manifest.profile, language, &source)?;
        let info = managed_elf::inspect_contract(
            bundle.image(),
            &manifest.bytes()?,
            &manifest.symbols(),
            manifest.producer.language(),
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
            // SAFETY: exact reviewed own state callbacks and checked ELF origin.
            init: unsafe { std::mem::transmute::<*mut c_void, StateEntry>(addresses[0]) },
            dispose: unsafe { std::mem::transmute::<*mut c_void, StateEntry>(addresses[1]) },
            process_resident: true,
            cobol_core: None,
            cobol_layout: None,
            cobol_modules: vec![],
        });
        let definitions = manifest
            .descriptor
            .exports
            .iter()
            .zip(addresses.into_iter().skip(2))
            .map(|(e, p)| c::borrowed::Definition {
                contract: e.clone(),
                // SAFETY: exact approved C ABI2 export, three arguments, own origin.
                entry: unsafe { std::mem::transmute::<*mut c_void, c::borrowed::NativeEntry>(p) },
            })
            .collect::<Vec<_>>()
            .into();
        Ok(Self {
            resident,
            descriptor: manifest.descriptor.clone(),
            profile: manifest.profile.clone(),
            recipe,
            language,
            artifact,
            definitions,
        })
    }
    pub fn registry(&self) -> Result<Registry<mixed::State>, Error> {
        let image = self.resident.clone();
        let defs = self.definitions.to_vec();
        let declarations = self
            .profile
            .imports
            .iter()
            .map(|i| c::borrowed::ImportDefinition {
                alias: i.alias.clone(),
                contract: i.export.clone(),
            })
            .collect();
        // SAFETY: admitted own C ABI2 wrappers, repr(C) State prefix and opaque
        // image-owned Slot, not a host Rust object or cross-image Rust allocator.
        let native = unsafe {
            c::borrowed::registry(
                self.descriptor.clone(),
                self.profile.clone(),
                self.recipe.clone(),
                defs,
                declarations,
                move || image.create().map_err(|e| e.to_string()),
            )
        }?;
        let factory = native.factory;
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
                    native: factory()?,
                    usable: true,
                })
            },
        )?;
        let registry = mixed::compose(source, self.language, invoke::<mixed::State>)?;
        if registry.artifact()? != self.artifact {
            return Err(Error::Invalid(
                "Native borrowed carrier changed after mapping",
            ));
        }
        Ok(registry)
    }
    pub fn artifact(&self) -> Result<Vec<u8>, Error> {
        Ok(self.artifact.clone())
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
    /// Logical close only, NODELETE keeps managed code until process exit.
    pub fn close(&self) -> Result<(), Error> {
        self.resident.close()
    }
}
#[cfg(all(
    test,
    any(
        feature = "native-service-borrowed-rpg-image-tests",
        feature = "native-service-resource-rpg-image-tests"
    )
))]
mod tests;
