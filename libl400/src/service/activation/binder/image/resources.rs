//! Explicit own ABI3 image loading in process; no installed Session/Worker/CALL,
//! catalog discovery, history, recovery or arbitrary native trust from hashes.
use super::*;
use crate::compiler::service::resources::{Config, native_image as build};
use crate::service::activation::binder::imports::resources as res;
pub fn validate_image(bytes: &[u8], manifest: &build::Manifest) -> Result<(), Error> {
    elf::inspect_contract(bytes, &manifest.bytes()?, &manifest.symbols()).map(|_| ())
}
/// Verified compatibility/integrity plan only, deliberately no native addresses,
/// approval token or execution API. A receipt/hash does not establish provenance.
pub struct Admission {
    receipt: build::Receipt,
}
impl Admission {
    pub fn check(
        bundle: &build::Bundle,
        expected: &Config,
        pinned: &build::Receipt,
    ) -> Result<Self, Error> {
        expected.validate()?;
        pinned.validate()?;
        bundle.validate_against(expected)?;
        if pinned != bundle.receipt()
            || pinned.manifest != build::Manifest::from_package(bundle.package().bytes())?
            || pinned.image_sha256 != crate::spool::digest(bundle.image())
        {
            return Err(Error::Invalid(
                "Resource image differs from pinned build/config",
            ));
        }
        validate_image(bundle.image(), &pinned.manifest)?;
        Ok(Self {
            receipt: pinned.clone(),
        })
    }
    pub fn receipt(&self) -> &build::Receipt {
        &self.receipt
    }
    pub fn report(&self) -> serde_json::Value {
        serde_json::json!({"native_abi":3,"compatible":true,"receipt":self.receipt,"required_symbols":self.receipt.manifest.symbols(),"native_execution_approved":false,"resources_resolved":false,"image_loaded":false,"callbacks_executed":false,"runtime_activated":false})
    }
}
/// Explicit native provenance assertion, not deserializable from catalog data.
pub struct Approval {
    receipt: build::Receipt,
}
impl Approval {
    /// # Safety
    /// Trusted caller reviewed the exact own source, generated shim, compiler/
    /// linker output and exclusive staging ancestry, not only the receipt hash.
    /// Native entries obey ABI3, state layout, bounded valid spans, cooperative
    /// budgets, no retained host pointers, reentry or unwind. Not a C sandbox.
    pub unsafe fn reviewed_project_build(receipt: build::Receipt) -> Result<Self, Error> {
        receipt.validate()?;
        Ok(Self { receipt })
    }
}
enum Carrier<H> {
    Native(c::resources::Provider<State>),
    Host(H),
}
/// A graph may combine one reviewed native image with own Rust resource nodes;
/// host state never becomes a native state buffer or changes the image's E2 key.
pub struct Provider<H> {
    carrier: Carrier<H>,
    usable: bool,
}
impl<H> Provider<H> {
    pub fn host(state: H) -> Self {
        Self {
            carrier: Carrier::Host(state),
            usable: true,
        }
    }
    pub fn host_mut(&mut self) -> Result<&mut H, String> {
        match &mut self.carrier {
            Carrier::Host(s) => Ok(s),
            Carrier::Native(_) => Err("Native image is not host Rust state".into()),
        }
    }
    /// Only after Binder.close/reclaim; Drop never calls foreign code. Omitted or
    /// failed native disposal uses existing quarantine/no-replay behavior.
    pub fn dispose(self) -> Result<(), Error> {
        if let Carrier::Native(p) = self.carrier {
            p.state_ref().record()?;
            p.into_inner().dispose()?;
        }
        Ok(())
    }
}
fn invoke<H>(
    provider: &mut Provider<H>,
    args: &mut Arguments<'_>,
    context: &mut res::Context<'_, '_, Provider<H>>,
) -> Result<Option<String>, String> {
    invoke_with(provider, args, context)
}
pub(in crate::service::activation::binder) fn invoke_with<H, G>(
    provider: &mut Provider<H>,
    args: &mut Arguments<'_>,
    context: &mut res::Context<'_, '_, G>,
) -> Result<Option<String>, String> {
    if !provider.usable {
        context.inner.reject();
        return Err("Native resource instance unusable; retire explicitly".into());
    }
    let Carrier::Native(p) = &mut provider.carrier else {
        return Err("Host state is not an image entry".into());
    };
    let image = p.state_ref().image.clone();
    let _lease = image.enter(false).map_err(|e| e.to_string())?;
    if let Err(e) = p.state_ref().record() {
        image.quarantine();
        context.inner.reject();
        return Err(e.to_string());
    }
    let mut status = None;
    let result = c::resources::invoke_observed(p, args, context, &mut status);
    if let Err(e) = p.state_ref().record() {
        image.quarantine();
        context.inner.reject();
        return Err(e.to_string());
    }
    if status == Some(c::Status::Internal as u32) {
        provider.usable = false;
        context.inner.reject();
        return Err("Native resource internal failure; retire state without rollback".into());
    }
    if status == Some(9) {
        context.inner.reject();
    }
    result
}
/// Only explicit reviewed own bytes. No path discovery or installed dispatcher.
pub struct Image {
    resident: Arc<Resident>,
    manifest: build::Manifest,
    payload: Vec<u8>,
    definitions: Arc<[c::resources::Definition]>,
}
impl Image {
    /// Metadata from an opaque technical review, without mapping/executing code.
    /// The receipt comparison is integrity/compatibility, not the review itself.
    pub(in crate::service::activation::binder) fn reviewed_artifact(
        approval: &Approval,
        bundle: &build::Bundle,
        expected: &Config,
    ) -> Result<Vec<u8>, Error> {
        Admission::check(bundle, expected, &approval.receipt)?;
        Self::catalog_artifact(bundle, expected)
    }
    /// Canonical publication metadata only. Does not construct Approval, map an
    /// image, initialize state, resolve resources or grant execution authority.
    pub fn catalog_artifact(bundle: &build::Bundle, expected: &Config) -> Result<Vec<u8>, Error> {
        Admission::check(bundle, expected, bundle.receipt())?;
        let metadata = serde_json::to_vec(bundle.receipt())
            .map_err(|_| Error::Invalid("Resource image receipt encoding"))?;
        let mut payload = b"L400CRESOURCEIMAGE1\n".to_vec();
        payload.extend((metadata.len() as u32).to_le_bytes());
        payload.extend(metadata);
        payload.extend(bundle.package().bytes());
        let source = registration::<()>(
            &expected.descriptor,
            &expected.profile,
            &expected.requirements,
            &payload,
            None,
        )?
        .artifact()?;
        res::mixed::carrier_artifact(&source, res::mixed::Language::C)
    }
    pub fn open(
        approval: &Approval,
        bundle: &build::Bundle,
        expected: &Config,
        workspace: &Path,
    ) -> Result<Self, Error> {
        Admission::check(bundle, expected, &approval.receipt)?;
        let manifest = &approval.receipt.manifest;
        let info = elf::inspect_contract(bundle.image(), &manifest.bytes()?, &manifest.symbols())?;
        let metadata = serde_json::to_vec(&approval.receipt)
            .map_err(|_| Error::Invalid("Resource image receipt encoding"))?;
        let mut payload = b"L400CRESOURCEIMAGE1\n".to_vec();
        payload.extend((metadata.len() as u32).to_le_bytes());
        payload.extend(metadata);
        payload.extend(bundle.package().bytes());
        // Verify the exact registration transport before mapping any code.
        registration::<()>(
            &manifest.config.descriptor,
            &manifest.config.profile,
            &manifest.config.requirements,
            &payload,
            None,
        )?
        .artifact()?;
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
            plan: manifest.config.state.clone(),
            // SAFETY: approved exact own callbacks; ELF symbol origin checked.
            init: unsafe { std::mem::transmute::<*mut c_void, StateEntry>(addresses[0]) },
            dispose: unsafe { std::mem::transmute::<*mut c_void, StateEntry>(addresses[1]) },
            process_resident: false,
            cobol_core: None,
            cobol_layout: None,
            cobol_modules: vec![],
        });
        let definitions = manifest
            .config
            .descriptor
            .exports
            .iter()
            .zip(addresses.into_iter().skip(2))
            .map(|(contract, address)| c::resources::Definition {
                contract: contract.clone(),
                // SAFETY: ABI3 wrapper is distinct from ABI2; exact reviewed symbol.
                entry: unsafe {
                    std::mem::transmute::<*mut c_void, c::resources::NativeEntry>(address)
                },
            })
            .collect::<Vec<_>>()
            .into();
        Ok(Self {
            resident,
            manifest: manifest.clone(),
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
            res::mixed::Language::C,
            invoke_with::<(), res::mixed::State>,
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
    pub fn close(&self) -> Result<(), Error> {
        self.resident.close()
    }
}
type NativeFactory = (Arc<Resident>, Arc<[c::resources::Definition]>);
fn registration<H: 'static>(
    descriptor: &Descriptor,
    profile: &crate::service::activation::binder::imports::Profile,
    requirements: &res::Requirements,
    payload: &[u8],
    native: Option<NativeFactory>,
) -> Result<Registry<Provider<H>>, Error> {
    let profile = Arc::new(profile.clone());
    res::registry(
        descriptor.clone(),
        (*profile).clone(),
        requirements.clone(),
        payload.into(),
        descriptor
            .exports
            .iter()
            .map(|e| res::LinkedExport {
                contract: e.clone(),
                entry: invoke::<H>,
            })
            .collect(),
        move || {
            let (resident, definitions) = native
                .as_ref()
                .ok_or("Image metadata has no native factory")?;
            Ok(Provider {
                usable: true,
                carrier: Carrier::Native(c::resources::Provider::registered(
                    resident.create().map_err(|e| e.to_string())?,
                    definitions.clone(),
                    profile.clone(),
                )),
            })
        },
    )
}
#[cfg(all(test, feature = "native-service-resource-image-tests"))]
#[path = "resources/execution_tests.rs"]
mod execution_tests;
pub mod rpg;

pub mod cobol;
