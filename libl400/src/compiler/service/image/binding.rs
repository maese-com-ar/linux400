//! Data-only association of a package, final image receipt and runtime pins.
//! Decoding never approves provenance, loads an image or adopts a live runtime.
use super::*;
pub const ATTRIBUTE: &str = "SRVIMG";
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Managed {
    image: Receipt,
    runtime_sha256: String,
    cobol_generation: Option<u64>,
}
pub struct Binding {
    package: Package,
    receipt: Receipt,
}
impl Binding {
    pub fn decode(bytes: &[u8]) -> io::Result<Self> {
        let artifact = Artifact::decode(bytes).map_err(invalid)?;
        let payload = artifact.payload();
        let managed = payload.starts_with(b"L400MIMAGE1\n");
        let magic = b"L400CIMAGE1\n";
        let start = magic.len();
        if (!managed && !payload.starts_with(magic)) || payload.len() < start + 4 {
            return Err(invalid("Not an explicit local image binding"));
        }
        let n = u32::from_le_bytes(payload[start..start + 4].try_into().unwrap()) as usize;
        let start = start + 4;
        if n == 0 || n > 128 * 1024 || n >= payload.len() - start {
            return Err(invalid("Image binding metadata bounds"));
        }
        let metadata = &payload[start..start + n];
        let receipt: Receipt = if managed {
            let m: Managed = serde_json::from_slice(metadata).map_err(invalid)?;
            if !crate::compiler::rpg_descriptor::sha256_text(&m.runtime_sha256)
                || !match m
                    .image
                    .manifest
                    .runtime
                    .as_ref()
                    .map(|r| r.language.as_str())
                {
                    Some("cobol") => m.cobol_generation.is_some_and(|n| n > 0),
                    Some("rpg") => m.cobol_generation.is_none(),
                    _ => false,
                }
            {
                return Err(invalid("Explicit managed runtime/generation pins required"));
            }
            m.image
        } else {
            serde_json::from_slice(metadata).map_err(invalid)?
        };
        receipt.validate()?;
        let bytes = &payload[start + n..];
        let expected = match &receipt.manifest.runtime {
            Some(r) if managed => Manifest::from_managed_package(bytes, r.requirements.clone())?,
            None if !managed => Manifest::from_package(bytes, receipt.manifest.plan.clone())?,
            _ => return Err(invalid("Image binding profile mismatch")),
        };
        if expected != receipt.manifest || artifact.descriptor() != &expected.descriptor {
            return Err(invalid("Image binding package/descriptor/receipt differs"));
        }
        Ok(Self {
            package: Package::decode(bytes)?,
            receipt,
        })
    }
    pub fn package(&self) -> &Package {
        &self.package
    }
    pub fn receipt(&self) -> &Receipt {
        &self.receipt
    }
}
