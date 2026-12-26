//! Own RPG object -> managed image with explicit C ABI3 entry spans. No code
//! execution/installation here; uses the existing reviewed Rust runtime profile.
use super::*;
use crate::compiler::service::{
    borrowed::native::{BridgePlan, render_bridge},
    image::{Plan, Requirements},
};
const ABI: &str = "l400-rpg-resource-image-v1";
const MAGIC: &[u8] = b"L400RPGRIMAGE1";
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub image_version: u32,
    pub abi: String,
    pub config: Config,
    pub tables: Tables,
    pub package_sha256: String,
    pub module_sha256: String,
    pub frontend_sha256: String,
    pub rustc_version_sha256: String,
    pub plan: Plan,
    pub runtime: Requirements,
}
impl Manifest {
    pub fn from_package(bytes: &[u8], runtime: Requirements) -> io::Result<Self> {
        let p = Package::decode(bytes)?;
        let m = Self {
            image_version: 1,
            abi: ABI.into(),
            config: p.config().clone(),
            tables: p.tables().clone(),
            package_sha256: crate::spool::digest(bytes),
            module_sha256: p.recipe.module_sha256,
            frontend_sha256: p.recipe.frontend_sha256,
            rustc_version_sha256: p.recipe.rustc_version_sha256,
            plan: Plan {
                state_bytes: std::mem::size_of::<*mut ()>() as u32,
                state_alignment: std::mem::align_of::<*mut ()>() as u32,
            },
            runtime,
        };
        m.bytes()?;
        Ok(m)
    }
    pub fn bytes(&self) -> io::Result<Vec<u8>> {
        self.config.bytes()?;
        self.tables
            .resource_signatures(&self.config.descriptor, &self.config.profile)?;
        self.plan.validate()?;
        self.runtime.validate()?;
        if self.image_version != 1
            || self.abi != ABI
            || self.plan.state_bytes as usize != std::mem::size_of::<*mut ()>()
            || self.plan.state_alignment as usize != std::mem::align_of::<*mut ()>()
            || [
                &self.package_sha256,
                &self.module_sha256,
                &self.frontend_sha256,
                &self.rustc_version_sha256,
            ]
            .iter()
            .any(|s| !crate::compiler::rpg_descriptor::sha256_text(s))
        {
            return Err(invalid("RPG resource image ABI/plan/digests"));
        }
        let b = serde_json::to_vec(self).map_err(invalid)?;
        if b.len() > MAX_RECIPE {
            return Err(invalid("RPG image manifest maximum128KiB"));
        }
        Ok(b)
    }
    pub fn symbols(&self) -> Vec<String> {
        std::iter::once(super::super::super::image::INIT.into())
            .chain(std::iter::once(super::super::super::image::DISPOSE.into()))
            .chain(
                (0..self.config.descriptor.exports.len())
                    .map(|i| format!("l400_rpg_resources_export_{i}")),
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
        if !crate::compiler::rpg_descriptor::sha256_text(&self.image_sha256) {
            return Err(invalid("RPG resource image digest"));
        }
        Ok(())
    }
}
pub struct Built {
    pub bytes: Vec<u8>,
    pub receipt: Receipt,
}
pub fn build(package: &[u8], private: &Path, tools: &RpgImageTools<'_>) -> io::Result<Built> {
    let p = Package::decode(package)?;
    let meta = fs::symlink_metadata(private)?;
    if !private.is_absolute()
        || private.canonicalize()? != private
        || !meta.is_dir()
        || meta.uid() != unsafe { libc::geteuid() }
        || fs::read_dir(private)?.next().is_some()
    {
        return Err(invalid(
            "Fresh owned canonical RPG image workspace required",
        ));
    }
    let frontend = tools.frontend.canonicalize()?;
    let deps = tools.dependencies.canonicalize()?;
    if frontend.extension().is_none_or(|s| s != "rlib")
        || !deps.is_dir()
        || fs::metadata(&frontend)?.len() > 512 * 1024 * 1024
        || crate::storage::file_checksum(&frontend).map_err(invalid)? != tools.frontend_sha256
        || tools.frontend_sha256 != p.recipe.frontend_sha256
    {
        return Err(invalid(
            "Exact package frontend/dependencies required for RPG image",
        ));
    }
    let version = Command::new(tools.rustc).arg("-Vv").output()?;
    if !version.status.success()
        || version.stdout.len() > 8192
        || crate::spool::digest(&version.stdout) != p.recipe.rustc_version_sha256
    {
        return Err(invalid("Exact package Rustc required for RPG object ABI"));
    }
    write_new(&private.join("provider.o"), p.module())?;
    let (exports, imports) = p
        .tables()
        .resource_signatures(&p.config().descriptor, &p.config().profile)?;
    let mut manifest = Manifest::from_package(
        package,
        Requirements {
            needed: vec![],
            imports: vec![],
            weak_imports: vec![],
        },
    )?;
    for pass in 0..2 {
        let metadata = manifest.bytes()?;
        let source = render_bridge(BridgePlan {
            abi: 3,
            prefix: &p.recipe.prefix,
            metadata: &metadata,
            exports: &exports,
            imports: &imports,
            descriptor: &manifest.config.descriptor,
            profile: &manifest.config.profile,
        })?;
        fs::write(private.join("bridge.rs"), source)?;
        if !Command::new(tools.rustc)
            .args([
                "--edition=2024",
                "--crate-type=cdylib",
                "--crate-name",
                "l400_own_rpg_resource_image",
                "-C",
                "panic=unwind",
                "-C",
                "opt-level=1",
                "-C",
                "debuginfo=0",
                "-C",
                "strip=debuginfo",
                "--extern",
            ])
            .arg(format!("l400_rpg_frontend={}", frontend.display()))
            .arg("-L")
            .arg(format!("dependency={}", deps.display()))
            .arg("-C")
            .arg("link-arg=-Wl,--exclude-libs,ALL")
            .arg("-C")
            .arg(format!("link-arg={}", private.join("provider.o").display()))
            .arg(private.join("bridge.rs"))
            .arg("-o")
            .arg(private.join("managed.so"))
            .status()?
            .success()
        {
            return Err(invalid(
                "RPG resource object/image compilation or link failed",
            ));
        }
        let bytes = read(
            &private.join("managed.so"),
            crate::compiler::MAX_NATIVE_MODULE,
        )?;
        let runtime = crate::service::activation::binder::image::managed_requirements(&bytes)
            .map_err(invalid)?;
        if pass == 0 {
            manifest.runtime = runtime;
        } else {
            if manifest.runtime != runtime {
                return Err(invalid(
                    "RPG image runtime closure changed across metadata binding",
                ));
            }
            crate::service::activation::binder::image::resources::rpg::validate_image(
                &bytes, &manifest,
            )
            .map_err(invalid)?;
            return Ok(Built {
                receipt: Receipt {
                    manifest,
                    image_sha256: crate::spool::digest(&bytes),
                },
                bytes,
            });
        }
    }
    // Two fixed construction passes only; never execution or runtime retry.
    unreachable!()
}
pub struct Bundle {
    package: Package,
    image: Vec<u8>,
    receipt: Receipt,
}
impl Bundle {
    pub fn new(package: &[u8], built: Built) -> io::Result<Self> {
        built.receipt.validate()?;
        if built.receipt.manifest
            != Manifest::from_package(package, built.receipt.manifest.runtime.clone())?
            || built.receipt.image_sha256 != crate::spool::digest(&built.bytes)
        {
            return Err(invalid("RPG resource bundle package/image/receipt differ"));
        }
        crate::service::activation::binder::image::resources::rpg::validate_image(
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
    pub fn bytes(&self) -> io::Result<Vec<u8>> {
        let h = serde_json::to_vec(&self.receipt).map_err(invalid)?;
        if h.len() > MAX_RECIPE {
            return Err(invalid("RPG image receipt maximum128KiB"));
        }
        let mut b = MAGIC.to_vec();
        b.extend((h.len() as u32).to_le_bytes());
        b.extend((self.package.bytes().len() as u32).to_le_bytes());
        b.extend(h);
        b.extend(self.package.bytes());
        b.extend(&self.image);
        if b.len() > crate::compiler::MAX_NATIVE_MODULE {
            return Err(invalid("RPG resource bundle maximum16MiB"));
        }
        Ok(b)
    }
    pub fn decode(bytes: &[u8]) -> io::Result<Self> {
        let start = MAGIC.len() + 8;
        if bytes.len() < start
            || bytes.len() > crate::compiler::MAX_NATIVE_MODULE
            || !bytes.starts_with(MAGIC)
        {
            return Err(invalid("RPG resource bundle framing"));
        }
        let n =
            u32::from_le_bytes(bytes[MAGIC.len()..MAGIC.len() + 4].try_into().unwrap()) as usize;
        let p = u32::from_le_bytes(bytes[MAGIC.len() + 4..start].try_into().unwrap()) as usize;
        let end = start
            .checked_add(n)
            .and_then(|v| v.checked_add(p))
            .ok_or_else(|| invalid("RPG bundle overflow"))?;
        if n == 0 || n > MAX_RECIPE || p == 0 || end >= bytes.len() {
            return Err(invalid("RPG resource bundle section bounds"));
        }
        let receipt: Receipt = serde_json::from_slice(&bytes[start..start + n]).map_err(invalid)?;
        if serde_json::to_vec(&receipt).map_err(invalid)? != bytes[start..start + n] {
            return Err(invalid("Canonical RPG image receipt required"));
        }
        let b = Self::new(
            &bytes[start + n..end],
            Built {
                receipt,
                bytes: bytes[end..].into(),
            },
        )?;
        if b.bytes()? != bytes {
            return Err(invalid("Canonical RPG resource bundle required"));
        }
        Ok(b)
    }
    pub fn registration_payload(&self, runtime_sha256: &str) -> io::Result<Vec<u8>> {
        if !crate::compiler::rpg_descriptor::sha256_text(runtime_sha256) {
            return Err(invalid("Reviewed runtime digest required"));
        }
        let h = serde_json::to_vec(
            &serde_json::json!({"image":self.receipt,"runtime_sha256":runtime_sha256}),
        )
        .map_err(invalid)?;
        let mut b = b"L400RPGRESOURCEIMAGE1\n".to_vec();
        b.extend((h.len() as u32).to_le_bytes());
        b.extend(h);
        b.extend(self.package.bytes());
        Ok(b)
    }
}
