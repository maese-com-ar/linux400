//! RPG-FREE1 profile3 producer. Existing frontend -> Rust -> native relocatable
//! object package. No module loading, C ABI cast, installation or new toolchain.
use super::super::{borrowed::native::Tables, image::RpgImageTools};
use super::*;
use l400_rpg_frontend::{native::service::Signature, service_producer::BorrowedProgram};
const MAGIC: &[u8] = b"L400RPGRPKG1";
pub mod image;
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub config_version: u32,
    pub language: String,
    pub descriptor: Descriptor,
    pub profile: Profile,
    pub requirements: resource::Requirements,
}
impl Config {
    pub fn validate(&self) -> io::Result<()> {
        self.descriptor.validate().map_err(invalid)?;
        self.profile.bytes().map_err(invalid)?;
        self.requirements.validate().map_err(invalid)?;
        if self.config_version != 1
            || self.language != "rpg"
            || self.descriptor.descriptor_version != 3
            || self.profile.profile_version != 2
            || self.profile.context != resource::CONTEXT
        {
            return Err(invalid(
                "RPG resource config1/descriptor3/profile2 required; C/ABI2 separate",
            ));
        }
        Ok(())
    }
    pub fn decode(bytes: &[u8]) -> io::Result<Self> {
        if bytes.is_empty() || bytes.len() > MAX_RECIPE {
            return Err(invalid("RPG resource config maximum128KiB"));
        }
        let c: Self = serde_json::from_slice(bytes).map_err(invalid)?;
        c.bytes()?;
        Ok(c)
    }
    pub fn bytes(&self) -> io::Result<Vec<u8>> {
        self.validate()?;
        let b = serde_json::to_vec(self).map_err(invalid)?;
        if b.len() > MAX_RECIPE {
            return Err(invalid("RPG resource config maximum128KiB"));
        }
        Ok(b)
    }
}
pub struct Emission {
    pub rust: String,
    pub tables: Tables,
    pub exports: Vec<Signature>,
    pub imports: Vec<Signature>,
}
pub fn prepare(config: &Config, source: &str) -> io::Result<Emission> {
    config.bytes()?;
    if source.is_empty() || source.len() > 65536 {
        return Err(invalid("RPG resource source maximum64KiB"));
    }
    let program = BorrowedProgram::compile(source).map_err(invalid)?;
    let names = config
        .descriptor
        .exports
        .iter()
        .map(|e| e.name.as_str())
        .collect::<Vec<_>>();
    let exports = program.signatures(&names).map_err(invalid)?;
    let imports = program.imports();
    let tables = Tables::from_signatures(&exports, &imports);
    let (expected_exports, expected_imports) =
        tables.resource_signatures(&config.descriptor, &config.profile)?;
    if expected_exports != exports || expected_imports != imports {
        return Err(invalid(
            "RPG source export/import signatures differ from resource configuration",
        ));
    }
    Ok(Emission {
        rust: program.emit_rust_module(&names).map_err(invalid)?,
        tables,
        exports,
        imports,
    })
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Recipe {
    recipe_version: u32,
    producer: String,
    config: Config,
    tables: Tables,
    source_sha256: String,
    emitted_sha256: String,
    frontend_sha256: String,
    rustc_version_sha256: String,
    module_sha256: String,
    prefix: String,
}
fn prefix(r: &Recipe) -> io::Result<String> {
    Ok(format!(
        "l400_rpg_resources_{}",
        &crate::spool::digest(
            &serde_json::to_vec(&(
                r.recipe_version,
                &r.producer,
                &r.config,
                &r.tables,
                &r.source_sha256,
                &r.emitted_sha256,
                &r.frontend_sha256,
                &r.rustc_version_sha256
            ))
            .map_err(invalid)?
        )[..40]
    ))
}
pub struct Package {
    recipe: Recipe,
    module: Vec<u8>,
    bytes: Vec<u8>,
}
impl Package {
    fn encode(mut recipe: Recipe, module: &[u8]) -> io::Result<Vec<u8>> {
        recipe.module_sha256 = crate::spool::digest(module);
        let h = serde_json::to_vec(&recipe).map_err(invalid)?;
        if h.len() > MAX_RECIPE {
            return Err(invalid("RPG resource recipe maximum128KiB"));
        }
        let mut payload = MAGIC.to_vec();
        payload.extend((h.len() as u32).to_le_bytes());
        payload.extend(h);
        payload.extend(module);
        let b = Artifact::encode(&recipe.config.descriptor, &payload).map_err(invalid)?;
        Self::decode(&b)?;
        Ok(b)
    }
    pub fn decode(bytes: &[u8]) -> io::Result<Self> {
        let a = Artifact::decode(bytes).map_err(invalid)?;
        let data = a.payload();
        let start = MAGIC.len() + 4;
        if data.len() < start || !data.starts_with(MAGIC) {
            return Err(invalid("Not an RPG resource native module package"));
        }
        let n = u32::from_le_bytes(data[MAGIC.len()..start].try_into().unwrap()) as usize;
        if n == 0 || n > MAX_RECIPE || n >= data.len() - start {
            return Err(invalid("RPG resource recipe bounds"));
        }
        let recipe: Recipe = serde_json::from_slice(&data[start..start + n]).map_err(invalid)?;
        recipe.config.bytes()?;
        recipe
            .tables
            .resource_signatures(&recipe.config.descriptor, &recipe.config.profile)?;
        let module = &data[start + n..];
        if recipe.recipe_version != 1
            || recipe.producer != format!("rpg-free1-{}-resources1", env!("CARGO_PKG_VERSION"))
            || recipe.config.descriptor != *a.descriptor()
            || [
                &recipe.source_sha256,
                &recipe.emitted_sha256,
                &recipe.frontend_sha256,
                &recipe.rustc_version_sha256,
            ]
            .iter()
            .any(|s| !crate::compiler::rpg_descriptor::sha256_text(s))
            || recipe.prefix != prefix(&recipe)?
            || recipe.module_sha256 != crate::spool::digest(module)
            || serde_json::to_vec(&recipe).map_err(invalid)? != data[start..start + n]
            || Artifact::encode(a.descriptor(), data).map_err(invalid)? != bytes
        {
            return Err(invalid(
                "RPG resource package contract/integrity/canonical form",
            ));
        }
        let symbols = ["create", "exports", "imports"].map(|s| format!("{}_{s}", recipe.prefix));
        super::elf::validate(module, &symbols)?;
        Ok(Self {
            recipe,
            module: module.into(),
            bytes: bytes.into(),
        })
    }
    pub fn config(&self) -> &Config {
        &self.recipe.config
    }
    pub fn tables(&self) -> &Tables {
        &self.recipe.tables
    }
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    pub fn module(&self) -> &[u8] {
        &self.module
    }
    pub fn validate_against(&self, expected: &Config) -> io::Result<()> {
        expected.bytes()?;
        if self.config() != expected {
            return Err(invalid("RPG resource package differs from expected config"));
        }
        Ok(())
    }
    pub fn verify_source(&self, source: &str, emitted: &str) -> io::Result<()> {
        let prepared = prepare(self.config(), source)?;
        if self.recipe.source_sha256 != crate::spool::digest(source.as_bytes())
            || self.recipe.emitted_sha256 != crate::spool::digest(emitted.as_bytes())
            || prepared.rust != emitted
            || prepared.tables != self.recipe.tables
        {
            return Err(invalid(
                "RPG resource source/emission/passing association differs",
            ));
        }
        Ok(())
    }
    pub fn report(&self) -> serde_json::Value {
        serde_json::json!({"kind":"rpg-resource-native-module","language":"RPG-FREE1","descriptor_version":3,"config":self.config(),"tables":self.tables(),"artifact_sha256":crate::spool::digest(&self.bytes),"module_sha256":self.recipe.module_sha256,"source_sha256":self.recipe.source_sha256,"emitted_sha256":self.recipe.emitted_sha256,"frontend_sha256":self.recipe.frontend_sha256,"rustc_version_sha256":self.recipe.rustc_version_sha256,"module_executed":false,"C_ABI3_entry":false,"resources_resolved":false,"provenance_verified":false,"runtime_installed":false})
    }
}
/// Compile only with the exact matching, already built frontend rlib and host
/// Rustc. Returns construction data; no module loading or program execution.
pub fn compile(
    config: &Config,
    input: &Path,
    private: &Path,
    tools: &RpgImageTools<'_>,
) -> io::Result<Vec<u8>> {
    let source = read(input, 65536)?;
    let source = std::str::from_utf8(&source).map_err(invalid)?;
    let emission = prepare(config, source)?;
    let m = fs::symlink_metadata(private)?;
    if !private.is_absolute()
        || private.canonicalize()? != private
        || !m.is_dir()
        || m.uid() != unsafe { libc::geteuid() }
        || fs::read_dir(private)?.next().is_some()
    {
        return Err(invalid(
            "Fresh owned canonical RPG resource build directory required",
        ));
    }
    let frontend = tools.frontend.canonicalize()?;
    let dependencies = tools.dependencies.canonicalize()?;
    if fs::metadata(&frontend)?.len() > 512 * 1024 * 1024
        || frontend.extension().is_none_or(|e| e != "rlib")
        || !dependencies.is_dir()
        || crate::storage::file_checksum(&frontend).map_err(invalid)? != tools.frontend_sha256
    {
        return Err(invalid(
            "Exact existing RPG frontend rlib/hash/dependencies required",
        ));
    }
    let version = Command::new(tools.rustc).arg("-Vv").output()?;
    if !version.status.success() || version.stdout.len() > 8192 {
        return Err(invalid("Existing Rustc version query failed"));
    }
    let mut recipe = Recipe {
        recipe_version: 1,
        producer: format!("rpg-free1-{}-resources1", env!("CARGO_PKG_VERSION")),
        config: config.clone(),
        tables: emission.tables,
        source_sha256: crate::spool::digest(source.as_bytes()),
        emitted_sha256: crate::spool::digest(emission.rust.as_bytes()),
        frontend_sha256: tools.frontend_sha256.into(),
        rustc_version_sha256: crate::spool::digest(&version.stdout),
        module_sha256: String::new(),
        prefix: String::new(),
    };
    recipe.prefix = prefix(&recipe)?;
    let mut rust = emission.rust;
    let p = &recipe.prefix;
    rust.push_str(&format!("\n#[unsafe(no_mangle)] pub fn {p}_create()->Result<l400_rpg_frontend::native::service::ErasedBorrowedService,l400_rpg_frontend::Diagnostic>{{l400_rpg_frontend::native::service::ErasedBorrowedService::create::<Service>()}}\n#[unsafe(no_mangle)] pub fn {p}_exports()->Vec<l400_rpg_frontend::native::service::Signature>{{<Service as l400_rpg_frontend::native::service::BorrowedService>::signatures()}}\n#[unsafe(no_mangle)] pub fn {p}_imports()->Vec<l400_rpg_frontend::native::service::Signature>{{<Service as l400_rpg_frontend::native::service::BorrowedService>::imports()}}\n"));
    write_new(&private.join("service.rs"), rust.as_bytes())?;
    if !Command::new(tools.rustc)
        .args([
            "--edition=2024",
            "--crate-type=lib",
            "--emit=obj",
            "--crate-name",
            "l400_own_rpg_resources",
            "-C",
            "opt-level=1",
            "-C",
            "panic=unwind",
            "-C",
            "debuginfo=0",
            "--extern",
        ])
        .arg(format!("l400_rpg_frontend={}", frontend.display()))
        .arg("-L")
        .arg(format!("dependency={}", dependencies.display()))
        .arg(private.join("service.rs"))
        .arg("-o")
        .arg(private.join("service.o"))
        .status()?
        .success()
    {
        return Err(invalid("Native RPG resource object compilation failed"));
    }
    Package::encode(
        recipe,
        &crate::compiler::read_native_module(&private.join("service.o"))?,
    )
}
