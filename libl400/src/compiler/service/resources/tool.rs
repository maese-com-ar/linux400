//! Artifact-only profile3 language dispatch. No catalog, loader, job or connection.
use super::*;
pub use crate::compiler::service::borrowed::tool::Tools;
pub enum Config {
    C(Box<super::Config>),
    Rpg(Box<rpg::Config>),
    Cobol(Box<cobol::Config>),
}
impl Config {
    pub fn read(path: &Path) -> io::Result<Self> {
        Self::decode(&read(path, MAX_RECIPE)?)
    }
    pub fn decode(bytes: &[u8]) -> io::Result<Self> {
        if bytes.is_empty() || bytes.len() > MAX_RECIPE {
            return Err(invalid("Resource config maximum128KiB"));
        }
        let v: serde_json::Value = serde_json::from_slice(bytes).map_err(invalid)?;
        let c = match v.get("language").and_then(|s| s.as_str()) {
            Some("c") => Self::C(Box::new(super::Config::decode(bytes)?)),
            Some("rpg") => Self::Rpg(Box::new(rpg::Config::decode(bytes)?)),
            Some("cobol") => Self::Cobol(serde_json::from_slice(bytes).map_err(invalid)?),
            _ => return Err(invalid("Explicit resource language c/rpg/cobol required")),
        };
        c.bytes()?;
        Ok(c)
    }
    pub fn language(&self) -> &str {
        match self {
            Self::C(_) => "c",
            Self::Rpg(_) => "rpg",
            Self::Cobol(_) => "cobol",
        }
    }
    pub fn bytes(&self) -> io::Result<Vec<u8>> {
        match self {
            Self::C(c) => c.bytes(),
            Self::Rpg(c) => c.bytes(),
            Self::Cobol(c) => c.bytes(),
        }
    }
    pub fn report(&self) -> io::Result<serde_json::Value> {
        Ok(
            serde_json::json!({"config_version":1,"language":self.language(),"native_abi":3,"valid":true,"config":serde_json::from_slice::<serde_json::Value>(&self.bytes()?).map_err(invalid)?,"compiler_executed":false,"resources_resolved":false,"runtime_activated":false}),
        )
    }
    pub fn validate_tools(&self, t: &Tools<'_>, image: bool) -> io::Result<()> {
        let includes = !t.includes.is_empty();
        let native = t.native.is_some();
        let cobc = t.cobc.is_some();
        let valid = match (self, image) {
            (Self::C(_), false) => !native && !cobc,
            (Self::Cobol(_), false) => cobc && !native,
            (Self::Rpg(_), _) => native && !cobc && !includes,
            (_, true) => !native && !cobc && !includes,
        };
        if !valid {
            return Err(invalid(
                "Tools differ from resource language/phase: compile C includes only, COBOL explicit cobc/includes, RPG exact rustc/frontend; build-image RPG tools only",
            ));
        }
        Ok(())
    }
    pub fn compile(&self, input: &Path, private: &Path, t: &Tools<'_>) -> io::Result<Vec<u8>> {
        self.validate_tools(t, false)?;
        match self {
            Self::C(c) => compile_c(c, input, t.includes, private),
            Self::Rpg(c) => rpg::compile(
                c,
                input,
                private,
                t.native
                    .as_ref()
                    .ok_or_else(|| invalid("Exact RPG tools required"))?,
            ),
            Self::Cobol(c) => cobol::compile_config(
                c,
                input,
                private,
                t.cobc
                    .ok_or_else(|| invalid("Explicit existing cobc required"))?,
                t.includes,
            ),
        }
    }
    pub fn validate_package(&self, bytes: &[u8]) -> io::Result<()> {
        match self {
            Self::C(c) => Package::decode(bytes)?.validate_against(c),
            Self::Rpg(c) => rpg::Package::decode(bytes)?.validate_against(c),
            Self::Cobol(c) => cobol::Package::decode(bytes)?.validate_against(c),
        }
    }
    pub fn build_image(&self, bytes: &[u8], private: &Path, t: &Tools<'_>) -> io::Result<Vec<u8>> {
        self.validate_package(bytes)?;
        self.validate_tools(t, true)?;
        match self {
            Self::C(_) => {
                native_image::Bundle::new(bytes, native_image::build(bytes, private)?)?.bytes()
            }
            Self::Rpg(_) => rpg::image::Bundle::new(
                bytes,
                rpg::image::build(
                    bytes,
                    private,
                    t.native
                        .as_ref()
                        .ok_or_else(|| invalid("Exact RPG tools required"))?,
                )?,
            )?
            .bytes(),
            Self::Cobol(_) => cobol::Bundle::new(bytes, cobol::build(bytes, private)?)?.bytes(),
        }
    }
    /// Export metadata for explicit catalog publication, never execution trust.
    pub fn catalog_image(&self, bytes: &[u8]) -> io::Result<Vec<u8>> {
        match self {
            Self::C(c) => {
                crate::service::activation::binder::image::resources::Image::catalog_artifact(
                    &native_image::Bundle::decode(bytes)?,
                    c,
                )
                .map_err(invalid)
            }
            _ => Err(invalid(
                "Managed resource publication needs reviewed resident-runtime identity/lifecycle; not inferred from C metadata",
            )),
        }
    }
    pub fn inspect_image(&self, bytes: &[u8]) -> io::Result<serde_json::Value> {
        match self {
            Self::C(c) => {
                let b = native_image::Bundle::decode(bytes)?;
                b.validate_against(c)?;
                Ok(b.report())
            }
            Self::Rpg(c) => {
                let b = rpg::image::Bundle::decode(bytes)?;
                b.package().validate_against(c)?;
                Ok(image_report(
                    "rpg",
                    bytes,
                    b.receipt(),
                    b.receipt().manifest.symbols(),
                ))
            }
            Self::Cobol(c) => {
                let b = cobol::Bundle::decode(bytes)?;
                b.package().validate_against(c)?;
                Ok(image_report(
                    "cobol",
                    bytes,
                    b.receipt(),
                    b.receipt().manifest.symbols(),
                ))
            }
        }
    }
}
fn image_report(
    lang: &str,
    bytes: &[u8],
    receipt: &impl Serialize,
    symbols: Vec<String>,
) -> serde_json::Value {
    serde_json::json!({"report_version":1,"kind":"resource-image","language":lang,"native_abi":3,"bundle_sha256":crate::spool::digest(bytes),"receipt":receipt,"required_symbols":symbols,"inspection_only":true,"provenance_verified":false,"resources_resolved":false,"image_loaded":false,"callbacks_executed":false,"runtime_activated":false})
}
pub fn inspect_package(bytes: &[u8], expected: Option<&Config>) -> io::Result<serde_json::Value> {
    if let Some(c) = expected {
        c.validate_package(bytes)?;
    }
    if let Ok(p) = Package::decode(bytes) {
        return Ok(p.report());
    }
    if let Ok(p) = rpg::Package::decode(bytes) {
        let mut r = p.report();
        r["report_version"] = 1.into();
        r["language"] = "rpg".into();
        r["kind"] = "resource-package".into();
        r["native_abi"] = 3.into();
        for name in [
            "provenance_verified",
            "resources_resolved",
            "module_executed",
            "runtime_activated",
        ] {
            r[name] = false.into();
        }
        r["inspection_only"] = true.into();
        return Ok(r);
    }
    if let Ok(p) = cobol::Package::decode(bytes) {
        return Ok(p.report());
    }
    Err(invalid(
        "Not a canonical C/RPG/COBOL resource package; ABI2 and image formats separate",
    ))
}
