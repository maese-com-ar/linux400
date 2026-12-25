//! Native own borrowed RPG/Rust construction and managed image, no installed entry.
use super::*;
use crate::service::activation::binder::{Export, Mode, Scalar, rpg};
use image::{Plan as ImagePlan, Requirements, RpgImageTools};
use l400_rpg_frontend::{
    native::{
        Kind,
        service::{Parameter, Passing, Signature},
    },
    service_producer::BorrowedProgram,
};
const MAGIC: &[u8] = b"L400NATIVEBPKG1";
const BUNDLE: &[u8] = b"L400NATIVEBIMAGE1";
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Producer {
    Rpg,
    Rust,
}
impl Producer {
    pub fn language(self) -> &'static str {
        match self {
            Self::Rpg => "rpg",
            Self::Rust => "rust",
        }
    }
    pub fn abi(self) -> &'static str {
        match self {
            Self::Rpg => "l400-rpg-borrowed-image-v1",
            Self::Rust => "l400-rust-borrowed-image-v1",
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub descriptor: Descriptor,
    pub profile: Profile,
}
/// Own Rust source declares `Service: BorrowedService`. Tables are explicit;
/// the image checks the source's actual signatures before constructing state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RustPlan {
    pub plan: Plan,
    pub tables: Tables,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tables {
    pub passing: Vec<Vec<String>>,
    pub import_passing: Vec<Vec<String>>,
}
fn modes(signatures: &[Signature]) -> Vec<Vec<String>> {
    signatures
        .iter()
        .map(|s| {
            s.parameters
                .iter()
                .map(|p| {
                    match p.passing {
                        Passing::Value => "value",
                        Passing::Const => "const",
                        Passing::Reference => "reference",
                    }
                    .into()
                })
                .collect()
        })
        .collect()
}
fn signature(e: &Export, modes: &[String]) -> io::Result<Signature> {
    if e.parameters.len() != modes.len() {
        return Err(invalid("Native borrowed passing table length"));
    }
    let kind = |s: &Scalar| match *s {
        Scalar::Character { length } => Kind::Character(length as usize),
        Scalar::Decimal { precision, scale } => Kind::Packed(precision, scale),
        Scalar::Indicator => Kind::Indicator,
        Scalar::Int16 => Kind::Integer16,
    };
    let parameters = e
        .parameters
        .iter()
        .zip(modes)
        .map(|(p, m)| {
            Ok(Parameter {
                name: p.name.clone(),
                kind: kind(&p.scalar),
                passing: match (m.as_str(), p.mode) {
                    ("value", Mode::Value) => Passing::Value,
                    ("const", Mode::Value) => Passing::Const,
                    ("reference", Mode::CopyInOut) => Passing::Reference,
                    _ => return Err(invalid("Unsupported native borrowed passing mode")),
                },
            })
        })
        .collect::<io::Result<Vec<_>>>()?;
    Ok(Signature {
        name: e.name.clone(),
        parameters,
        result: e.result.as_ref().map(kind),
    })
}
impl Tables {
    pub fn from_signatures(exports: &[Signature], imports: &[Signature]) -> Self {
        Self {
            passing: modes(exports),
            import_passing: modes(imports),
        }
    }
    pub fn signatures(&self, p: &Plan) -> io::Result<(Vec<Signature>, Vec<Signature>)> {
        let (exports, imports) = self.resolve(&p.descriptor, &p.profile)?;
        rpg::borrowed::validate_tables(&p.descriptor, &p.profile, &exports, &imports)
            .map_err(invalid)?;
        Ok((exports, imports))
    }
    /// Explicit profile3 path; never relax/relabel the ABI2 validator above.
    pub fn resource_signatures(
        &self,
        d: &Descriptor,
        p: &Profile,
    ) -> io::Result<(Vec<Signature>, Vec<Signature>)> {
        let (exports, imports) = self.resolve(d, p)?;
        rpg::resources::validate_tables(d, p, &exports, &imports).map_err(invalid)?;
        Ok((exports, imports))
    }
    fn resolve(
        &self,
        descriptor: &Descriptor,
        profile: &Profile,
    ) -> io::Result<(Vec<Signature>, Vec<Signature>)> {
        if self.passing.len() != descriptor.exports.len()
            || self.import_passing.len() != profile.imports.len()
        {
            return Err(invalid("Native borrowed ordered table lengths"));
        }
        let exports = descriptor
            .exports
            .iter()
            .zip(&self.passing)
            .map(|(e, m)| signature(e, m))
            .collect::<io::Result<Vec<_>>>()?;
        let imports = profile
            .imports
            .iter()
            .zip(&self.import_passing)
            .map(|(i, m)| {
                let mut e = i.export.clone();
                e.name = i.alias.clone();
                signature(&e, m)
            })
            .collect::<io::Result<Vec<_>>>()?;
        Ok((exports, imports))
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Recipe {
    version: u32,
    producer: Producer,
    source_sha256: String,
    emitted_sha256: String,
    frontend_sha256: String,
    module_sha256: String,
    prefix: String,
    plan: Plan,
    tables: Tables,
}
fn prefix(r: &Recipe) -> io::Result<String> {
    Ok(format!(
        "l400_borrowed_{}",
        &crate::spool::digest(
            &serde_json::to_vec(&(
                r.version,
                r.producer,
                &r.source_sha256,
                &r.emitted_sha256,
                &r.frontend_sha256,
                &r.plan,
                &r.tables
            ))
            .map_err(invalid)?
        )[..40]
    ))
}
pub struct Package {
    bytes: Vec<u8>,
    recipe: Recipe,
    module: Vec<u8>,
}
impl Package {
    fn encode(mut recipe: Recipe, module: &[u8]) -> io::Result<Vec<u8>> {
        recipe.module_sha256 = crate::spool::digest(module);
        let header = serde_json::to_vec(&recipe).map_err(invalid)?;
        let mut data = MAGIC.to_vec();
        data.extend((header.len() as u32).to_le_bytes());
        data.extend(header);
        data.extend(module);
        let bytes = Artifact::encode(&recipe.plan.descriptor, &data).map_err(invalid)?;
        Self::decode(&bytes)?;
        Ok(bytes)
    }
    pub fn decode(bytes: &[u8]) -> io::Result<Self> {
        let a = Artifact::decode(bytes).map_err(invalid)?;
        let data = a.payload();
        let start = MAGIC.len() + 4;
        if data.len() < start || !data.starts_with(MAGIC) {
            return Err(invalid("Not a native borrowed package"));
        }
        let n = u32::from_le_bytes(data[MAGIC.len()..start].try_into().unwrap()) as usize;
        if n == 0 || n > MAX_RECIPE || n >= data.len() - start {
            return Err(invalid("Native borrowed recipe bounds"));
        }
        let recipe: Recipe = serde_json::from_slice(&data[start..start + n]).map_err(invalid)?;
        recipe.tables.signatures(&recipe.plan)?;
        let module = data[start + n..].to_vec();
        if recipe.version != 1
            || [
                &recipe.source_sha256,
                &recipe.emitted_sha256,
                &recipe.frontend_sha256,
            ]
            .iter()
            .any(|s| !sha(s))
            || recipe.prefix != prefix(&recipe)?
            || recipe.module_sha256 != crate::spool::digest(&module)
            || !super::super::super::native_elf(
                &module,
                super::super::super::NativeArtifact::Module,
            )
            || a.descriptor() != &recipe.plan.descriptor
            || serde_json::to_vec(&recipe).map_err(invalid)? != data[start..start + n]
            || Artifact::encode(a.descriptor(), data).map_err(invalid)? != bytes
        {
            return Err(invalid("Native borrowed recipe/integrity/canonical form"));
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
    pub fn module(&self) -> &[u8] {
        &self.module
    }
    pub fn plan(&self) -> &Plan {
        &self.recipe.plan
    }
    pub fn tables(&self) -> &Tables {
        &self.recipe.tables
    }
    pub fn producer(&self) -> Producer {
        self.recipe.producer
    }
}
fn fresh(private: &Path) -> io::Result<()> {
    let m = fs::symlink_metadata(private)?;
    if !private.is_absolute()
        || !m.is_dir()
        || private.canonicalize()? != private
        || m.uid() != unsafe { libc::geteuid() }
        || fs::read_dir(private)?.next().is_some()
    {
        return Err(invalid(
            "Fresh owned canonical native borrowed workspace required",
        ));
    }
    Ok(())
}
fn verify_tools(tools: &RpgImageTools<'_>) -> io::Result<()> {
    if std::fs::metadata(tools.frontend)?.len() > 512 * 1024 * 1024
        || tools
            .frontend
            .canonicalize()?
            .extension()
            .is_none_or(|e| e != "rlib")
        || !tools.dependencies.canonicalize()?.is_dir()
        || crate::storage::file_checksum(tools.frontend).map_err(invalid)? != tools.frontend_sha256
    {
        return Err(invalid(
            "Exact existing frontend rlib/hash/dependency directory required",
        ));
    }
    Ok(())
}
/// Emit a procedure-only RPG-FREE1 service with explicit DCL-PR imports. No SQL,
/// DCL-F, main body, fresh per-node budget or execution of the produced object.
pub fn compile_rpg(
    input: &Path,
    config: &Path,
    private: &Path,
    tools: &RpgImageTools<'_>,
) -> io::Result<Vec<u8>> {
    fresh(private)?;
    verify_tools(tools)?;
    let plan: Plan = serde_json::from_slice(&read(config, MAX_RECIPE)?).map_err(invalid)?;
    let source = read(input, 65536)?;
    let text = std::str::from_utf8(&source).map_err(invalid)?;
    let program = BorrowedProgram::compile(text).map_err(invalid)?;
    let names = plan
        .descriptor
        .exports
        .iter()
        .map(|e| e.name.as_str())
        .collect::<Vec<_>>();
    let signatures = program.signatures(&names).map_err(invalid)?;
    let imports = program.imports();
    let tables = Tables::from_signatures(&signatures, &imports);
    tables.signatures(&plan)?;
    let emitted = program.emit_rust_module(&names).map_err(invalid)?;
    let mut recipe = Recipe {
        version: 1,
        producer: Producer::Rpg,
        source_sha256: crate::spool::digest(&source),
        emitted_sha256: crate::spool::digest(emitted.as_bytes()),
        frontend_sha256: tools.frontend_sha256.into(),
        module_sha256: String::new(),
        prefix: String::new(),
        plan,
        tables,
    };
    recipe.prefix = prefix(&recipe)?;
    compile_emitted(recipe, emitted, private, tools)
}
/// Compile only; source/receipt hashes do not approve execution. Admission
/// separately requires review of the exact own source and its toolchain.
pub fn compile_rust(
    input: &Path,
    config: &Path,
    private: &Path,
    tools: &RpgImageTools<'_>,
) -> io::Result<Vec<u8>> {
    fresh(private)?;
    verify_tools(tools)?;
    let config: RustPlan = serde_json::from_slice(&read(config, MAX_RECIPE)?).map_err(invalid)?;
    config.tables.signatures(&config.plan)?;
    let source = read(input, 65536)?;
    let emitted = std::str::from_utf8(&source).map_err(invalid)?.to_owned();
    let mut recipe = Recipe {
        version: 1,
        producer: Producer::Rust,
        source_sha256: crate::spool::digest(&source),
        emitted_sha256: crate::spool::digest(&source),
        frontend_sha256: tools.frontend_sha256.into(),
        module_sha256: String::new(),
        prefix: String::new(),
        plan: config.plan,
        tables: config.tables,
    };
    recipe.prefix = prefix(&recipe)?;
    compile_emitted(recipe, emitted, private, tools)
}
fn compile_emitted(
    recipe: Recipe,
    mut emitted: String,
    private: &Path,
    tools: &RpgImageTools<'_>,
) -> io::Result<Vec<u8>> {
    let prefix = &recipe.prefix;
    emitted.push_str(&format!("\n#[unsafe(no_mangle)] pub fn {prefix}_create()->Result<l400_rpg_frontend::native::service::ErasedBorrowedService,l400_rpg_frontend::Diagnostic>{{l400_rpg_frontend::native::service::ErasedBorrowedService::create::<Service>()}}\n#[unsafe(no_mangle)] pub fn {prefix}_exports()->Vec<l400_rpg_frontend::native::service::Signature>{{<Service as l400_rpg_frontend::native::service::BorrowedService>::signatures()}}\n#[unsafe(no_mangle)] pub fn {prefix}_imports()->Vec<l400_rpg_frontend::native::service::Signature>{{<Service as l400_rpg_frontend::native::service::BorrowedService>::imports()}}\n"));
    write_new(&private.join("service.rs"), emitted.as_bytes())?;
    if !Command::new(tools.rustc)
        .args([
            "--edition=2024",
            "--crate-type=lib",
            "--emit=obj",
            "--crate-name",
            "l400_own_borrowed_producer",
            "-C",
            "opt-level=1",
            "-C",
            "panic=unwind",
            "-C",
            "debuginfo=0",
            "--extern",
        ])
        .arg(format!("l400_rpg_frontend={}", tools.frontend.display()))
        .arg("-L")
        .arg(format!("dependency={}", tools.dependencies.display()))
        .arg(private.join("service.rs"))
        .arg("-o")
        .arg(private.join("service.o"))
        .status()?
        .success()
    {
        return Err(invalid("Own borrowed native object compilation failed"));
    }
    let module = super::super::super::read_native_module(&private.join("service.o"))?;
    Package::encode(recipe, &module)
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub abi: String,
    pub producer: Producer,
    pub descriptor: Descriptor,
    pub profile: Profile,
    pub tables: Tables,
    pub package_sha256: String,
    pub module_sha256: String,
    pub frontend_sha256: String,
    pub plan: ImagePlan,
    pub requirements: Requirements,
}
impl Manifest {
    pub fn from_package(bytes: &[u8], requirements: Requirements) -> io::Result<Self> {
        let p = Package::decode(bytes)?;
        let m = Self {
            abi: p.producer().abi().into(),
            producer: p.producer(),
            descriptor: p.plan().descriptor.clone(),
            profile: p.plan().profile.clone(),
            tables: p.tables().clone(),
            package_sha256: crate::spool::digest(bytes),
            module_sha256: p.recipe.module_sha256,
            frontend_sha256: p.recipe.frontend_sha256,
            plan: ImagePlan {
                state_bytes: std::mem::size_of::<*mut ()>() as u32,
                state_alignment: std::mem::align_of::<*mut ()>() as u32,
            },
            requirements,
        };
        m.bytes()?;
        Ok(m)
    }
    pub fn bytes(&self) -> io::Result<Vec<u8>> {
        self.tables.signatures(&Plan {
            descriptor: self.descriptor.clone(),
            profile: self.profile.clone(),
        })?;
        self.plan.validate()?;
        self.requirements.validate()?;
        if self.abi != self.producer.abi()
            || self.plan.state_bytes as usize != std::mem::size_of::<*mut ()>()
            || self.plan.state_alignment as usize != std::mem::align_of::<*mut ()>()
            || [
                &self.package_sha256,
                &self.module_sha256,
                &self.frontend_sha256,
            ]
            .iter()
            .any(|s| !sha(s))
        {
            return Err(invalid("Native borrowed image ABI/plan/digests"));
        }
        serde_json::to_vec(self).map_err(invalid)
    }
    pub fn symbols(&self) -> Vec<String> {
        std::iter::once(image::INIT.into())
            .chain(std::iter::once(image::DISPOSE.into()))
            .chain(
                (0..self.descriptor.exports.len())
                    .map(|i| format!("l400_native_borrowed_export_{i}")),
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
            return Err(invalid("Native borrowed image digest"));
        }
        Ok(())
    }
}
pub struct Built {
    pub bytes: Vec<u8>,
    pub receipt: Receipt,
}
fn kind(k: Kind) -> String {
    match k {
        Kind::Character(n) => format!("Kind::Character({n})"),
        Kind::Packed(p, s) => format!("Kind::Packed({p},{s})"),
        Kind::Indicator => "Kind::Indicator".into(),
        Kind::Integer16 => "Kind::Integer16".into(),
    }
}
fn signature_source(name: &str, signatures: &[Signature]) -> String {
    let mut out = format!("fn {name}()->Vec<Signature>{{vec![");
    for s in signatures {
        write!(out, "Signature{{name:{:?}.into(),parameters:vec![", s.name).unwrap();
        for p in &s.parameters {
            write!(
                out,
                "Parameter{{name:{:?}.into(),kind:{},passing:Passing::{:?}}},",
                p.name,
                kind(p.kind),
                p.passing
            )
            .unwrap();
        }
        write!(
            out,
            "],result:{}}},",
            s.result
                .map_or("None".into(), |k| format!("Some({})", kind(k)))
        )
        .unwrap();
    }
    out.push_str("]}");
    out
}
pub(in crate::compiler::service) struct BridgePlan<'a> {
    pub abi: u32,
    pub prefix: &'a str,
    pub metadata: &'a [u8],
    pub exports: &'a [Signature],
    pub imports: &'a [Signature],
    pub descriptor: &'a Descriptor,
    pub profile: &'a Profile,
}
fn bridge(manifest: &Manifest, p: &Package) -> io::Result<String> {
    let (exports, imports) = p.tables().signatures(p.plan())?;
    render_bridge(BridgePlan {
        abi: 2,
        prefix: &p.recipe.prefix,
        metadata: &manifest.bytes()?,
        exports: &exports,
        imports: &imports,
        descriptor: &manifest.descriptor,
        profile: &manifest.profile,
    })
}
pub(in crate::compiler::service) fn render_bridge(plan: BridgePlan<'_>) -> io::Result<String> {
    let BridgePlan {
        abi,
        prefix,
        metadata,
        exports,
        imports,
        descriptor,
        profile,
    } = plan;
    match abi {
        2 => rpg::borrowed::validate_tables(descriptor, profile, exports, imports)
            .map_err(invalid)?,
        3 => rpg::resources::validate_tables(descriptor, profile, exports, imports)
            .map_err(invalid)?,
        _ => return Err(invalid("Explicit native bridge ABI2 or ABI3 required")),
    }
    let export_prefix = if abi == 2 {
        "l400_native_borrowed_export_"
    } else {
        "l400_rpg_resources_export_"
    };
    let mut functions = String::new();
    for i in 0..exports.len() {
        writeln!(functions,"#[unsafe(no_mangle)] pub unsafe extern \"C\" fn {export_prefix}{i}(state:*mut c_void,call:*const Call,host:*const Host)->u32{{unsafe{{dispatch({i},state,call,host)}}}}").unwrap();
    }
    let contracts = |tables: &[Export]| {
        tables
            .iter()
            .map(|e| {
                e.signature()
                    .map(|s| format!("&{:?}", s.into_bytes()))
                    .map_err(invalid)
            })
            .collect::<io::Result<Vec<_>>>()
            .map(|v| v.join(","))
    };
    Ok(include_str!("native_bridge.inc")
        .replace("__ABI__", &abi.to_string())
        .replace("__CREATE__", &format!("{}_create", prefix))
        .replace("__SIGNATURES__", &format!("{}_exports", prefix))
        .replace("__IMPORTS__", &format!("{}_imports", prefix))
        .replace(
            "__METADATA__",
            &format!(
                "#[used]#[unsafe(link_section=\".l400.service\")]static METADATA:[u8;{}]={:?};",
                metadata.len(),
                metadata
            ),
        )
        .replace(
            "__EXPECTED__",
            &(signature_source("expected", exports)
                + &signature_source("expected_imports", imports)),
        )
        .replace("__CONTRACTS__", &contracts(&descriptor.exports)?)
        .replace(
            "__IMPORT_CONTRACTS__",
            &contracts(
                &profile
                    .imports
                    .iter()
                    .map(|i| i.export.clone())
                    .collect::<Vec<_>>(),
            )?,
        )
        .replace(
            "__ALIASES__",
            &profile
                .imports
                .iter()
                .map(|i| format!("&{:?}", i.alias.as_bytes()))
                .collect::<Vec<_>>()
                .join(","),
        )
        .replace("__EXPORTS__", &functions))
}
pub fn build(package: &[u8], private: &Path, tools: &RpgImageTools<'_>) -> io::Result<Built> {
    fresh(private)?;
    verify_tools(tools)?;
    let p = Package::decode(package)?;
    if p.recipe.frontend_sha256 != tools.frontend_sha256 {
        return Err(invalid("Exact native borrowed package frontend required"));
    }
    write_new(&private.join("provider.o"), p.module())?;
    let mut manifest = Manifest::from_package(
        package,
        Requirements {
            needed: vec![],
            imports: vec![],
            weak_imports: vec![],
        },
    )?;
    for pass in 0..2 {
        fs::write(private.join("bridge.rs"), bridge(&manifest, &p)?)?;
        if !Command::new(tools.rustc)
            .args([
                "--edition=2024",
                "--crate-type=cdylib",
                "--crate-name",
                "l400_own_borrowed_image",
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
            .arg(format!("l400_rpg_frontend={}", tools.frontend.display()))
            .arg("-L")
            .arg(format!("dependency={}", tools.dependencies.display()))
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
            return Err(invalid("Native borrowed image compilation/link failed"));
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
                    "Native runtime closure changed across metadata binding",
                ));
            }
            crate::service::activation::binder::image::borrowed::native::validate_image(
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
            return Err(invalid("Native borrowed package/image differs"));
        }
        crate::service::activation::binder::image::borrowed::native::validate_image(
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
        if BUNDLE.len() + 8 + h.len() + self.package.bytes().len() + self.image.len()
            > crate::compiler::MAX_NATIVE_MODULE
        {
            return Err(invalid("Native borrowed bundle maximum16MiB"));
        }
        let mut b = BUNDLE.to_vec();
        b.extend((h.len() as u32).to_le_bytes());
        b.extend((self.package.bytes().len() as u32).to_le_bytes());
        b.extend(h);
        b.extend(self.package.bytes());
        b.extend(&self.image);
        Ok(b)
    }
    pub fn decode(bytes: &[u8]) -> io::Result<Self> {
        let start = BUNDLE.len() + 8;
        if bytes.len() > crate::compiler::MAX_NATIVE_MODULE
            || bytes.len() < start
            || !bytes.starts_with(BUNDLE)
        {
            return Err(invalid("Native borrowed bundle framing"));
        }
        let n = u32::from_le_bytes(bytes[start - 8..start - 4].try_into().unwrap()) as usize;
        let p = u32::from_le_bytes(bytes[start - 4..start].try_into().unwrap()) as usize;
        let end = start
            .checked_add(n)
            .and_then(|v| v.checked_add(p))
            .ok_or_else(|| invalid("Native bundle overflow"))?;
        if n == 0 || n > MAX_RECIPE || p == 0 || end >= bytes.len() {
            return Err(invalid("Native borrowed bundle bounds"));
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
            return Err(invalid("Canonical native borrowed bundle required"));
        }
        Ok(b)
    }
    pub fn registration_payload(&self, runtime_sha256: &str) -> io::Result<Vec<u8>> {
        if !sha(runtime_sha256) {
            return Err(invalid("Native borrowed runtime digest"));
        }
        let h = serde_json::to_vec(
            &serde_json::json!({"image":self.receipt,"runtime_sha256":runtime_sha256}),
        )
        .map_err(invalid)?;
        let mut b = b"L400NATIVEBORROWEDIMAGE1\n".to_vec();
        b.extend((h.len() as u32).to_le_bytes());
        b.extend(h);
        b.extend(self.package.bytes());
        Ok(b)
    }
}
