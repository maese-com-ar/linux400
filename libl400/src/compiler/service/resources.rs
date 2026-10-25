//! C ABI3 resource service construction data only. No native entry execution,
//! catalog, installed runtime, loading or implicit resource/identity resolution.
use super::*;
use crate::service::activation::binder::imports::{Profile, resources as resource};
use std::io::Write as _;
pub mod cobol;
mod elf;
#[path = "resources/image.rs"]
pub mod native_image;
pub mod rpg;
pub mod tool;
const MAGIC: &[u8] = b"L400CRPKG1";
const MAX_SOURCE: usize = 65536;
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub config_version: u32,
    pub language: String,
    pub descriptor: Descriptor,
    pub profile: Profile,
    pub requirements: resource::Requirements,
    pub state: image::Plan,
}
impl Config {
    pub fn validate(&self) -> io::Result<()> {
        self.descriptor.validate().map_err(invalid)?;
        self.profile.bytes().map_err(invalid)?;
        self.requirements.validate().map_err(invalid)?;
        self.state.validate()?;
        if self
            .descriptor
            .exports
            .iter()
            .any(|e| matches!(e.native_symbol.as_str(), image::INIT | image::DISPOSE))
        {
            return Err(invalid("State callback symbol reserved"));
        }
        if self.config_version != 1
            || self.language != "c"
            || self.descriptor.descriptor_version != 3
            || self.profile.profile_version != 2
            || self.profile.context != resource::CONTEXT
        {
            return Err(invalid(
                "Resource C config1, descriptor3 and profile2 required; ABI2 is separate",
            ));
        }
        Ok(())
    }
    pub fn decode(bytes: &[u8]) -> io::Result<Self> {
        if bytes.is_empty() || bytes.len() > MAX_RECIPE {
            return Err(invalid("Resource configuration maximum128KiB"));
        }
        let c: Self = serde_json::from_slice(bytes).map_err(invalid)?;
        c.validate()?;
        Ok(c)
    }
    pub fn read(path: &Path) -> io::Result<Self> {
        Self::decode(&read(path, MAX_RECIPE)?)
    }
    pub fn bytes(&self) -> io::Result<Vec<u8>> {
        self.validate()?;
        let b = serde_json::to_vec(self).map_err(invalid)?;
        if b.len() > MAX_RECIPE {
            return Err(invalid("Resource configuration maximum128KiB"));
        }
        Ok(b)
    }
    /// Forced C declarations/bindings. Ordered exports/imports get explicit
    /// res_export_N and res_import_N prefixes, ABI3 only.
    pub fn headers(&self) -> io::Result<String> {
        self.validate()?;
        let mut header = String::from(
            "/* Generated resource ABI3 contract, not a runtime capability. */\n#include \"l400_service_resources_v1.h\"\n#include \"l400_service_image_v1.h\"\n",
        );
        for (i, e) in self.descriptor.exports.iter().enumerate() {
            header.push_str(
                &e.c_resources_header(&format!("res_export_{i}"))
                    .map_err(invalid)?,
            );
        }
        for (i, e) in self.profile.imports.iter().enumerate() {
            header.push_str(
                &e.c_resources_header(&format!("res_import_{i}"))
                    .map_err(invalid)?,
            );
        }
        if header.len() > 2 * 1024 * 1024 {
            return Err(invalid("Generated resource header maximum2MiB"));
        }
        Ok(header)
    }
    fn symbols(&self) -> Vec<String> {
        std::iter::once(image::INIT.into())
            .chain(std::iter::once(image::DISPOSE.into()))
            .chain(
                self.descriptor
                    .exports
                    .iter()
                    .map(|e| e.native_symbol.clone()),
            )
            .collect()
    }
}
fn sdk() -> [(&'static str, &'static [u8]); 3] {
    [
        (
            "l400_service_v1.h",
            include_bytes!("../../../include/l400_service_v1.h"),
        ),
        (
            "l400_service_resources_v1.h",
            include_bytes!("../../../include/l400_service_resources_v1.h"),
        ),
        (
            "l400_service_image_v1.h",
            include_bytes!("../../../include/l400_service_image_v1.h"),
        ),
    ]
}
fn sdk_hash() -> String {
    let mut bytes = vec![];
    for (name, data) in sdk() {
        bytes.extend((name.len() as u32).to_le_bytes());
        bytes.extend(name.as_bytes());
        bytes.extend((data.len() as u32).to_le_bytes());
        bytes.extend(data);
    }
    crate::spool::digest(&bytes)
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Recipe {
    recipe_version: u32,
    producer: String,
    config: Config,
    source_sha256: String,
    contract_header_sha256: String,
    sdk_sha256: String,
    module_sha256: String,
}
pub struct Package {
    recipe: Recipe,
    module: Vec<u8>,
    bytes: Vec<u8>,
}
impl Package {
    pub fn encode(config: &Config, module: &[u8], source_sha256: &str) -> io::Result<Vec<u8>> {
        config.validate()?;
        let recipe = Recipe {
            recipe_version: 1,
            producer: format!("c400c-{}-resources1", env!("CARGO_PKG_VERSION")),
            config: config.clone(),
            source_sha256: source_sha256.into(),
            contract_header_sha256: crate::spool::digest(config.headers()?.as_bytes()),
            sdk_sha256: sdk_hash(),
            module_sha256: crate::spool::digest(module),
        };
        let header = serde_json::to_vec(&recipe).map_err(invalid)?;
        if header.len() > MAX_RECIPE {
            return Err(invalid("Resource recipe maximum128KiB"));
        }
        let mut payload = MAGIC.to_vec();
        payload.extend((header.len() as u32).to_le_bytes());
        payload.extend(header);
        payload.extend(module);
        let bytes = Artifact::encode(&config.descriptor, &payload).map_err(invalid)?;
        Self::decode(&bytes)?;
        Ok(bytes)
    }
    pub fn decode(bytes: &[u8]) -> io::Result<Self> {
        let artifact = Artifact::decode(bytes).map_err(invalid)?;
        let data = artifact.payload();
        let start = MAGIC.len() + 4;
        if data.len() < start || !data.starts_with(MAGIC) {
            return Err(invalid("Not a C resource ABI3 package"));
        }
        let size = u32::from_le_bytes(data[MAGIC.len()..start].try_into().unwrap()) as usize;
        if size == 0 || size > MAX_RECIPE || size >= data.len() - start {
            return Err(invalid("Resource recipe/module bounds"));
        }
        let recipe: Recipe = serde_json::from_slice(&data[start..start + size]).map_err(invalid)?;
        recipe.config.bytes()?;
        let module = &data[start + size..];
        if recipe.recipe_version != 1
            || recipe.producer != format!("c400c-{}-resources1", env!("CARGO_PKG_VERSION"))
            || artifact.descriptor() != &recipe.config.descriptor
            || !crate::compiler::rpg_descriptor::sha256_text(&recipe.source_sha256)
            || recipe.module_sha256 != crate::spool::digest(module)
            || recipe.sdk_sha256 != sdk_hash()
            || recipe.contract_header_sha256
                != crate::spool::digest(recipe.config.headers()?.as_bytes())
            || serde_json::to_vec(&recipe).map_err(invalid)? != data[start..start + size]
            || Artifact::encode(artifact.descriptor(), data).map_err(invalid)? != bytes
        {
            return Err(invalid(
                "Resource package contract/integrity/canonical form mismatch",
            ));
        }
        elf::validate(module, &recipe.config.symbols())?;
        Ok(Self {
            recipe,
            module: module.into(),
            bytes: bytes.into(),
        })
    }
    pub fn config(&self) -> &Config {
        &self.recipe.config
    }
    pub fn module(&self) -> &[u8] {
        &self.module
    }
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    pub fn validate_against(&self, expected: &Config) -> io::Result<()> {
        expected.validate()?;
        if self.config() != expected {
            return Err(invalid(
                "Resource package differs from expected descriptor/imports/resources/state",
            ));
        }
        Ok(())
    }
    pub fn report(&self) -> serde_json::Value {
        serde_json::json!({"report_version":1,"language":"c","kind":"resource-package","native_abi":3,"artifact_sha256":crate::spool::digest(&self.bytes),"artifact_bytes":self.bytes.len(),"config":self.config(),"source_sha256":self.recipe.source_sha256,"module_sha256":self.recipe.module_sha256,"contract_header_sha256":self.recipe.contract_header_sha256,"sdk_sha256":self.recipe.sdk_sha256,"required_symbols":self.config().symbols(),"elf_profile":"native ELF64 LE ET_REL; required strong function symbols checked","inspection_only":true,"provenance_verified":false,"resources_resolved":false,"module_executed":false,"runtime_activated":false})
    }
}
fn write_new(path: &Path, data: &[u8]) -> io::Result<()> {
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?
        .write_all(data)
}
/// Real compile/partial-link only, followed by canonical package verification.
/// Own reviewed source/includes and exclusively owned workspace are required.
/// No resultant code is loaded or run; external includes are not authenticated.
pub fn compile_c(
    config: &Config,
    input: &Path,
    includes: &[std::path::PathBuf],
    private: &Path,
) -> io::Result<Vec<u8>> {
    config.bytes()?;
    let header = config.headers()?;
    let source = read(input, MAX_SOURCE)?;
    let meta = fs::symlink_metadata(private)?;
    if !private.is_absolute()
        || private.canonicalize()? != private
        || !meta.is_dir()
        || meta.uid() != unsafe { libc::geteuid() }
        || fs::read_dir(private)?.next().is_some()
    {
        return Err(invalid(
            "Fresh owned canonical resource build directory required",
        ));
    }
    let includes = includes
        .iter()
        .map(|p| {
            let p = p.canonicalize()?;
            if !p.is_dir() {
                return Err(invalid("Resource include path must be a directory"));
            }
            Ok(p)
        })
        .collect::<io::Result<Vec<_>>>()?;
    let capture = private.join("resource-input.c");
    let contract = private.join("resource-contract.h");
    write_new(&capture, &source)?;
    write_new(&contract, header.as_bytes())?;
    for (name, bytes) in sdk() {
        write_new(&private.join(name), bytes)?;
    }
    let object = private.join("resource-input.o");
    let output = private.join("resource-bound.o");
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
    .arg(&contract)
    .arg(&capture)
    .arg("-o")
    .arg(&object);
    if let Some(parent) = input.parent() {
        cc.arg("-iquote").arg(parent);
    }
    for p in includes {
        cc.arg("-I").arg(p);
    }
    if !cc.status()?.success() {
        return Err(invalid("C resource compilation failed"));
    }
    let mut ld = Command::new("ld");
    ld.arg("-r").arg(&object).arg("-o").arg(&output);
    for symbol in config.symbols() {
        ld.arg(format!("--require-defined={symbol}"));
    }
    if !ld.status()?.success() {
        return Err(invalid("C resource state callbacks/exports missing"));
    }
    let module = crate::compiler::read_native_module(&output)?;
    Package::encode(config, &module, &crate::spool::digest(&source))
}
#[cfg(test)]
pub(crate) mod tests;
