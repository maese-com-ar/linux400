//! Own RPG object/image via explicit C ABI3 spans; Rust state stays in its image.
//! No installed dispatch, runtime loading/search, native trust from receipt alone.
use super::*;
use crate::compiler::service::resources::rpg::{Config as RpgConfig, image as producer};
pub fn validate_image(bytes: &[u8], m: &producer::Manifest) -> Result<(), Error> {
    managed_elf::inspect_contract(bytes, &m.bytes()?, &m.symbols(), "rpg", &m.runtime).map(|_| ())
}
pub struct Approval {
    receipt: producer::Receipt,
}
impl Approval {
    /// # Safety
    /// Trusted host reviewed exact own RPG source, frontend emission, object,
    /// bridge and compiler output. ABI3 spans/opaque state and runtime closure
    /// are compatible, budgets cooperative, no retained pointers or cross-image
    /// Rust values. All staging ancestors exclusively controlled; no sandbox.
    pub unsafe fn reviewed_project_build(receipt: producer::Receipt) -> Result<Self, Error> {
        receipt.validate()?;
        Ok(Self { receipt })
    }
}
pub struct Image {
    resident: Arc<Resident>,
    manifest: producer::Manifest,
    payload: Vec<u8>,
    definitions: Arc<[c::resources::Definition]>,
}
impl Image {
    /// Exact reviewed metadata without mapping, state construction or invocation.
    /// The opaque reviews carry provenance; hashes only check the fixed inputs.
    pub(in crate::service::activation::binder) fn reviewed_artifact(
        approval: &Approval,
        runtimes: &runtime::Approval,
        bundle: &producer::Bundle,
        expected: &RpgConfig,
    ) -> Result<Vec<u8>, Error> {
        approval.receipt.validate()?;
        bundle.package().validate_against(expected)?;
        let m = &approval.receipt.manifest;
        if &approval.receipt != bundle.receipt()
            || *m != producer::Manifest::from_package(bundle.package().bytes(), m.runtime.clone())?
            || approval.receipt.image_sha256 != crate::spool::digest(bundle.image())
        {
            return Err(Error::Invalid(
                "Approved RPG resources image/package differs",
            ));
        }
        runtimes.verify(&m.runtime)?;
        validate_image(bundle.image(), m)?;
        let payload = bundle.registration_payload(&runtimes.digest()?)?;
        let source = registration::<()>(
            &m.config.descriptor,
            &m.config.profile,
            &m.config.requirements,
            &payload,
            None,
        )?
        .artifact()?;
        res::mixed::carrier_artifact(&source, res::mixed::Language::Rpg)
    }
    pub fn open(
        approval: &Approval,
        runtimes: &runtime::Approval,
        bundle: &producer::Bundle,
        expected: &RpgConfig,
        workspace: &Path,
    ) -> Result<Self, Error> {
        approval.receipt.validate()?;
        bundle.package().validate_against(expected)?;
        let m = &approval.receipt.manifest;
        if &approval.receipt != bundle.receipt()
            || *m != producer::Manifest::from_package(bundle.package().bytes(), m.runtime.clone())?
            || approval.receipt.image_sha256 != crate::spool::digest(bundle.image())
        {
            return Err(Error::Invalid(
                "Approved RPG resources image/package differs",
            ));
        }
        runtimes.verify(&m.runtime)?;
        let payload = bundle.registration_payload(&runtimes.digest()?)?;
        registration::<()>(
            &m.config.descriptor,
            &m.config.profile,
            &m.config.requirements,
            &payload,
            None,
        )?
        .artifact()?;
        let info = managed_elf::inspect_contract(
            bundle.image(),
            &m.bytes()?,
            &m.symbols(),
            "rpg",
            &m.runtime,
        )?;
        let mapping::Mapping {
            handle,
            temporary,
            addresses,
        } = mapping::open(bundle.image(), workspace, &m.symbols(), &info, true, || {
            runtimes.verify(&m.runtime)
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
            // SAFETY: exact own reviewed callbacks and symbol origins checked.
            init: unsafe { std::mem::transmute::<*mut c_void, StateEntry>(addresses[0]) },
            dispose: unsafe { std::mem::transmute::<*mut c_void, StateEntry>(addresses[1]) },
            process_resident: true,
            cobol_core: None,
            cobol_layout: None,
            cobol_modules: vec![],
        });
        let definitions = m
            .config
            .descriptor
            .exports
            .iter()
            .zip(addresses.into_iter().skip(2))
            .map(|(contract, address)| c::resources::Definition {
                contract: contract.clone(),
                // SAFETY: explicit C ABI3 bridge; never an ABI2 or Rust-function cast.
                entry: unsafe {
                    std::mem::transmute::<*mut c_void, c::resources::NativeEntry>(address)
                },
            })
            .collect::<Vec<_>>()
            .into();
        Ok(Self {
            resident,
            manifest: m.clone(),
            payload,
            definitions,
        })
    }
    pub fn registry<H: 'static>(&self) -> Result<Registry<Provider<H>>, Error> {
        registration(
            &self.manifest.config.descriptor,
            &self.manifest.config.profile,
            &self.manifest.config.requirements,
            &self.payload,
            Some((self.resident.clone(), self.definitions.clone())),
        )
    }
    /// Live reviewed image only: hashes/Config cannot manufacture this registry.
    pub fn mixed_registry(&self) -> Result<Registry<res::mixed::State>, Error> {
        res::mixed::compose(
            self.registry::<()>()?,
            res::mixed::Language::Rpg,
            super::invoke_with::<(), res::mixed::State>,
            Provider::dispose,
        )
    }
    pub fn artifact(&self) -> Result<Vec<u8>, Error> {
        registration::<()>(
            &self.manifest.config.descriptor,
            &self.manifest.config.profile,
            &self.manifest.config.requirements,
            &self.payload,
            None,
        )?
        .artifact()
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
    /// Logical close; NODELETE retains managed Rust code until normal process exit.
    pub fn close(&self) -> Result<(), Error> {
        self.resident.close()
    }
}
#[cfg(all(test, feature = "native-service-resource-rpg-image-tests"))]
pub(in crate::service::activation::binder) mod tests;
