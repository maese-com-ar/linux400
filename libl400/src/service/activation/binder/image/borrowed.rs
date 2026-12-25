//! Own reviewed C ABI2 images in the mixed graph. No installed entry/discovery.
use super::*;
use crate::compiler::service::borrowed as build;
use crate::service::activation::binder::{imports, mixed};
pub mod cobol;
pub mod native;

pub fn validate_image(bytes: &[u8], manifest: &build::Manifest) -> Result<(), Error> {
    elf::inspect_contract(bytes, &manifest.bytes()?, &manifest.symbols()).map(|_| ())
}
/// Not deserializable; integrity receipts never confer native code trust.
pub struct Approval {
    receipt: build::Receipt,
}
impl Approval {
    /// # Safety
    /// Same provenance, reviewed own C ABI/layout/span/no-unwind and exclusively
    /// controlled staging requirements as the parent image::Approval. Caller
    /// reviews actual compiler/linker output, not just hashes or client receipts.
    /// ABI2 producers charge work/scopes, never retain host/context pointers and
    /// use only the declared synchronous imports. No arbitrary binary approval.
    pub unsafe fn reviewed_project_build(receipt: build::Receipt) -> Result<Self, Error> {
        receipt.validate()?;
        Ok(Self { receipt })
    }
}
pub struct Provider {
    native: c::borrowed::Provider<State>,
}
impl Provider {
    /// Only after graph/job retirement. Drop does not invoke foreign disposal;
    /// omitted or failed disposal preserves existing quarantine/no-replay rules.
    pub fn dispose(self) -> Result<(), Error> {
        self.native.into_inner().dispose()
    }
}
fn invoke<G>(
    provider: &mut Provider,
    args: &mut Arguments<'_>,
    context: &mut imports::Context<'_, '_, G>,
) -> Result<Option<String>, String> {
    let image = provider.native.state_ref().image.clone();
    let _lease = image.enter(false).map_err(|e| e.to_string())?;
    c::borrowed::invoke_with(&mut provider.native, args, context)
}
pub struct Image {
    resident: Arc<Resident>,
    descriptor: Descriptor,
    profile: imports::Profile,
    payload: Vec<u8>,
    artifact: Vec<u8>,
    definitions: Arc<[c::borrowed::Definition]>,
}
impl Image {
    pub fn open(
        approval: &Approval,
        bundle: &build::Bundle,
        workspace: &Path,
    ) -> Result<Self, Error> {
        approval.receipt.validate()?;
        if &approval.receipt != bundle.receipt()
            || approval.receipt.manifest != build::Manifest::from_package(bundle.package().bytes())?
            || approval.receipt.image_sha256 != crate::spool::digest(bundle.image())
        {
            return Err(Error::Invalid("Approved borrowed image/package differs"));
        }
        let manifest = &approval.receipt.manifest;
        let info = elf::inspect_contract(bundle.image(), &manifest.bytes()?, &manifest.symbols())?;
        let payload = bundle.registration_payload()?;
        let mut recipe = b"L400CBORROWED1\nABI2\n".to_vec();
        recipe.extend(&payload);
        let source = Artifact::encode(
            &manifest.descriptor,
            &imports::bound_payload(&manifest.profile, &recipe)?,
        )?;
        let artifact = mixed::carrier_artifact(
            &manifest.descriptor,
            &manifest.profile,
            mixed::Language::C,
            &source,
        )?;
        // Same mapper, symbol-origin checks, allocation, state init/dispose,
        // drain/quarantine and explicit unload as the existing C image profile.
        let mapping::Mapping {
            handle,
            temporary,
            addresses,
        } = mapping::open(
            bundle.image(),
            workspace,
            &manifest.symbols(),
            &info,
            false,
            || Ok(()),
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
            // SAFETY: exact reviewed own state callbacks and ELF origin checked.
            init: unsafe { std::mem::transmute::<*mut c_void, StateEntry>(addresses[0]) },
            dispose: unsafe { std::mem::transmute::<*mut c_void, StateEntry>(addresses[1]) },
            process_resident: false,
            cobol_core: None,
            cobol_layout: None,
            cobol_modules: vec![],
        });
        let definitions = manifest
            .descriptor
            .exports
            .iter()
            .zip(addresses.into_iter().skip(2))
            .map(|(contract, address)| c::borrowed::Definition {
                contract: contract.clone(),
                // SAFETY: compiled ABI2 wrapper takes the distinct three arguments;
                // no ABI1 reinterpretation; approved own image passed admission.
                entry: unsafe {
                    std::mem::transmute::<*mut c_void, c::borrowed::NativeEntry>(address)
                },
            })
            .collect::<Vec<_>>()
            .into();
        Ok(Self {
            resident,
            descriptor: manifest.descriptor.clone(),
            profile: manifest.profile.clone(),
            payload,
            artifact,
            definitions,
        })
    }
    pub fn registry(&self) -> Result<Registry<mixed::State>, Error> {
        let image = self.resident.clone();
        let definitions = self.definitions.to_vec();
        let declarations = self
            .profile
            .imports
            .iter()
            .map(|i| c::borrowed::ImportDefinition {
                alias: i.alias.clone(),
                contract: i.export.clone(),
            })
            .collect();
        // SAFETY: open admits only reviewed own C ABI2 wrappers; repr(C) State
        // prefix matches generated state_ref. Native allocation has exact plan.
        let source = unsafe {
            c::borrowed::registry(
                self.descriptor.clone(),
                self.profile.clone(),
                self.payload.clone(),
                definitions,
                declarations,
                move || image.create().map_err(|e| e.to_string()),
            )
        }?;
        let artifact = source.artifact()?;
        let (_, payload) = imports::split_payload(&source.payload)?;
        let payload = payload.to_vec();
        let factory = source.factory;
        let wrapped = imports::registry(
            self.descriptor.clone(),
            self.profile.clone(),
            payload,
            self.descriptor
                .exports
                .iter()
                .map(|e| imports::LinkedExport {
                    contract: e.clone(),
                    entry: invoke::<Provider>,
                })
                .collect(),
            move || Ok(Provider { native: factory()? }),
        )?;
        if wrapped.artifact()? != artifact {
            return Err(Error::Invalid("Borrowed image registration association"));
        }
        let registry = mixed::compose(wrapped, mixed::Language::C, invoke::<mixed::State>)?;
        if registry.artifact()? != self.artifact {
            return Err(Error::Invalid(
                "Borrowed image carrier changed after mapping",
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
    pub fn close(&self) -> Result<(), Error> {
        self.resident.close()
    }
}
#[cfg(all(test, feature = "native-service-borrowed-image-tests"))]
mod tests;
