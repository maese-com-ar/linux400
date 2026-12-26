//! Own ABI3 COBOL resource object/image construction; never initializes libcob.
use super::*;
use crate::compiler::rpg_descriptor::sha256_text as sha;
use crate::compiler::service::image::{DISPOSE, INIT, Plan as ImagePlan, Requirements};
use crate::service::activation::binder::{cobol, imports::resources as resource};
use std::fmt::Write as _;
use std::{collections::BTreeSet, path::PathBuf};
const MAGIC: &[u8] = b"L400COBRPKG1";
const BUNDLE: &[u8] = b"L400COBRIMAGE1";
pub const ABI: &str = "l400-cobol-resource-image-v1";
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImportBinding {
    pub alias: String,
    pub prefix: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub config_version: u32,
    pub language: String,
    pub requirements: resource::Requirements,
    pub descriptor: Descriptor,
    pub profile: Profile,
    pub bindings: CobolBindings,
    pub imports: Vec<ImportBinding>,
}
impl Config {
    pub fn bytes(&self) -> io::Result<Vec<u8>> {
        self.state()?;
        let b = serde_json::to_vec(self).map_err(invalid)?;
        if b.len() > MAX_RECIPE {
            return Err(invalid("COBOL resources config maximum128KiB"));
        }
        Ok(b)
    }
    pub fn state(&self) -> io::Result<cobol::StateLayout> {
        self.descriptor.validate().map_err(invalid)?;
        self.profile.bytes().map_err(invalid)?;
        self.requirements.validate().map_err(invalid)?;
        if self.config_version != 1
            || self.language != "cobol"
            || self.profile.profile_version != 2
            || self.profile.context != resource::CONTEXT
        {
            return Err(invalid(
                "COBOL resources config1/profile2 required; ABI2 separate",
            ));
        }
        let state = self.bindings.state()?;
        if self.descriptor.descriptor_version != 3
            || self.bindings.exports.len() != self.descriptor.exports.len()
            || self.imports.len() != self.profile.imports.len()
        {
            return Err(invalid("Resource COBOL ordered tables/version"));
        }
        let mut prefixes = BTreeSet::from([self.bindings.state_prefix.clone()]);
        let mut stems = BTreeSet::from(["state".to_owned()]);
        let mut modules = BTreeSet::new();
        for (spec, e) in self.bindings.exports.iter().zip(&self.descriptor.exports) {
            if spec.name != e.name
                || !prefixes.insert(spec.prefix.clone())
                || !stems.insert(stem(&spec.prefix))
                || !modules.insert(spec.module.clone())
            {
                return Err(invalid("Resource COBOL export/prefix/module association"));
            }
            cobol::FrameLayout::new(e.clone())
                .and_then(|f| f.resources_sources(&spec.prefix, &spec.module, &state))
                .map_err(invalid)?;
        }
        for (spec, i) in self.imports.iter().zip(&self.profile.imports) {
            if spec.alias != i.alias
                || !prefixes.insert(spec.prefix.clone())
                || !stems.insert(stem(&spec.prefix))
            {
                return Err(invalid("Resource COBOL import/prefix association"));
            }
            i.cobol_resources_copybooks(&spec.prefix).map_err(invalid)?;
        }
        Ok(state)
    }
}
fn stem(prefix: &str) -> String {
    prefix.to_ascii_lowercase().replace('-', "_")
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Recipe {
    version: u32,
    producer: String,
    source_sha256: String,
    module_sha256: String,
    plan: Config,
}
pub struct Package {
    bytes: Vec<u8>,
    recipe: Recipe,
    module: Vec<u8>,
}
impl Package {
    pub fn encode(plan: &Config, module: &[u8], source_sha256: &str) -> io::Result<Vec<u8>> {
        let recipe = Recipe {
            version: 1,
            producer: format!("cob400c-{}-resources1", env!("CARGO_PKG_VERSION")),
            source_sha256: source_sha256.into(),
            module_sha256: crate::spool::digest(module),
            plan: plan.clone(),
        };
        let header = serde_json::to_vec(&recipe).map_err(invalid)?;
        if header.len() > MAX_RECIPE {
            return Err(invalid("COBOL resource recipe maximum128KiB"));
        }
        let mut data = MAGIC.to_vec();
        data.extend((header.len() as u32).to_le_bytes());
        data.extend(header);
        data.extend(module);
        let bytes = Artifact::encode(&plan.descriptor, &data).map_err(invalid)?;
        Self::decode(&bytes)?;
        Ok(bytes)
    }
    pub fn decode(bytes: &[u8]) -> io::Result<Self> {
        let a = Artifact::decode(bytes).map_err(invalid)?;
        let data = a.payload();
        let start = MAGIC.len() + 4;
        if data.len() < start || !data.starts_with(MAGIC) {
            return Err(invalid("Not a resource COBOL native package"));
        }
        let n = u32::from_le_bytes(data[MAGIC.len()..start].try_into().unwrap()) as usize;
        if n == 0 || n > MAX_RECIPE || n >= data.len() - start {
            return Err(invalid("Resource COBOL recipe bounds"));
        }
        let recipe: Recipe = serde_json::from_slice(&data[start..start + n]).map_err(invalid)?;
        recipe.plan.state()?;
        let module = data[start + n..].to_vec();
        let symbols = recipe
            .plan
            .descriptor
            .exports
            .iter()
            .map(|e| e.native_symbol.clone())
            .chain(
                recipe
                    .plan
                    .bindings
                    .exports
                    .iter()
                    .map(|e| e.module.clone()),
            )
            .collect::<Vec<_>>();
        super::elf::validate(&module, &symbols)?;
        if recipe.version != 1
            || recipe.producer != format!("cob400c-{}-resources1", env!("CARGO_PKG_VERSION"))
            || !sha(&recipe.source_sha256)
            || recipe.module_sha256 != crate::spool::digest(&module)
            || !super::super::super::native_elf(
                &module,
                super::super::super::NativeArtifact::Module,
            )
            || a.descriptor() != &recipe.plan.descriptor
            || serde_json::to_vec(&recipe).map_err(invalid)? != data[start..start + n]
            || Artifact::encode(a.descriptor(), data).map_err(invalid)? != bytes
        {
            return Err(invalid(
                "Resource COBOL native recipe/integrity/canonical form",
            ));
        }
        Ok(Self {
            bytes: bytes.into(),
            recipe,
            module,
        })
    }
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    pub fn validate_against(&self, expected: &Config) -> io::Result<()> {
        expected.state()?;
        if self.plan() != expected {
            return Err(invalid("Expected COBOL resources configuration differs"));
        }
        Ok(())
    }
    pub fn report(&self) -> serde_json::Value {
        serde_json::json!({"report_version":1,"language":"cobol","kind":"resource-package","native_abi":3,"config":self.plan(),"artifact_sha256":crate::spool::digest(self.bytes()),"artifact_bytes":self.bytes().len(),"source_sha256":self.recipe.source_sha256,"module_sha256":self.recipe.module_sha256,"required_symbols":self.plan().descriptor.exports.iter().map(|e|e.native_symbol.clone()).chain(self.plan().bindings.exports.iter().map(|e|e.module.clone())).collect::<Vec<_>>(),"inspection_only":true,"provenance_verified":false,"resources_resolved":false,"module_executed":false,"runtime_activated":false})
    }
    pub fn module(&self) -> &[u8] {
        &self.module
    }
    pub fn plan(&self) -> &Config {
        &self.recipe.plan
    }
}
fn fresh_workspace(private: &Path) -> io::Result<()> {
    let m = fs::symlink_metadata(private)?;
    if !private.is_absolute()
        || !m.is_dir()
        || private.canonicalize()? != private
        || m.uid() != unsafe { libc::geteuid() }
        || fs::read_dir(private)?.next().is_some()
    {
        return Err(invalid(
            "Fresh owned canonical resource COBOL workspace required",
        ));
    }
    Ok(())
}
/// Own reviewed IS INITIAL source/modules are an explicit host association, not
/// inferred by parsing arbitrary COBOL. Build emits but never executes them.
pub fn compile(
    input: &Path,
    config: &Path,
    private: &Path,
    cobc: &Path,
    includes: &[PathBuf],
) -> io::Result<Vec<u8>> {
    let plan: Config = serde_json::from_slice(&read(config, MAX_RECIPE)?).map_err(invalid)?;
    compile_config(&plan, input, private, cobc, includes)
}
/// Compile a validated resource config directly; no staging/config side effects
/// outside the exclusive fresh workspace and no activation.
pub fn compile_config(
    plan: &Config,
    input: &Path,
    private: &Path,
    cobc: &Path,
    includes: &[PathBuf],
) -> io::Result<Vec<u8>> {
    fresh_workspace(private)?;
    let state = plan.state()?;
    let source = read(input, 65536)?;
    write_new(&private.join("resources-input.cob"), &source)?;
    let books = state
        .copybooks(&plan.bindings.state_prefix)
        .map_err(invalid)?;
    for (s, t) in [
        ("record.cpy", books.record),
        ("storage.cpy", books.storage),
        ("procedures.cpy", books.procedures),
    ] {
        write_new(&private.join(format!("state.{s}")), t.as_bytes())?;
    }
    for (n, b) in [
        (
            "l400_service_v1.h",
            include_bytes!("../../../../include/l400_service_v1.h").as_slice(),
        ),
        (
            "l400_service_resources_v1.h",
            include_bytes!("../../../../include/l400_service_resources_v1.h").as_slice(),
        ),
        (
            "l400_service_cobol_resources_v1.h",
            include_bytes!("../../../../include/l400_service_cobol_resources_v1.h").as_slice(),
        ),
        (
            "l400_format_v1.h",
            include_bytes!("../../../../../format_bindings/include/l400_format_v1.h").as_slice(),
        ),
    ] {
        write_new(&private.join(n), b)?;
    }
    let mut objects = vec![];
    for (e, spec) in plan.descriptor.exports.iter().zip(&plan.bindings.exports) {
        let generated = cobol::FrameLayout::new(e.clone())
            .and_then(|f| f.resources_sources(&spec.prefix, &spec.module, &state))
            .map_err(invalid)?;
        let stem = stem(&spec.prefix);
        for (suffix, text) in [
            ("record.cpy", generated.record),
            ("storage.cpy", generated.storage),
            ("procedures.cpy", generated.procedures),
            ("args.h", generated.args_header),
            ("service.h", generated.service_header),
            ("shim.c", generated.shim),
        ] {
            write_new(&private.join(format!("{stem}.{suffix}")), text.as_bytes())?;
        }
        let object = private.join(format!("{stem}.o"));
        if !Command::new("cc")
            .args([
                "-c", "-fPIC", "-std=c11", "-Wall", "-Wextra", "-Werror", "-I",
            ])
            .arg(private)
            .arg(private.join(format!("{stem}.shim.c")))
            .arg("-o")
            .arg(&object)
            .status()?
            .success()
        {
            return Err(invalid("Resource COBOL shim compilation failed"));
        }
        objects.push(object);
    }
    for (spec, i) in plan.imports.iter().zip(&plan.profile.imports) {
        let b = i.cobol_resources_copybooks(&spec.prefix).map_err(invalid)?;
        for (suffix, text) in [
            ("record.cpy", b.record),
            ("storage.cpy", b.storage),
            ("procedures.cpy", b.procedures),
        ] {
            write_new(
                &private.join(format!("{}.{suffix}", stem(&spec.prefix))),
                text.as_bytes(),
            )?;
        }
    }
    let native = private.join("cobol.o");
    let mut command = Command::new(cobc);
    command
        .args([
            "-free", "-Wall", "-Wextra", "-Werror", "-c", "-A", "-fPIC", "-I",
        ])
        .arg(private);
    for include in includes {
        command.arg("-I").arg(include.canonicalize()?);
    }
    if !command
        .arg(private.join("resources-input.cob"))
        .arg("-o")
        .arg(&native)
        .status()?
        .success()
    {
        return Err(invalid("Borrowed GnuCOBOL compilation failed"));
    }
    objects.push(native);
    let bound = private.join("resources-bound.o");
    let mut ld = Command::new("ld");
    ld.arg("-r").args(&objects).arg("-o").arg(&bound);
    for s in plan
        .descriptor
        .exports
        .iter()
        .map(|e| e.native_symbol.as_str())
        .chain(plan.bindings.exports.iter().map(|e| e.module.as_str()))
    {
        ld.arg(format!("--require-defined={s}"));
    }
    if !ld.status()?.success() {
        return Err(invalid("Resource COBOL shim/module definition missing"));
    }
    Package::encode(
        plan,
        &super::super::super::read_native_module(&bound)?,
        &crate::spool::digest(&source),
    )
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub abi: String,
    pub config: Config,
    pub package_sha256: String,
    pub module_sha256: String,
    pub plan: ImagePlan,
    pub requirements: Requirements,
}
impl Manifest {
    pub fn from_package(bytes: &[u8], requirements: Requirements) -> io::Result<Self> {
        let p = Package::decode(bytes)?;
        let state = p.plan().state()?;
        let m = Self {
            abi: ABI.into(),
            config: p.plan().clone(),
            package_sha256: crate::spool::digest(bytes),
            module_sha256: p.recipe.module_sha256,
            plan: ImagePlan {
                state_bytes: state.initial().len() as u32,
                state_alignment: 1,
            },
            requirements,
        };
        m.bytes()?;
        Ok(m)
    }
    pub fn bytes(&self) -> io::Result<Vec<u8>> {
        self.config.state()?;
        self.plan.validate()?;
        self.requirements.validate()?;
        if self.abi != ABI
            || self.config.descriptor.descriptor_version != 3
            || self.plan.state_bytes as usize != self.config.state()?.initial().len()
            || self.plan.state_alignment != 1
            || !sha(&self.package_sha256)
            || !sha(&self.module_sha256)
        {
            return Err(invalid("Resource COBOL manifest profile/digests"));
        }
        serde_json::to_vec(self).map_err(invalid)
    }
    pub fn symbols(&self) -> Vec<String> {
        std::iter::once(INIT.into())
            .chain(std::iter::once(DISPOSE.into()))
            .chain(
                (0..self.config.descriptor.exports.len())
                    .map(|i| format!("l400_cobol_resources_export_{i}")),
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
            return Err(invalid("Resource COBOL image digest"));
        }
        Ok(())
    }
}
pub struct Built {
    pub bytes: Vec<u8>,
    pub receipt: Receipt,
}
pub fn build(package: &[u8], private: &Path) -> io::Result<Built> {
    fresh_workspace(private)?;
    let p = Package::decode(package)?;
    let initial = p.plan().state()?.initial().to_vec();
    write_new(&private.join("provider.o"), p.module())?;
    for (name, bytes) in [
        (
            "l400_service_v1.h",
            include_bytes!("../../../../include/l400_service_v1.h").as_slice(),
        ),
        (
            "l400_service_resources_v1.h",
            include_bytes!("../../../../include/l400_service_resources_v1.h").as_slice(),
        ),
        (
            "l400_service_cobol_resources_v1.h",
            include_bytes!("../../../../include/l400_service_cobol_resources_v1.h").as_slice(),
        ),
    ] {
        write_new(&private.join(name), bytes)?;
    }
    let mut manifest = Manifest::from_package(
        package,
        Requirements {
            needed: vec![],
            imports: vec![],
            weak_imports: vec![],
        },
    )?;
    for pass in 0..2 {
        let mut source = String::from(
            "#include \"l400_service_cobol_resources_v1.h\"\n__attribute__((used,section(\".l400.service\"))) static const unsigned char metadata[]={",
        );
        for b in manifest.bytes()? {
            write!(source, "{b},").unwrap();
        }
        source.push_str("};\nstatic const unsigned char initial[]={");
        for b in &initial {
            write!(source, "{b},").unwrap();
        }
        source.push_str("};\n");
        writeln!(source,"uint32_t {INIT}(void *raw,uint32_t n){{if(!raw||n!=sizeof(initial))return 7;unsigned char *p=raw;for(uint32_t i=0;i<n;i++)p[i]=initial[i];return 0;}}\nuint32_t {DISPOSE}(void *raw,uint32_t n){{if(!raw||n!=sizeof(initial))return 7;unsigned char *p=raw;for(uint32_t i=0;i<n;i++)p[i]=0;return 0;}}").unwrap();
        source.push_str(
            &include_str!("../borrowed/cobol_bridge.inc")
                .replace("_borrowed_", "_resources_")
                .replace("!=2u", "!=3u"),
        );
        for (i, e) in manifest.config.descriptor.exports.iter().enumerate() {
            writeln!(source,"extern uint32_t {}(void*,const l400_service_call_v1*,const l400_service_cobol_resources_host_v1*);uint32_t l400_cobol_resources_export_{i}(void *raw,const l400_service_call_v1 *call,const l400_service_cobol_resources_host_v1 *host){{const l400_service_cobol_resources_state_v1 *s=raw;if(!s||!s->data||s->length!={}u||!host||host->abi_version!=3u)return 7;return {}(raw,call,host);}}",e.native_symbol,initial.len(),e.native_symbol).unwrap();
        }
        fs::write(private.join("managed-shim.c"), source)?;
        if !Command::new("cc")
            .current_dir(private)
            .args([
                "-c",
                "-fPIC",
                "-ffreestanding",
                "-fno-builtin",
                "-std=c11",
                "-Wall",
                "-Wextra",
                "-Werror",
                "managed-shim.c",
                "-o",
                "managed-shim.o",
            ])
            .status()?
            .success()
        {
            return Err(invalid("Resource COBOL image shim compilation failed"));
        }
        fs::write(
            private.join("exports.map"),
            format!(
                "{{ global: {}; local: *; }};",
                manifest.symbols().join("; ")
            ),
        )?;
        let mut ld = Command::new("ld");
        ld.current_dir(private).args([
            "-shared",
            "-Bsymbolic",
            "-z",
            "noexecstack",
            "--version-script",
            "exports.map",
            "provider.o",
            "managed-shim.o",
            "-o",
            "managed.so",
        ]);
        for s in manifest.symbols() {
            ld.arg(format!("--require-defined={s}"));
        }
        if !ld.status()?.success() {
            return Err(invalid("Resource COBOL image link failed"));
        }
        let bytes = read(
            &private.join("managed.so"),
            crate::compiler::MAX_NATIVE_MODULE,
        )?;
        let req = crate::service::activation::binder::image::managed_requirements(&bytes)
            .map_err(invalid)?;
        if pass == 0 {
            manifest.requirements = req;
        } else {
            if req != manifest.requirements {
                return Err(invalid(
                    "Resource COBOL runtime closure changed across metadata binding",
                ));
            }
            crate::service::activation::binder::image::resources::cobol::validate_image(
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
            != Manifest::from_package(package, built.receipt.manifest.requirements.clone())?
            || built.receipt.image_sha256 != crate::spool::digest(&built.bytes)
        {
            return Err(invalid("Resource COBOL package/image differs"));
        }
        crate::service::activation::binder::image::resources::cobol::validate_image(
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
        let header = serde_json::to_vec(&self.receipt).map_err(invalid)?;
        let total = BUNDLE.len() + 8 + header.len() + self.package.bytes().len() + self.image.len();
        if total > crate::compiler::MAX_NATIVE_MODULE {
            return Err(invalid("Resource COBOL bundle maximum16MiB"));
        }
        let mut bytes = BUNDLE.to_vec();
        bytes.extend((header.len() as u32).to_le_bytes());
        bytes.extend((self.package.bytes().len() as u32).to_le_bytes());
        bytes.extend(header);
        bytes.extend(self.package.bytes());
        bytes.extend(&self.image);
        Ok(bytes)
    }
    pub fn decode(bytes: &[u8]) -> io::Result<Self> {
        let start = BUNDLE.len() + 8;
        if bytes.len() > crate::compiler::MAX_NATIVE_MODULE
            || bytes.len() < start
            || !bytes.starts_with(BUNDLE)
        {
            return Err(invalid("Resource COBOL bundle framing"));
        }
        let n = u32::from_le_bytes(bytes[start - 8..start - 4].try_into().unwrap()) as usize;
        let p = u32::from_le_bytes(bytes[start - 4..start].try_into().unwrap()) as usize;
        let end = start
            .checked_add(n)
            .and_then(|v| v.checked_add(p))
            .ok_or_else(|| invalid("Resource COBOL bundle overflow"))?;
        if n == 0 || n > MAX_RECIPE || p == 0 || end >= bytes.len() {
            return Err(invalid("Resource COBOL bundle bounds"));
        }
        let receipt: Receipt = serde_json::from_slice(&bytes[start..start + n]).map_err(invalid)?;
        let b = Self::new(
            &bytes[start + n..end],
            Built {
                receipt,
                bytes: bytes[end..].into(),
            },
        )?;
        if b.bytes()? != bytes {
            return Err(invalid("Canonical resource COBOL bundle required"));
        }
        Ok(b)
    }
    pub fn registration_payload(
        &self,
        runtime_sha256: &str,
        generation: u64,
    ) -> io::Result<Vec<u8>> {
        if !sha(runtime_sha256) || generation == 0 {
            return Err(invalid("Resource COBOL runtime/generation pins"));
        }
        let header=serde_json::to_vec(&serde_json::json!({"image":self.receipt,"runtime_sha256":runtime_sha256,"cobol_generation":generation})).map_err(invalid)?;
        let mut bytes = b"L400COBRESOURCEIMAGE1\n".to_vec();
        bytes.extend((header.len() as u32).to_le_bytes());
        bytes.extend(header);
        bytes.extend(self.package.bytes());
        Ok(bytes)
    }
}
