//! Bounded local C service construction package. Data only; no ELF loading.
use crate::service::activation::binder::{Artifact, Descriptor};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Read},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
    process::Command,
};
const MAGIC: &[u8; 9] = b"L400SRVC1";
const MAGIC2: &[u8; 9] = b"L400SRVC2";
const MAX_RECIPE: usize = 128 * 1024;
pub mod borrowed;
pub mod image;
mod languages;
pub mod resources;
pub use languages::{
    CobolBindings, CobolExport, CobolPlan, RpgBindings, RpgPlan, RpgTools, compile_cobol,
    compile_rpg,
};
pub const ATTRIBUTE: &str = "SRVPKG";
fn invalid(e: impl std::fmt::Display) -> io::Error {
    io::Error::other(e.to_string())
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    pub version: u32,
    pub producer: String,
    pub source_sha256: String,
    pub module_sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cobol: Option<CobolBindings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rpg: Option<RpgBindings>,
}
pub struct Package {
    artifact: Artifact,
    recipe: Recipe,
    module: Vec<u8>,
    registration_offset: usize,
}
pub fn read(path: &Path, limit: usize) -> io::Result<Vec<u8>> {
    let f = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(path)?;
    let before = f.metadata()?;
    if !before.is_file()
        || before.nlink() != 1
        || before.mode() & 0o6000 != 0
        || before.len() > limit as u64
    {
        return Err(invalid(
            "Bounded regular single-link non-setid input required",
        ));
    }
    let stable = |m: &fs::Metadata| {
        (
            m.dev(),
            m.ino(),
            m.len(),
            m.mode(),
            m.uid(),
            m.gid(),
            m.nlink(),
            m.mtime(),
            m.mtime_nsec(),
            m.ctime(),
            m.ctime_nsec(),
        )
    };
    let mut bytes = Vec::new();
    (&f).take(limit as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() != before.len() as usize
        || stable(&before) != stable(&f.metadata()?)
        || stable(&before) != stable(&fs::symlink_metadata(path)?)
    {
        return Err(invalid("Input changed while captured"));
    }
    Ok(bytes)
}
pub fn contract_digest(descriptor: &Descriptor) -> io::Result<String> {
    descriptor.validate().map_err(invalid)?;
    Ok(crate::spool::digest(
        &serde_json::to_vec(descriptor).map_err(invalid)?,
    ))
}
impl Package {
    pub fn encode(
        descriptor: &Descriptor,
        module: &[u8],
        source_sha256: &str,
    ) -> io::Result<Vec<u8>> {
        if !super::native_elf(module, super::NativeArtifact::Module) {
            return Err(invalid("Native ELF relocatable required"));
        }
        let recipe = Recipe {
            version: 1,
            producer: format!("c400c-{}-service1", env!("CARGO_PKG_VERSION")),
            source_sha256: source_sha256.into(),
            module_sha256: crate::spool::digest(module),
            language: None,
            cobol: None,
            rpg: None,
        };
        let header = serde_json::to_vec(&recipe).map_err(invalid)?;
        let mut data = MAGIC.to_vec();
        data.extend_from_slice(&(header.len() as u32).to_le_bytes());
        data.extend(header);
        data.extend(module);
        let bytes = Artifact::encode(descriptor, &data).map_err(invalid)?;
        Self::decode(&bytes)?;
        Ok(bytes)
    }
    pub fn decode(bytes: &[u8]) -> io::Result<Self> {
        let artifact = Artifact::decode(bytes).map_err(invalid)?;
        let data = artifact.payload();
        let offset = languages::registration_offset(data, artifact.descriptor().exports.len())?;
        let native = &data[offset..];
        if native.len() < 13 || (&native[..9] != MAGIC && &native[..9] != MAGIC2) {
            return Err(invalid("Not a local native service package"));
        }
        let n = u32::from_le_bytes(native[9..13].try_into().unwrap()) as usize;
        if n == 0 || n > MAX_RECIPE || n >= native.len() - 13 {
            return Err(invalid("Package recipe bounds"));
        }
        let recipe: Recipe = serde_json::from_slice(&native[13..13 + n]).map_err(invalid)?;
        let module = native[13 + n..].to_vec();
        let sha = |s: &str| {
            s.len() == 64
                && s.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        };
        if !sha(&recipe.source_sha256)
            || !sha(&recipe.module_sha256)
            || recipe.module_sha256 != crate::spool::digest(&module)
            || !super::native_elf(&module, super::NativeArtifact::Module)
        {
            return Err(invalid("Unsupported or inconsistent service recipe/module"));
        }
        if recipe.version == 1 {
            if n > 4096
                || &native[..9] != MAGIC
                || offset != 0
                || recipe.producer != format!("c400c-{}-service1", env!("CARGO_PKG_VERSION"))
                || recipe.language.is_some()
                || recipe.cobol.is_some()
                || recipe.rpg.is_some()
            {
                return Err(invalid("Unsupported C construction recipe"));
            }
        } else if recipe.version == 2 && &native[..9] == MAGIC2 {
            let expected = languages::bound_payload(artifact.descriptor(), &recipe, native)?;
            if expected != data {
                return Err(invalid(
                    "Language construction recipe differs from static adapter",
                ));
            }
        } else {
            return Err(invalid("Unsupported native service recipe version"));
        }
        Ok(Self {
            artifact,
            recipe,
            module,
            registration_offset: offset,
        })
    }
    pub fn descriptor(&self) -> &Descriptor {
        self.artifact.descriptor()
    }
    pub fn payload(&self) -> &[u8] {
        self.artifact.payload()
    }
    pub fn recipe(&self) -> &Recipe {
        &self.recipe
    }
    pub fn module(&self) -> &[u8] {
        &self.module
    }
    /// Pass only this inner payload to the existing language adapter registry;
    /// it reconstructs the pinned prefix and must produce this exact artifact.
    pub fn registration_payload(&self) -> &[u8] {
        &self.artifact.payload()[self.registration_offset..]
    }
    pub fn language(&self) -> &str {
        self.recipe.language.as_deref().unwrap_or("c")
    }
}
/// Compile only a relocatable, force the declared C ABI and require each export
/// definition at partial link. This checks construction, not native code attestation.
pub fn compile_c(
    input: &Path,
    descriptor_path: &Path,
    includes: &[std::path::PathBuf],
    private: &Path,
) -> io::Result<Vec<u8>> {
    let descriptor: Descriptor =
        serde_json::from_slice(&read(descriptor_path, 32768)?).map_err(invalid)?;
    descriptor.validate().map_err(invalid)?;
    let source = read(input, 65536)?;
    let capture = private.join("service-input.c");
    fs::write(&capture, &source)?;
    let mut header = String::from("#include <stdint.h>\n#include \"l400_service_v1.h\"\n");
    header.push_str(include_str!("../../include/l400_service_image_v1.h"));
    for e in &descriptor.exports {
        header.push_str(&format!(
            "uint32_t {}(void *, const l400_service_call_v1 *);\n",
            e.native_symbol
        ));
    }
    let declarations = private.join("service-contract.h");
    fs::write(&declarations, header)?;
    let module = private.join("service-input.o");
    let mut cc = Command::new("cc");
    cc.args([
        "-c", "-fPIC", "-std=c11", "-Wall", "-Wextra", "-Werror", "-include",
    ])
    .arg(&declarations)
    .arg(&capture)
    .arg("-o")
    .arg(&module);
    if let Some(parent) = input.parent() {
        cc.arg("-iquote").arg(parent);
    }
    for include in includes {
        cc.arg("-I").arg(include.canonicalize()?);
    }
    if !cc.status()?.success() {
        return Err(invalid("C service compilation failed"));
    }
    let linked = private.join("service-bound.o");
    let mut ld = Command::new("ld");
    ld.arg("-r").arg(&module).arg("-o").arg(&linked);
    for e in &descriptor.exports {
        ld.arg(format!("--require-defined={}", e.native_symbol));
    }
    if !ld.status()?.success() {
        return Err(invalid("C service export definition missing"));
    }
    let module = super::read_native_module(&linked)?;
    Package::encode(&descriptor, &module, &crate::spool::digest(&source))
}
