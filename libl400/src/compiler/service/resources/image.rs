//! Own C ABI3 images as construction/validation data only. No native mapping,
//! callback execution, installed host, catalog registration or resource lookup.
use super::*;
use std::fmt::Write as _;
pub const ABI: &str = "l400-c-resource-image-v1";
const MAGIC: &[u8] = b"L400CRIMAGE1";
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub image_version: u32,
    pub abi: String,
    pub config: Config,
    pub package_sha256: String,
    pub module_sha256: String,
}
impl Manifest {
    pub fn from_package(bytes: &[u8]) -> io::Result<Self> {
        let p = Package::decode(bytes)?;
        let m = Self {
            image_version: 1,
            abi: ABI.into(),
            config: p.config().clone(),
            package_sha256: crate::spool::digest(bytes),
            module_sha256: crate::spool::digest(p.module()),
        };
        m.bytes()?;
        Ok(m)
    }
    pub fn bytes(&self) -> io::Result<Vec<u8>> {
        self.config.bytes()?;
        if self.image_version != 1
            || self.abi != ABI
            || !crate::compiler::rpg_descriptor::sha256_text(&self.package_sha256)
            || !crate::compiler::rpg_descriptor::sha256_text(&self.module_sha256)
        {
            return Err(invalid("C resource image version/ABI/digests"));
        }
        let b = serde_json::to_vec(self).map_err(invalid)?;
        if b.len() > MAX_RECIPE {
            return Err(invalid("Resource image manifest maximum128KiB"));
        }
        Ok(b)
    }
    pub fn symbols(&self) -> Vec<String> {
        std::iter::once(super::super::image::INIT.into())
            .chain(std::iter::once(super::super::image::DISPOSE.into()))
            .chain(
                (0..self.config.descriptor.exports.len())
                    .map(|i| format!("l400_image_resources_export_{i}")),
            )
            .collect()
    }
}
/// Integrity data only; neither this receipt nor a matching hash approves code.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    pub manifest: Manifest,
    pub image_sha256: String,
}
impl Receipt {
    pub fn validate(&self) -> io::Result<()> {
        self.manifest.bytes()?;
        if !crate::compiler::rpg_descriptor::sha256_text(&self.image_sha256) {
            return Err(invalid("C resource image digest"));
        }
        Ok(())
    }
}
pub struct Built {
    pub bytes: Vec<u8>,
    pub receipt: Receipt,
}
/// Compile a bounded ABI3 shim and link a freestanding own image. The resulting
/// bytes are inspected only; no constructor, state callback or entry is run.
pub fn build(package: &[u8], private: &Path) -> io::Result<Built> {
    let manifest = Manifest::from_package(package)?;
    let p = Package::decode(package)?;
    let meta = fs::symlink_metadata(private)?;
    if !private.is_absolute()
        || private.canonicalize()? != private
        || !meta.is_dir()
        || meta.uid() != unsafe { libc::geteuid() }
        || fs::read_dir(private)?.next().is_some()
    {
        return Err(invalid(
            "Fresh owned canonical resource image directory required",
        ));
    }
    write_new(&private.join("provider.o"), p.module())?;
    for (name, data) in sdk() {
        write_new(&private.join(name), data)?;
    }
    let mut shim = String::from(include_str!("image-shim.inc"));
    shim.push_str("\n__attribute__((used,section(\".l400.service\"))) static const unsigned char metadata[]={");
    for b in manifest.bytes()? {
        write!(shim, "{b},").unwrap();
    }
    shim.push_str("};\n");
    for (i, e) in manifest.config.descriptor.exports.iter().enumerate() {
        writeln!(shim, "extern uint32_t {}(void *,const l400_service_call_v1 *,const l400_service_resources_host_v1 *);\nuint32_t l400_image_resources_export_{i}(void *raw,const l400_service_call_v1 *call,const l400_service_resources_host_v1 *host) {{ const struct state_ref *s=raw; if(!s || !s->data || s->length!={}u) return L400_SERVICE_STATE; if(!call || call->abi_version!=3u || !host || host->abi_version!=3u || !host->work || !host->enter || !host->leave || !host->invoke) return L400_SERVICE_CONTRACT; return {}(s->data,call,host); }}",e.native_symbol,manifest.config.state.state_bytes,e.native_symbol).unwrap();
    }
    write_new(&private.join("image-shim.c"), shim.as_bytes())?;
    if !Command::new("cc")
        .current_dir(private)
        .args([
            "-std=c11",
            "-fPIC",
            "-ffreestanding",
            "-fno-builtin",
            "-Wall",
            "-Wextra",
            "-Werror",
            "-c",
            "image-shim.c",
            "-o",
            "image-shim.o",
        ])
        .status()?
        .success()
    {
        return Err(invalid("C resource image shim compilation failed"));
    }
    let symbols = manifest.symbols();
    write_new(
        &private.join("exports.map"),
        format!("{{ global: {}; local: *; }};", symbols.join("; ")).as_bytes(),
    )?;
    let mut ld = Command::new("ld");
    ld.current_dir(private).args([
        "-shared",
        "-Bsymbolic",
        "--no-undefined",
        "-z",
        "noexecstack",
        "--version-script",
        "exports.map",
        "provider.o",
        "image-shim.o",
        "-o",
        "resource-image.so",
    ]);
    for s in symbols {
        ld.arg(format!("--require-defined={s}"));
    }
    if !ld.status()?.success() {
        return Err(invalid(
            "C resource image link failed; external dependencies unsupported",
        ));
    }
    let bytes = read(
        &private.join("resource-image.so"),
        crate::compiler::MAX_NATIVE_MODULE,
    )?;
    crate::service::activation::binder::image::resources::validate_image(&bytes, &manifest)
        .map_err(invalid)?;
    let receipt = Receipt {
        manifest,
        image_sha256: crate::spool::digest(&bytes),
    };
    Ok(Built { bytes, receipt })
}
/// Bounded package+receipt+image transport, intentionally no registration payload
/// or mapping/entry methods. Native trust and resources are not deserializable.
pub struct Bundle {
    package: Package,
    image: Vec<u8>,
    receipt: Receipt,
}
impl Bundle {
    pub fn new(package: &[u8], built: Built) -> io::Result<Self> {
        built.receipt.validate()?;
        if built.receipt.manifest != Manifest::from_package(package)?
            || built.receipt.image_sha256 != crate::spool::digest(&built.bytes)
        {
            return Err(invalid("Resource image package/manifest/digest mismatch"));
        }
        crate::service::activation::binder::image::resources::validate_image(
            &built.bytes,
            &built.receipt.manifest,
        )
        .map_err(invalid)?;
        let b = Self {
            package: Package::decode(package)?,
            image: built.bytes,
            receipt: built.receipt,
        };
        b.bytes()?;
        Ok(b)
    }
    pub fn package(&self) -> &Package {
        &self.package
    }
    pub fn image(&self) -> &[u8] {
        &self.image
    }
    pub fn receipt(&self) -> &Receipt {
        &self.receipt
    }
    pub fn validate_against(&self, expected: &Config) -> io::Result<()> {
        self.package.validate_against(expected)
    }
    pub fn bytes(&self) -> io::Result<Vec<u8>> {
        let receipt = serde_json::to_vec(&self.receipt).map_err(invalid)?;
        if receipt.len() > MAX_RECIPE {
            return Err(invalid("Resource image receipt maximum128KiB"));
        }
        let mut b = MAGIC.to_vec();
        b.extend((receipt.len() as u32).to_le_bytes());
        b.extend((self.package.bytes().len() as u32).to_le_bytes());
        b.extend(receipt);
        b.extend(self.package.bytes());
        b.extend(&self.image);
        if b.len() > crate::compiler::MAX_NATIVE_MODULE {
            return Err(invalid("Resource image bundle maximum16MiB"));
        }
        Ok(b)
    }
    pub fn decode(bytes: &[u8]) -> io::Result<Self> {
        let start = MAGIC.len() + 8;
        if bytes.len() > crate::compiler::MAX_NATIVE_MODULE
            || bytes.len() < start
            || !bytes.starts_with(MAGIC)
        {
            return Err(invalid("Resource image bundle framing/bounds"));
        }
        let n =
            u32::from_le_bytes(bytes[MAGIC.len()..MAGIC.len() + 4].try_into().unwrap()) as usize;
        let p = u32::from_le_bytes(bytes[MAGIC.len() + 4..start].try_into().unwrap()) as usize;
        let end = start
            .checked_add(n)
            .and_then(|v| v.checked_add(p))
            .ok_or_else(|| invalid("Resource image bundle length overflow"))?;
        if n == 0 || n > MAX_RECIPE || p == 0 || end >= bytes.len() {
            return Err(invalid("Resource image bundle section bounds"));
        }
        let receipt: Receipt = serde_json::from_slice(&bytes[start..start + n]).map_err(invalid)?;
        if serde_json::to_vec(&receipt).map_err(invalid)? != bytes[start..start + n] {
            return Err(invalid("Canonical resource image receipt required"));
        }
        let bundle = Self::new(
            &bytes[start + n..end],
            Built {
                bytes: bytes[end..].into(),
                receipt,
            },
        )?;
        if bundle.bytes()? != bytes {
            return Err(invalid("Canonical resource image bundle required"));
        }
        Ok(bundle)
    }
    pub fn report(&self) -> serde_json::Value {
        serde_json::json!({"report_version":1,"kind":"resource-image","language":"c","native_abi":3,"bundle_sha256":crate::spool::digest(&self.bytes().expect("validated bounded bundle")),"receipt":self.receipt,"required_symbols":self.receipt.manifest.symbols(),"inspection_only":true,"provenance_verified":false,"resources_resolved":false,"image_loaded":false,"callbacks_executed":false,"runtime_activated":false})
    }
}
#[cfg(test)]
#[path = "image/tests.rs"]
mod tests;
