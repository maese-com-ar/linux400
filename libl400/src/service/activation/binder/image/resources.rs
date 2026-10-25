//! Pure ABI3 loader preflight only. Does not map native code, construct state,
//! invoke callbacks, resolve resources or enter installed Session/Worker/CALL.
use super::*;
use crate::compiler::service::resources::{Config, native_image as build};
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
