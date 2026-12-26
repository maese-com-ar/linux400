//! Managed language image construction. No loading, installed dispatch or auth.
use super::*;
fn fresh_workspace(private: &Path) -> io::Result<()> {
    let m = fs::symlink_metadata(private)?;
    if !private.is_absolute()
        || !m.is_dir()
        || private.canonicalize()? != private
        || m.uid() != unsafe { libc::geteuid() }
        || fs::read_dir(private)?.next().is_some()
    {
        return Err(invalid(
            "Fresh owned canonical image build workspace required",
        ));
    }
    Ok(())
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Requirements {
    pub needed: Vec<String>,
    pub imports: Vec<String>,
    pub weak_imports: Vec<String>,
}
impl Requirements {
    pub fn validate(&self) -> io::Result<()> {
        for names in [&self.needed, &self.imports, &self.weak_imports] {
            if names.len() > 512
                || names.windows(2).any(|p| p[0] >= p[1])
                || names.iter().any(|s| {
                    s.is_empty()
                        || s.len() > 256
                        || !s.bytes().all(|b| b.is_ascii_graphic())
                        || s.contains('/')
                })
            {
                return Err(invalid("Managed runtime requirement names/bounds/order"));
            }
        }
        if self.imports.iter().any(|n| self.weak_imports.contains(n)) {
            return Err(invalid("Duplicate strong/weak runtime import"));
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuntimeProfile {
    pub language: String,
    pub requirements: Requirements,
    pub process_resident: bool,
}
impl RuntimeProfile {
    pub fn validate(&self) -> io::Result<()> {
        if !matches!(self.language.as_str(), "cobol" | "rpg") || !self.process_resident {
            return Err(invalid(
                "Explicit process-resident COBOL/RPG image profile required",
            ));
        }
        self.requirements.validate()
    }
}
pub struct RpgImageTools<'a> {
    pub rustc: &'a Path,
    pub frontend: &'a Path,
    pub dependencies: &'a Path,
    pub frontend_sha256: &'a str,
}
pub(super) fn initial_manifest(package: &[u8]) -> io::Result<Manifest> {
    let p = Package::decode(package)?;
    let plan = match p.language() {
        "cobol" => Plan {
            state_bytes: p.recipe().cobol.as_ref().unwrap().state()?.initial().len() as u32,
            state_alignment: 1,
        },
        "rpg" => Plan {
            state_bytes: std::mem::size_of::<*mut ()>() as u32,
            state_alignment: std::mem::align_of::<*mut ()>() as u32,
        },
        _ => return Err(invalid("Managed image requires COBOL/RPG package")),
    };
    Ok(Manifest {
        abi: "l400-managed-image-v1".into(),
        descriptor: p.descriptor().clone(),
        package_sha256: crate::spool::digest(package),
        module_sha256: p.recipe().module_sha256.clone(),
        plan,
        runtime: Some(RuntimeProfile {
            language: p.language().into(),
            requirements: Requirements {
                needed: vec![],
                imports: vec![],
                weak_imports: vec![],
            },
            process_resident: true,
        }),
    })
}
/// Builds only reviewed project sources/objects in a fresh private workspace.
/// Existing runtimes are NOT loaded by this operation. C ABI remains at host edge.
pub fn build_cobol(package: &[u8], private: &Path) -> io::Result<Built> {
    fresh_workspace(private)?;
    let p = Package::decode(package)?;
    let mut m = initial_manifest(package)?;
    if p.language() != "cobol" {
        return Err(invalid("COBOL image package required"));
    }
    fs::write(private.join("provider.o"), p.module())?;
    let initial = p
        .recipe()
        .cobol
        .as_ref()
        .unwrap()
        .state()?
        .initial()
        .to_vec();
    for pass in 0..2 {
        let bytes = m.bytes()?;
        let mut c = String::from(
            "#include <stdint.h>\nstruct ref {void *data;uint32_t length;};\n__attribute__((used,section(\".l400.service\")))static const unsigned char metadata[]={",
        );
        for b in bytes {
            write!(c, "{b},").unwrap();
        }
        c.push_str("};\nstatic const unsigned char initial[]={");
        for b in &initial {
            write!(c, "{b},").unwrap();
        }
        c.push_str("};\n");
        writeln!(c,"uint32_t {INIT}(void *raw,uint32_t n){{if(!raw||n!=sizeof(initial))return 7;unsigned char *p=raw;for(uint32_t i=0;i<n;i++)p[i]=initial[i];return 0;}}\nuint32_t {DISPOSE}(void *raw,uint32_t n){{if(!raw||n!=sizeof(initial))return 7;unsigned char *p=raw;for(uint32_t i=0;i<n;i++)p[i]=0;return 0;}}").unwrap();
        for (i, e) in m.descriptor.exports.iter().enumerate() {
            writeln!(c,"extern uint32_t {}(void*,const void*);uint32_t l400_image_export_{i}(void *raw,const void *call){{const struct ref *s=raw;if(!s||!s->data||s->length!={}u)return 7;return {}(raw,call);}}",e.native_symbol,initial.len(),e.native_symbol).unwrap();
        }
        fs::write(private.join("managed-shim.c"), c)?;
        if !Command::new("cc")
            .args([
                "-c",
                "-fPIC",
                "-std=c11",
                "-ffreestanding",
                "-fno-builtin",
                "-Wall",
                "-Wextra",
                "-Werror",
            ])
            .arg(private.join("managed-shim.c"))
            .arg("-o")
            .arg(private.join("managed-shim.o"))
            .status()?
            .success()
        {
            return Err(invalid("COBOL image shim compile failed"));
        }
        fs::write(
            private.join("exports.map"),
            format!("{{ global: {}; local: *; }};", m.symbols().join("; ")),
        )?;
        let mut ld = Command::new("ld");
        ld.args([
            "-shared",
            "-Bsymbolic",
            "-z",
            "noexecstack",
            "--version-script",
        ])
        .arg(private.join("exports.map"))
        .arg(private.join("provider.o"))
        .arg(private.join("managed-shim.o"))
        .arg("-o")
        .arg(private.join("managed.so"));
        for s in m.symbols() {
            ld.arg(format!("--require-defined={s}"));
        }
        if !ld.status()?.success() {
            return Err(invalid("COBOL image partial link failed"));
        }
        let image = read(
            &private.join("managed.so"),
            crate::compiler::MAX_NATIVE_MODULE,
        )?;
        let req = crate::service::activation::binder::image::managed_requirements(&image)
            .map_err(invalid)?;
        if pass == 0 {
            m.runtime.as_mut().unwrap().requirements = req;
        } else {
            if m.runtime.as_ref().unwrap().requirements != req {
                return Err(invalid(
                    "COBOL runtime requirements changed across metadata binding",
                ));
            }
            crate::service::activation::binder::image::validate_image(&image, &m)
                .map_err(invalid)?;
            return Ok(Built {
                receipt: Receipt {
                    manifest: m,
                    image_sha256: crate::spool::digest(&image),
                },
                bytes: image,
            });
        }
    }
    unreachable!()
}
pub fn build_rpg(package: &[u8], private: &Path, tools: &RpgImageTools<'_>) -> io::Result<Built> {
    fresh_workspace(private)?;
    let p = Package::decode(package)?;
    let mut m = initial_manifest(package)?;
    if p.language() != "rpg" {
        return Err(invalid("RPG image package required"));
    }
    let binding = p.recipe().rpg.as_ref().unwrap();
    if binding.frontend_sha256 != tools.frontend_sha256
        || crate::storage::file_checksum(tools.frontend).map_err(invalid)? != tools.frontend_sha256
    {
        return Err(invalid(
            "RPG image requires exact compiler frontend from package",
        ));
    }
    fs::write(private.join("provider.o"), p.module())?;
    for pass in 0..2 {
        let c = super::rpg_bridge::emit(&m, binding)?;
        fs::write(private.join("managed-rpg.rs"), c)?;
        let mut rust = Command::new(tools.rustc);
        rust.args([
            "--edition=2024",
            "--crate-type=cdylib",
            "--crate-name",
            "l400_own_rpg_image",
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
        .arg(private.join("managed-rpg.rs"))
        .arg("-o")
        .arg(private.join("managed.so"));
        if !rust.status()?.success() {
            return Err(invalid("RPG C-ABI image compile/link failed"));
        }
        let image = read(
            &private.join("managed.so"),
            crate::compiler::MAX_NATIVE_MODULE,
        )?;
        let req = crate::service::activation::binder::image::managed_requirements(&image)
            .map_err(invalid)?;
        if pass == 0 {
            m.runtime.as_mut().unwrap().requirements = req;
        } else {
            if m.runtime.as_ref().unwrap().requirements != req {
                return Err(invalid(
                    "RPG runtime requirements changed across metadata binding",
                ));
            }
            crate::service::activation::binder::image::validate_image(&image, &m)
                .map_err(invalid)?;
            return Ok(Built {
                receipt: Receipt {
                    manifest: m,
                    image_sha256: crate::spool::digest(&image),
                },
                bytes: image,
            });
        }
    }
    unreachable!()
}
