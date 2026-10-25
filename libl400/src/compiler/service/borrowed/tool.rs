//! Developer artifact operations only; no catalog, authority, runtime or loading.
use super::*;
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CPlan {
    pub descriptor: Descriptor,
    pub profile: Profile,
    pub state: image::Plan,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(
    tag = "language",
    content = "plan",
    rename_all = "lowercase",
    deny_unknown_fields
)]
pub enum Construction {
    C(CPlan),
    Cobol(cobol::CobolPlan),
    Rpg(native::Plan),
    Rust(native::RustPlan),
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub config_version: u32,
    pub construction: Construction,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Emit {
    Package,
    Image,
}
pub struct Tools<'a> {
    pub includes: &'a [PathBuf],
    pub cobc: Option<&'a Path>,
    pub native: Option<image::RpgImageTools<'a>>,
}
fn contract(descriptor: &Descriptor, profile: &Profile) -> io::Result<()> {
    descriptor.validate().map_err(invalid)?;
    profile.bytes().map_err(invalid)?;
    if descriptor.descriptor_version != 2
        || descriptor
            .exports
            .iter()
            .any(|e| e.context != crate::service::activation::binder::imports::CONTEXT)
    {
        return Err(invalid(
            "Borrowed descriptor2 and explicit context required",
        ));
    }
    Ok(())
}
impl Config {
    pub fn decode(bytes: &[u8]) -> io::Result<Self> {
        if bytes.len() > MAX_RECIPE {
            return Err(invalid("Borrowed configuration maximum128KiB"));
        }
        let c: Self = serde_json::from_slice(bytes).map_err(invalid)?;
        c.validate()?;
        Ok(c)
    }
    pub fn read(path: &Path) -> io::Result<Self> {
        Self::decode(&read(path, MAX_RECIPE)?)
    }
    pub fn language(&self) -> &'static str {
        match &self.construction {
            Construction::C(_) => "c",
            Construction::Cobol(_) => "cobol",
            Construction::Rpg(_) => "rpg",
            Construction::Rust(_) => "rust",
        }
    }
    pub fn validate(&self) -> io::Result<()> {
        if self.config_version != 1 {
            return Err(invalid("Unsupported borrowed config_version; expected1"));
        }
        match &self.construction {
            Construction::C(p) => {
                contract(&p.descriptor, &p.profile)?;
                p.state.validate()
            }
            Construction::Cobol(p) => {
                contract(&p.descriptor, &p.profile)?;
                p.state().map(|_| ())
            }
            Construction::Rpg(p) => {
                contract(&p.descriptor, &p.profile)?;
                if p.descriptor
                    .exports
                    .iter()
                    .chain(p.profile.imports.iter().map(|i| &i.export))
                    .any(|e| {
                        e.parameters
                            .iter()
                            .any(|p| p.mode == crate::service::activation::binder::Mode::CopyOut)
                    })
                {
                    return Err(invalid(
                        "RPG borrowed profile supports value/const/reference, not copy_out",
                    ));
                }
                Ok(())
            }
            Construction::Rust(p) => {
                contract(&p.plan.descriptor, &p.plan.profile)?;
                p.tables.signatures(&p.plan).map(|_| ())
            }
        }
    }
    /// Compile/link source into data. Never open the resulting image or approve
    /// its source. The caller controls reviewed inputs and a fresh private path.
    pub fn construct(
        &self,
        input: &Path,
        private: &Path,
        tools: &Tools<'_>,
        emit: Emit,
    ) -> io::Result<Vec<u8>> {
        self.validate()?;
        let m = fs::symlink_metadata(private)?;
        if !private.is_absolute()
            || private.canonicalize()? != private
            || !m.is_dir()
            || m.uid() != unsafe { libc::geteuid() }
            || fs::read_dir(private)?.next().is_some()
        {
            return Err(invalid(
                "Fresh owned canonical borrowed tool workspace required",
            ));
        }
        let native = matches!(
            self.construction,
            Construction::Rpg(_) | Construction::Rust(_)
        );
        if native != tools.native.is_some()
            || (self.language() == "cobol") != tools.cobc.is_some()
            || (native && !tools.includes.is_empty())
        {
            return Err(invalid(
                "Explicit language-matching tools/includes required; no fallback",
            ));
        }
        let config = private.join("plan.json");
        let compile = private.join("compile");
        fs::create_dir(&compile)?;
        let link = private.join("link");
        fs::create_dir(&link)?;
        let package = match &self.construction {
            Construction::C(p) => {
                let d = private.join("descriptor.json");
                let profile = private.join("profile.json");
                write_new(&d, &serde_json::to_vec(&p.descriptor).map_err(invalid)?)?;
                write_new(&profile, &p.profile.bytes().map_err(invalid)?)?;
                compile_c(
                    input,
                    &d,
                    &profile,
                    p.state.clone(),
                    tools.includes,
                    &compile,
                )?
            }
            Construction::Cobol(p) => {
                write_new(&config, &serde_json::to_vec(p).map_err(invalid)?)?;
                cobol::compile(
                    input,
                    &config,
                    &compile,
                    tools.cobc.unwrap(),
                    tools.includes,
                )?
            }
            Construction::Rpg(p) => {
                write_new(&config, &serde_json::to_vec(p).map_err(invalid)?)?;
                native::compile_rpg(input, &config, &compile, tools.native.as_ref().unwrap())?
            }
            Construction::Rust(p) => {
                write_new(&config, &serde_json::to_vec(p).map_err(invalid)?)?;
                native::compile_rust(input, &config, &compile, tools.native.as_ref().unwrap())?
            }
        };
        if emit == Emit::Package {
            return Ok(package);
        }
        match &self.construction {
            Construction::C(_) => Bundle::new(&package, build(&package, &link)?)?.bytes(),
            Construction::Cobol(_) => {
                cobol::Bundle::new(&package, cobol::build(&package, &link)?)?.bytes()
            }
            Construction::Rpg(_) | Construction::Rust(_) => native::Bundle::new(
                &package,
                native::build(&package, &link, tools.native.as_ref().unwrap())?,
            )?
            .bytes(),
        }
    }
}
struct Parts<'a> {
    descriptor: &'a Descriptor,
    profile: &'a Profile,
    module: &'a [u8],
    package: &'a [u8],
    image: Option<&'a [u8]>,
    receipt: serde_json::Value,
}
fn report(language: &str, kind: &str, bytes: &[u8], p: Parts<'_>) -> serde_json::Value {
    serde_json::json!({"report_version":1,"language":language,"kind":kind,"artifact_bytes":bytes.len(),"artifact_sha256":crate::spool::digest(bytes),"descriptor":p.descriptor,"profile":p.profile,"module_sha256":crate::spool::digest(p.module),"package_sha256":crate::spool::digest(p.package),"image_sha256":p.image.map(crate::spool::digest),"receipt":p.receipt,"inspection_only":true,"provenance_verified":false,"runtime_activated":false})
}
/// Canonical borrowed package/bundle verification and ELF inspection only.
/// Does not infer provenance, authority or availability of required runtimes.
pub fn inspect(bytes: &[u8]) -> io::Result<serde_json::Value> {
    if bytes.len() > crate::compiler::MAX_NATIVE_MODULE {
        return Err(invalid("Borrowed artifact maximum16MiB"));
    }
    if bytes.starts_with(super::BUNDLE) {
        let b = Bundle::decode(bytes)?;
        let p = b.package();
        return Ok(report(
            "c",
            "image",
            bytes,
            Parts {
                descriptor: p.descriptor(),
                profile: p.profile(),
                module: p.module(),
                package: p.bytes(),
                image: Some(b.image()),
                receipt: serde_json::to_value(b.receipt()).map_err(invalid)?,
            },
        ));
    }
    if bytes.starts_with(b"L400COBBIMAGE1") {
        let b = cobol::Bundle::decode(bytes)?;
        let p = b.package();
        return Ok(report(
            "cobol",
            "image",
            bytes,
            Parts {
                descriptor: &p.plan().descriptor,
                profile: &p.plan().profile,
                module: p.module(),
                package: p.bytes(),
                image: Some(b.image()),
                receipt: serde_json::to_value(b.receipt()).map_err(invalid)?,
            },
        ));
    }
    if bytes.starts_with(b"L400NATIVEBIMAGE1") {
        let b = native::Bundle::decode(bytes)?;
        let p = b.package();
        return Ok(report(
            p.producer().language(),
            "image",
            bytes,
            Parts {
                descriptor: &p.plan().descriptor,
                profile: &p.plan().profile,
                module: p.module(),
                package: p.bytes(),
                image: Some(b.image()),
                receipt: serde_json::to_value(b.receipt()).map_err(invalid)?,
            },
        ));
    }
    if let Ok(p) = Package::decode(bytes) {
        return Ok(report(
            "c",
            "package",
            bytes,
            Parts {
                descriptor: p.descriptor(),
                profile: p.profile(),
                module: p.module(),
                package: p.bytes(),
                image: None,
                receipt: serde_json::Value::Null,
            },
        ));
    }
    if let Ok(p) = cobol::Package::decode(bytes) {
        return Ok(report(
            "cobol",
            "package",
            bytes,
            Parts {
                descriptor: &p.plan().descriptor,
                profile: &p.plan().profile,
                module: p.module(),
                package: p.bytes(),
                image: None,
                receipt: serde_json::Value::Null,
            },
        ));
    }
    if let Ok(p) = native::Package::decode(bytes) {
        return Ok(report(
            p.producer().language(),
            "package",
            bytes,
            Parts {
                descriptor: &p.plan().descriptor,
                profile: &p.plan().profile,
                module: p.module(),
                package: p.bytes(),
                image: None,
                receipt: serde_json::Value::Null,
            },
        ));
    }
    Err(invalid(
        "Not a valid canonical borrowed package/image; static or unknown profiles are unsupported",
    ))
}
