//! Own C ABI2 construction, image and transport. Data never grants native trust.
//! No installed commands, dynamic dependency search or implicit job/SQL context.
use super::*;
use crate::service::activation::binder::imports::Profile;
use image::{DISPOSE, INIT, Plan};
use std::{fmt::Write as _, io::Write as _};

const MAGIC: &[u8] = b"L400CBPKG1";
pub mod cobol;
pub mod native;
pub mod tool;
const BUNDLE: &[u8] = b"L400CBIMAGE1";
pub const ABI: &str = "l400-c-borrowed-image-v1";
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Recipe {
    version: u32,
    producer: String,
    source_sha256: String,
    module_sha256: String,
    profile: Profile,
    plan: Plan,
}
pub struct Package {
    descriptor: Descriptor,
    recipe: Recipe,
    module: Vec<u8>,
    bytes: Vec<u8>,
}
fn validate_contract(descriptor: &Descriptor, profile: &Profile) -> io::Result<()> {
    descriptor.validate().map_err(invalid)?;
    profile.bytes().map_err(invalid)?;
    if descriptor.descriptor_version != 2
        || profile.profile_version != 1
        || profile.context != crate::service::activation::binder::imports::CONTEXT
    {
        return Err(invalid(
            "C ABI2 requires descriptor2 and borrowed-imports-v1 profile1",
        ));
    }
    Ok(())
}
fn sha(s: &str) -> bool {
    crate::compiler::rpg_descriptor::sha256_text(s)
}
impl Package {
    pub fn encode(
        descriptor: &Descriptor,
        profile: &Profile,
        plan: Plan,
        module: &[u8],
        source_sha256: &str,
    ) -> io::Result<Vec<u8>> {
        let recipe = Recipe {
            version: 1,
            producer: format!("c400c-{}-borrowed1", env!("CARGO_PKG_VERSION")),
            source_sha256: source_sha256.into(),
            module_sha256: crate::spool::digest(module),
            profile: profile.clone(),
            plan,
        };
        let header = serde_json::to_vec(&recipe).map_err(invalid)?;
        let mut data = MAGIC.to_vec();
        data.extend((header.len() as u32).to_le_bytes());
        data.extend(header);
        data.extend(module);
        let bytes = Artifact::encode(descriptor, &data).map_err(invalid)?;
        Self::decode(&bytes)?;
        Ok(bytes)
    }
    pub fn decode(bytes: &[u8]) -> io::Result<Self> {
        let artifact = Artifact::decode(bytes).map_err(invalid)?;
        let descriptor = artifact.descriptor().clone();
        if descriptor.descriptor_version != 2 {
            return Err(invalid("Explicit borrowed descriptor2 required"));
        }
        let data = artifact.payload();
        let start = MAGIC.len() + 4;
        if data.len() < start || !data.starts_with(MAGIC) {
            return Err(invalid("Not a C borrowed package"));
        }
        let n = u32::from_le_bytes(data[MAGIC.len()..start].try_into().unwrap()) as usize;
        if n == 0 || n > MAX_RECIPE || n >= data.len() - start {
            return Err(invalid("C borrowed recipe bounds"));
        }
        let recipe: Recipe = serde_json::from_slice(&data[start..start + n]).map_err(invalid)?;
        recipe.plan.validate()?;
        validate_contract(&descriptor, &recipe.profile)?;
        let module = data[start + n..].to_vec();
        if recipe.version != 1
            || recipe.producer != format!("c400c-{}-borrowed1", env!("CARGO_PKG_VERSION"))
            || !sha(&recipe.source_sha256)
            || recipe.module_sha256 != crate::spool::digest(&module)
            || !super::super::native_elf(&module, super::super::NativeArtifact::Module)
            || serde_json::to_vec(&recipe).map_err(invalid)? != data[start..start + n]
            || Artifact::encode(&descriptor, data).map_err(invalid)? != bytes
        {
            return Err(invalid(
                "C borrowed package contract/integrity/canonical form",
            ));
        }
        Ok(Self {
            descriptor,
            recipe,
            module,
            bytes: bytes.into(),
        })
    }
    pub fn descriptor(&self) -> &Descriptor {
        &self.descriptor
    }
    pub fn profile(&self) -> &Profile {
        &self.recipe.profile
    }
    pub fn plan(&self) -> &Plan {
        &self.recipe.plan
    }
    pub fn module(&self) -> &[u8] {
        &self.module
    }
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}
fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?
        .write_all(bytes)
}
/// Compile/partial-link only. The host reviews source/includes and private paths;
/// neither a recipe nor the compiler establishes provenance or memory safety.
pub fn compile_c(
    input: &Path,
    descriptor_path: &Path,
    profile_path: &Path,
    plan: Plan,
    includes: &[std::path::PathBuf],
    private: &Path,
) -> io::Result<Vec<u8>> {
    let descriptor: Descriptor =
        serde_json::from_slice(&read(descriptor_path, 32768)?).map_err(invalid)?;
    descriptor.validate().map_err(invalid)?;
    if descriptor.descriptor_version != 2 {
        return Err(invalid("Borrowed descriptor2 required"));
    }
    let profile = Profile::decode(&read(profile_path, MAX_RECIPE)?).map_err(invalid)?;
    validate_contract(&descriptor, &profile)?;
    plan.validate()?;
    let source = read(input, 65536)?;
    let capture = private.join("borrowed-input.c");
    write_new(&capture, &source)?;
    let mut declarations = String::from("#include \"l400_service_borrowed_v1.h\"\n");
    declarations.push_str(include_str!("../../../include/l400_service_image_v1.h"));
    for e in &descriptor.exports {
        writeln!(declarations,"uint32_t {}(void *, const l400_service_call_v1 *, const l400_service_borrowed_host_v1 *);",e.native_symbol).unwrap();
    }
    let header = private.join("borrowed-contract.h");
    write_new(&header, declarations.as_bytes())?;
    let object = private.join("borrowed-input.o");
    let mut cc = Command::new("cc");
    cc.args([
        "-c",
        "-fPIC",
        "-ffreestanding",
        "-fno-builtin",
        "-std=c11",
        "-Wall",
        "-Wextra",
        "-Werror",
        "-include",
    ])
    .arg(&header)
    .arg(&capture)
    .arg("-o")
    .arg(&object);
    if let Some(parent) = input.parent() {
        cc.arg("-iquote").arg(parent);
    }
    for include in includes {
        cc.arg("-I").arg(include.canonicalize()?);
    }
    if !cc.status()?.success() {
        return Err(invalid("C borrowed compilation failed"));
    }
    let output = private.join("borrowed-bound.o");
    let mut ld = Command::new("ld");
    ld.arg("-r").arg(&object).arg("-o").arg(&output);
    for symbol in std::iter::once(INIT)
        .chain(std::iter::once(DISPOSE))
        .chain(descriptor.exports.iter().map(|e| e.native_symbol.as_str()))
    {
        ld.arg(format!("--require-defined={symbol}"));
    }
    if !ld.status()?.success() {
        return Err(invalid("C borrowed callbacks/exports missing"));
    }
    let module = super::super::read_native_module(&output)?;
    Package::encode(
        &descriptor,
        &profile,
        plan,
        &module,
        &crate::spool::digest(&source),
    )
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub abi: String,
    pub descriptor: Descriptor,
    pub profile: Profile,
    pub package_sha256: String,
    pub module_sha256: String,
    pub plan: Plan,
}
impl Manifest {
    pub fn from_package(bytes: &[u8]) -> io::Result<Self> {
        let p = Package::decode(bytes)?;
        Ok(Self {
            abi: ABI.into(),
            descriptor: p.descriptor.clone(),
            profile: p.recipe.profile,
            package_sha256: crate::spool::digest(bytes),
            module_sha256: p.recipe.module_sha256,
            plan: p.recipe.plan,
        })
    }
    pub fn bytes(&self) -> io::Result<Vec<u8>> {
        self.descriptor.validate().map_err(invalid)?;
        validate_contract(&self.descriptor, &self.profile)?;
        self.plan.validate()?;
        if self.abi != ABI
            || self.descriptor.descriptor_version != 2
            || !sha(&self.package_sha256)
            || !sha(&self.module_sha256)
        {
            return Err(invalid("C borrowed manifest profile/digests"));
        }
        serde_json::to_vec(self).map_err(invalid)
    }
    pub fn symbols(&self) -> Vec<String> {
        std::iter::once(INIT.into())
            .chain(std::iter::once(DISPOSE.into()))
            .chain(
                (0..self.descriptor.exports.len())
                    .map(|i| format!("l400_image_borrowed_export_{i}")),
            )
            .collect()
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    pub manifest: Manifest,
    pub image_sha256: String,
}
impl Receipt {
    pub fn validate(&self) -> io::Result<()> {
        self.manifest.bytes()?;
        if !sha(&self.image_sha256) {
            return Err(invalid("C borrowed image digest"));
        }
        Ok(())
    }
}
pub struct Built {
    pub bytes: Vec<u8>,
    pub receipt: Receipt,
}
/// Freestanding C ABI2 only. No runtime dependencies/initializers are admitted.
pub fn build(package: &[u8], private: &Path) -> io::Result<Built> {
    let manifest = Manifest::from_package(package)?;
    let p = Package::decode(package)?;
    for (name, data) in [
        ("provider.o", p.module()),
        (
            "l400_service_v1.h",
            include_bytes!("../../../include/l400_service_v1.h").as_slice(),
        ),
        (
            "l400_service_borrowed_v1.h",
            include_bytes!("../../../include/l400_service_borrowed_v1.h").as_slice(),
        ),
    ] {
        write_new(&private.join(name), data)?;
    }
    let mut text = String::from(
        "#include \"l400_service_borrowed_v1.h\"\nstruct state_ref { void *data; uint32_t length; };\n__attribute__((used,section(\".l400.service\"))) static const unsigned char metadata[]={",
    );
    for b in manifest.bytes()? {
        write!(text, "{b},").unwrap();
    }
    text.push_str("};\n");
    for (i, e) in manifest.descriptor.exports.iter().enumerate() {
        writeln!(text,"extern uint32_t {}(void *, const l400_service_call_v1 *, const l400_service_borrowed_host_v1 *);\nuint32_t l400_image_borrowed_export_{i}(void *raw,const l400_service_call_v1 *call,const l400_service_borrowed_host_v1 *host) {{ const struct state_ref *s=raw; if(!s || !s->data || s->length!={}u || !host || host->abi_version!=2u) return L400_SERVICE_STATE; return {}(s->data,call,host); }}",e.native_symbol,manifest.plan.state_bytes,e.native_symbol).unwrap();
    }
    write_new(&private.join("image-shim.c"), text.as_bytes())?;
    let status = Command::new("cc")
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
        .status()?;
    if !status.success() {
        return Err(invalid("C borrowed image shim compilation failed"));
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
        "service-image.so",
    ]);
    for s in &symbols {
        ld.arg(format!("--require-defined={s}"));
    }
    if !ld.status()?.success() {
        return Err(invalid(
            "C borrowed link failed; external dependencies unsupported",
        ));
    }
    let bytes = read(
        &private.join("service-image.so"),
        super::super::MAX_NATIVE_MODULE,
    )?;
    crate::service::activation::binder::image::borrowed::validate_image(&bytes, &manifest)
        .map_err(invalid)?;
    let receipt = Receipt {
        manifest,
        image_sha256: crate::spool::digest(&bytes),
    };
    Ok(Built { bytes, receipt })
}
/// Exact bounded native transport; decode verifies integrity, never provenance.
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
            return Err(invalid("Native bundle package/image/receipt mismatch"));
        }
        crate::service::activation::binder::image::borrowed::validate_image(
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
    pub fn registration_payload(&self) -> io::Result<Vec<u8>> {
        let header = serde_json::to_vec(&self.receipt).map_err(invalid)?;
        let mut data = b"L400CBORROWEDIMAGE1\n".to_vec();
        data.extend((header.len() as u32).to_le_bytes());
        data.extend(header);
        data.extend(self.package.bytes());
        Ok(data)
    }
    pub fn bytes(&self) -> io::Result<Vec<u8>> {
        let header = serde_json::to_vec(&self.receipt).map_err(invalid)?;
        let mut bytes = BUNDLE.to_vec();
        bytes.extend((header.len() as u32).to_le_bytes());
        bytes.extend((self.package.bytes().len() as u32).to_le_bytes());
        bytes.extend(header);
        bytes.extend(self.package.bytes());
        bytes.extend(&self.image);
        if bytes.len() > super::super::MAX_NATIVE_MODULE {
            return Err(invalid("Native bundle maximum16MiB"));
        }
        Ok(bytes)
    }
    pub fn decode(bytes: &[u8]) -> io::Result<Self> {
        let start = BUNDLE.len() + 8;
        if bytes.len() > super::super::MAX_NATIVE_MODULE
            || bytes.len() < start
            || !bytes.starts_with(BUNDLE)
        {
            return Err(invalid("Native bundle framing/bounds"));
        }
        let n =
            u32::from_le_bytes(bytes[BUNDLE.len()..BUNDLE.len() + 4].try_into().unwrap()) as usize;
        let p = u32::from_le_bytes(bytes[BUNDLE.len() + 4..start].try_into().unwrap()) as usize;
        let end = start
            .checked_add(n)
            .and_then(|v| v.checked_add(p))
            .ok_or_else(|| invalid("Native bundle length overflow"))?;
        if n == 0 || n > MAX_RECIPE || p == 0 || end >= bytes.len() {
            return Err(invalid("Native bundle section bounds"));
        }
        let receipt: Receipt = serde_json::from_slice(&bytes[start..start + n]).map_err(invalid)?;
        if serde_json::to_vec(&receipt).map_err(invalid)? != bytes[start..start + n] {
            return Err(invalid("Canonical native bundle receipt required"));
        }
        let b = Self::new(
            &bytes[start + n..end],
            Built {
                bytes: bytes[end..].into(),
                receipt,
            },
        )?;
        if b.bytes()? != bytes {
            return Err(invalid("Canonical native bundle required"));
        }
        Ok(b)
    }
}
