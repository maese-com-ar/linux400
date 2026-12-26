//! Build local C/COBOL/RPG shared images from reviewed project packages.
//! Construction only: no dlopen, credentials, catalog writes or installed entry.
use super::*;
use std::{fmt::Write as _, io::Write as _};
pub mod binding;
mod managed;
mod rpg_bridge;
pub use managed::{Requirements, RpgImageTools, RuntimeProfile, build_cobol, build_rpg};
pub const ABI: &str = "l400-c-image-buffer-v1";
pub const INIT: &str = "l400_service_state_init_v1";
pub const DISPOSE: &str = "l400_service_state_dispose_v1";
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub state_bytes: u32,
    pub state_alignment: u32,
}
impl Plan {
    pub fn validate(&self) -> io::Result<()> {
        if !(1..=65536).contains(&self.state_bytes)
            || !self.state_alignment.is_power_of_two()
            || self.state_alignment > 64
        {
            return Err(invalid("C image state size/alignment bounds"));
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub abi: String,
    pub descriptor: Descriptor,
    pub package_sha256: String,
    pub module_sha256: String,
    pub plan: Plan,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime: Option<RuntimeProfile>,
}
impl Manifest {
    pub fn from_package(package: &[u8], plan: Plan) -> io::Result<Self> {
        plan.validate()?;
        let p = Package::decode(package)?;
        if p.language() != "c" || p.recipe().version != 1 {
            return Err(invalid(
                "Freestanding C1 profile only; COBOL/RPG not loaded",
            ));
        }
        Ok(Self {
            abi: ABI.into(),
            descriptor: p.descriptor().clone(),
            package_sha256: crate::spool::digest(package),
            module_sha256: p.recipe().module_sha256.clone(),
            plan,
            runtime: None,
        })
    }
    pub fn from_managed_package(package: &[u8], requirements: Requirements) -> io::Result<Self> {
        let mut m = managed::initial_manifest(package)?;
        m.runtime.as_mut().unwrap().requirements = requirements;
        m.bytes()?;
        Ok(m)
    }
    pub fn bytes(&self) -> io::Result<Vec<u8>> {
        self.plan.validate()?;
        self.descriptor.validate().map_err(invalid)?;
        let valid_abi = match &self.runtime {
            None => self.abi == ABI,
            Some(r) => {
                r.validate()?;
                self.abi == "l400-managed-image-v1"
            }
        };
        if !valid_abi
            || ![&self.package_sha256, &self.module_sha256]
                .iter()
                .all(|h| crate::compiler::rpg_descriptor::sha256_text(h))
        {
            return Err(invalid("C image manifest ABI/digests"));
        }
        serde_json::to_vec(self).map_err(invalid)
    }
    pub fn symbols(&self) -> Vec<String> {
        let mut names = vec![INIT.into(), DISPOSE.into()];
        names.extend((0..self.descriptor.exports.len()).map(|i| format!("l400_image_export_{i}")));
        names
    }
}
/// Integrity receipt. Its origin must be reviewed out of band by the trusted
/// host; hashes/serde alone are not authentication or authorization to load.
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
            return Err(invalid("C image digest"));
        }
        Ok(())
    }
}
pub struct Built {
    pub bytes: Vec<u8>,
    pub receipt: Receipt,
}
/// Link data only. Native source must implement the state callbacks and obey
/// the existing C contract. The private workspace must be fresh and exclusively
/// controlled by the trusted build host. This cannot prove memory safety or
/// source ownership; it never grants authority to load the result.
pub fn build(package: &[u8], plan: Plan, private: &Path) -> io::Result<Built> {
    let manifest = Manifest::from_package(package, plan)?;
    let p = Package::decode(package)?;
    let module = private.join("provider.o");
    let source = private.join("image-shim.c");
    let header = private.join("l400_service_v1.h");
    for (path, bytes) in [
        (&module, p.module()),
        (
            &header,
            include_bytes!("../../../include/l400_service_v1.h").as_slice(),
        ),
    ] {
        fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(path)?
            .write_all(bytes)?;
    }
    let metadata = manifest.bytes()?;
    let mut text = String::from(
        "#include \"l400_service_v1.h\"\nstruct state_ref { void *data; uint32_t length; };\n__attribute__((used,section(\".l400.service\"))) static const unsigned char metadata[]={",
    );
    for b in metadata {
        write!(text, "{b},").unwrap();
    }
    text.push_str("};\n");
    for (i, e) in manifest.descriptor.exports.iter().enumerate() {
        writeln!(text,"extern uint32_t {}(void *, const l400_service_call_v1 *);\nuint32_t l400_image_export_{i}(void *raw,const l400_service_call_v1 *call) {{ const struct state_ref *s=(const struct state_ref*)raw; if(!s || !s->data || s->length!={}u) return L400_SERVICE_STATE; return {}(s->data,call); }}",e.native_symbol,manifest.plan.state_bytes,e.native_symbol).unwrap();
    }
    fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&source)?
        .write_all(text.as_bytes())?;
    let shim = private.join("image-shim.o");
    let status = Command::new("cc")
        .args([
            "-std=c11",
            "-fPIC",
            "-ffreestanding",
            "-fno-builtin",
            "-Wall",
            "-Wextra",
            "-Werror",
            "-c",
        ])
        .arg(&source)
        .arg("-o")
        .arg(&shim)
        .status()?;
    if !status.success() {
        return Err(invalid("C image shim compilation failed"));
    }
    let symbols = manifest.symbols();
    let version = private.join("exports.map");
    fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&version)?
        .write_all(format!("{{ global: {}; local: *; }};", symbols.join("; ")).as_bytes())?;
    let output = private.join("service-image.so");
    let mut link = Command::new("ld");
    link.args([
        "-shared",
        "-Bsymbolic",
        "--no-undefined",
        "-z",
        "noexecstack",
        "--version-script",
    ])
    .arg(version)
    .arg(&module)
    .arg(&shim)
    .arg("-o")
    .arg(&output);
    for name in &symbols {
        link.arg(format!("--require-defined={name}"));
    }
    if !link.status()?.success() {
        return Err(invalid(
            "C image link failed; no external imports/dependencies supported",
        ));
    }
    let bytes = read(&output, super::super::MAX_NATIVE_MODULE)?;
    let receipt = Receipt {
        manifest,
        image_sha256: crate::spool::digest(&bytes),
    };
    // The exact same pure admission checks run before loading.
    crate::service::activation::binder::image::validate_image(&bytes, &receipt.manifest)
        .map_err(invalid)?;
    Ok(Built { bytes, receipt })
}
